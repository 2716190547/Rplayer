/**
 * 核心播放器 - 音源解析与加载重试子模块
 * 负责音频地址解析、在线/插件/本地多级兜底换源、加载防重入与标签读写
 */
import type { PlaybackContext, Track } from "@shared/types/player";
import type { TagEditRequest, TagWriteOutcome } from "@shared/types/tagEditor";
import { useMediaStore } from "@/stores/media";
import { useSettingsStore } from "@/stores/settings";
import { useStatusStore } from "@/stores/status";
import { useHistoryStore } from "@/stores/history";
import { useLibraryStore } from "@/stores/library";
import * as queue from "@/stores/queue";
import * as playback from "@/services/playback";
import * as lyricLoader from "@/services/lyric/loader";
import * as coverLoader from "@/services/coverLoader";
import * as abLoop from "@/services/abLoop";
import * as cacheScheduler from "@/services/cacheScheduler";
import { resolveTrackSource, type ResolvedTrackSource } from "@/services/audioSource";
import { ensureSafeTrack } from "@/utils/trackCompat";
import {
  consumePreloadedTrack,
  scheduleNextTrackPreload,
} from "@/services/nextTrackPreloader";
import { extractColorFromUrl } from "@/utils/color";
import { handleError, isSkippableError } from "@/utils/errors";
import { shouldSkipDjTrack } from "@/utils/preset/djMode";
import { toast } from "@/composables/useToast";
import * as webAudioCache from "@/services/webAudioCache";
import {
  clearSeekTarget,
  play,
  seek,
  setPlayStoppedTrackHandler,
} from "./controls";

/** 加载运行时选项 */
export interface LoadRuntimeOptions {
  /** 是否抑制错误提示 */
  suppressErrorToast?: boolean;
  /** 本次播放的来源上下文 */
  context?: PlaybackContext;
}

/** 单次音源兜底过程的重试状态 */
interface SourceRetryState {
  /** 是否已放弃官方在线接口，后续仅尝试插件 */
  skipOfficialOnline: boolean;
  /** 已尝试且需跳过的插件 ID */
  skippedPluginIds: Set<string>;
}

/** load() 的结果；失败时附带错误码，跳曲决策交给调用方 */
export type LoadOutcome = { ok: true; track: Track | null } | { ok: false; error?: string };

/**
 * 单次解析并加载音源的结果
 * - loaded: 已拿到解析结果，并完成一次 load（成功或失败都算）
 * - unresolved: 当前重试策略下没有可用音源
 * - cancelled: 加载期间被新的切歌/重载请求接管
 */
export type LoadSourceResult =
  | { status: "loaded"; result: LoadOutcome; resolved: ResolvedTrackSource }
  | { status: "unresolved" }
  | { status: "cancelled" };

/** 队列导航委托接口，用于避免循环依赖 */
export interface QueueNavigationDelegate {
  nextTrack: () => Promise<void>;
  onQueueEnded: () => Promise<void>;
  playAtIndex?: (index: number) => Promise<void>;
}

let queueDelegate: QueueNavigationDelegate | null = null;

/**
 * 注册队列导航委托
 * @param delegate - 切下一首和队列播放结束的委托实现
 */
export const setQueueNavigationDelegate = (delegate: QueueNavigationDelegate): void => {
  queueDelegate = delegate;
};

/** 引擎 load 竞态 token */
let loadToken = 0;
/** loadTrack 竞态 token */
let trackToken = 0;
/** 连续加载失败计数，成功时重置 */
let consecutiveFailures = 0;
/** 连续失败硬上限 */
const MAX_CONSECUTIVE_FAILURES = 5;
/** 失败后跳下一首的节流延迟（毫秒） */
const SKIP_ON_ERROR_DELAY_MS = 1000;

/** 同一首歌因源失效连续重载的次数，换歌时归零 */
let sourceRecoveryCount = 0;
/** sourceRecoveryCount 对应的 track id */
let sourceRecoveryTrackId: string | null = null;

/**
 * 单曲级失败兜底
 * 达到连续失败上限 / 队列长度则交 onQueueEnded 停下
 * @param myToken - 调用方进入失败路径时的 token 快照
 * @param getCurrentToken - 取该 token 的最新值，setTimeout 触发时再次比对
 */
const skipOnFailure = async (myToken: number, getCurrentToken: () => number): Promise<void> => {
  consecutiveFailures++;
  if (
    consecutiveFailures >= MAX_CONSECUTIVE_FAILURES ||
    consecutiveFailures >= queue.queueLength.value
  ) {
    consecutiveFailures = 0;
    await queueDelegate?.onQueueEnded();
    return;
  }
  setTimeout(() => {
    if (myToken === getCurrentToken()) {
      void queueDelegate?.nextTrack();
    }
  }, SKIP_ON_ERROR_DELAY_MS);
};

/**
 * 切歌通用前置
 * @param duration 新歌时长（毫秒），未知时传 0
 */
const resetForLoad = (duration: number): void => {
  const status = useStatusStore();
  status.trackLoading = true;
  status.position = 0;
  status.duration = duration;
  playback.setCurrentTime(0, { force: true });
  playback.setDuration(duration);
  playback.setPlaying(false);
  // 上一首未达到缓存触发阈值的请求丢弃
  cacheScheduler.cancel();
};

/**
 * 加载音频源
 * @param source - 音频文件路径或网络地址
 * @param autoPlay - 是否自动播放
 * @param meta - 渲染层下发给主进程的权威 Track（用于 SMTC/托盘）
 * @param options - 加载时的内部控制项
 */
export const load = async (
  source: string,
  autoPlay = true,
  meta?: Track,
  options: LoadRuntimeOptions = {},
): Promise<LoadOutcome> => {
  const status = useStatusStore();
  const token = ++loadToken;
  // 切歌即清空 AB 循环（per-song 状态）
  abLoop.reset();
  // 清除上一次 seek 残留
  clearSeekTarget();
  playback.setSeeking(false);
  resetForLoad(meta?.duration ?? 0);
  // 非本地并行歌词与取色
  const isOnline = meta?.source !== "local";
  if (isOnline) {
    void lyricLoader.loadForTrack(null);
    extractColorFromUrl(meta?.cover ?? meta?.coverOriginal ?? null);
    if (meta) void coverLoader.loadCoverForTrack(meta);
  }
  try {
    const result = await window.api.player.load(source, {
      autoPlay,
      meta,
      context: options.context,
    });
    // 竞态保护
    if (token !== loadToken) return { ok: false };
    if (result.success && result.data) {
      const { detail, mediaInfo } = result.data;
      consecutiveFailures = 0;
      const media = useMediaStore();
      // 把引擎提取的 mediaInfo 与已有 Track 合并；身份字段保留
      media.enrichTrack(mediaInfo, detail);
      const enriched = media.track;
      // 避免重复请求
      if (!isOnline) {
        lyricLoader.loadForTrack(detail);
        extractColorFromUrl(enriched?.cover ?? null);
        if (enriched) void coverLoader.loadCoverForTrack(enriched);
      }
      const dur = enriched?.duration ?? mediaInfo.duration;
      status.duration = dur;
      status.state = autoPlay ? "playing" : "paused";
      status.currentSource = source;
      playback.setDuration(dur);
      playback.setPlaying(autoPlay);
      return { ok: true, track: enriched };
    }
    status.state = "idle";
    lyricLoader.loadForTrack(null);
    if (result.error && !options.suppressErrorToast) handleError(result.error);
    return { ok: false, error: result.error };
  } finally {
    if (token === loadToken) status.trackLoading = false;
  }
};

/** 创建音源重试状态 */
const createSourceRetryState = (): SourceRetryState => ({
  skipOfficialOnline: false,
  skippedPluginIds: new Set<string>(),
});

/**
 * 根据当前重试状态解析音源
 * @param track - 要解析的 Track
 * @param retry - 当前重试状态
 */
const resolveTrackSourceWithRetry = (
  track: Track,
  retry: SourceRetryState,
): Promise<ResolvedTrackSource | null> =>
  resolveTrackSource(track, {
    skipOfficialOnline: retry.skipOfficialOnline,
    skipPluginIds: [...retry.skippedPluginIds],
  });

/**
 * 记录可继续兜底的音源失败
 * @param resolved - 本次加载使用的音源
 * @param retry - 当前重试状态
 * @returns 是否还有可尝试的后续音源
 */
const markRetryableSourceFailure = (
  resolved: ResolvedTrackSource,
  retry: SourceRetryState,
): boolean => {
  if (resolved.provider === "official" && !retry.skipOfficialOnline) {
    retry.skipOfficialOnline = true;
    return true;
  }
  if (resolved.provider === "plugin" && resolved.pluginId) {
    retry.skippedPluginIds.add(resolved.pluginId);
    return true;
  }
  return false;
};

const shouldSuppressLoadError = (resolved: ResolvedTrackSource): boolean =>
  resolved.provider === "official" || resolved.provider === "plugin";

/**
 * 解析并加载 Track，遇到可兜底的音源失败时继续尝试下一个来源
 * @param track - 要加载的 Track
 * @param context - 本次播放的来源上下文
 * @param autoPlay - 是否自动播放
 * @param shouldContinue - 竞态检查，返回 false 时放弃本轮加载
 * @param retryOnAnyFailure - 是否对任意加载失败继续换源
 * @param initialResolved - 可选的预载解析结果
 */
export const loadTrackSourceWithFallback = async (
  track: Track,
  context: PlaybackContext | undefined,
  autoPlay: boolean,
  shouldContinue: () => boolean,
  retryOnAnyFailure = false,
  initialResolved?: ResolvedTrackSource | null,
): Promise<LoadSourceResult> => {
  const retry = createSourceRetryState();
  let firstTry = initialResolved ?? null;
  while (true) {
    const usingInitial = firstTry !== null;
    const resolved = firstTry ?? (await resolveTrackSourceWithRetry(track, retry));
    firstTry = null;
    if (!shouldContinue()) return { status: "cancelled" };
    if (!resolved) return { status: "unresolved" };
    const result = await load(resolved.source, autoPlay, track, {
      suppressErrorToast: usingInitial || shouldSuppressLoadError(resolved),
      context,
    });
    if (!shouldContinue()) return { status: "cancelled" };
    // 预载 URL 可能已经过期，非本地来源失败后重新解析一次最新地址
    if (
      usingInitial &&
      !result.ok &&
      resolved.provider !== "local" &&
      resolved.provider !== "cache"
    ) {
      continue;
    }
    const canRetry =
      !result.ok &&
      (retryOnAnyFailure || Boolean(result.error && isSkippableError(result.error))) &&
      markRetryableSourceFailure(resolved, retry);
    if (canRetry) continue;
    return { status: "loaded", result, resolved };
  }
};

/**
 * 加载指定 Track 到播放器
 * 乐观更新：立即显示歌曲信息，快速切歌时只有最后一次 load 生效
 * @param track - 要播放的 Track，为 null 时忽略
 * @param context - 本次播放的来源上下文
 */
export const loadTrack = async (track: Track | null, context?: PlaybackContext): Promise<void> => {
  if (!track) return;
  ensureSafeTrack(track);
  // Fuck DJ Mode
  const settings = useSettingsStore();
  if (settings.preset.fuckDjMode && shouldSkipDjTrack(track)) {
    void queueDelegate?.nextTrack();
    return;
  }
  const myToken = ++trackToken;
  // 消费预载结果
  const preloaded = consumePreloadedTrack(track);
  // 乐观更新
  const media = useMediaStore();
  media.setTrack(track);
  media.setPlaybackContext(context);
  lyricLoader.beginLoad();
  resetForLoad(track.duration ?? 0);
  void window.api.player.stop();
  // 是否可跳曲
  let shouldSkip = false;
  try {
    const loaded = await loadTrackSourceWithFallback(
      track,
      context,
      true,
      () => myToken === trackToken,
      false,
      preloaded?.source,
    );
    if (loaded.status === "cancelled") return;
    if (loaded.status === "unresolved") {
      const status = useStatusStore();
      status.currentSource = null;
      status.state = "idle";
      void window.api.player.stop();
      useMediaStore().setLyric(null, null);
      shouldSkip = true;
    } else {
      const { result, resolved } = loaded;
      if (!result.ok && result.error && isSkippableError(result.error)) {
        handleError(result.error);
        shouldSkip = true;
      } else if (result.ok) {
        // 用户主动触发的成功播放记入历史；initPlayer 的恢复路径走 load() 不经此处
        void useHistoryStore().record(track);
        if (resolved.cacheRequest) {
          cacheScheduler.schedule(track.id, resolved.cacheRequest);
        }
        scheduleNextTrackPreload();
      } else if (result.error) {
        handleError(result.error);
      }
    }
  } catch (err) {
    console.warn("[loadTrack] 加载音源异常:", err);
    shouldSkip = true;
  } finally {
    if (myToken === trackToken) {
      useStatusStore().trackLoading = false;
    }
  }
  if (shouldSkip) {
    const isWeb = typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__;
    if (isWeb && queueDelegate?.playAtIndex) {
      const isOffline = typeof navigator !== "undefined" && !navigator.onLine;
      const status = useStatusStore();
      // 在断网或音源解析失败时，优先在队列中寻找已缓存歌曲实现平滑降级
      const nearest = await webAudioCache.findNearestCachedIndex(
        status.playIndex,
        queue.queue.value,
      );
      if (nearest !== null && nearest !== status.playIndex) {
        toast.info("已处于离线状态，跳至已缓存曲目");
        consecutiveFailures = 0;
        await queueDelegate.playAtIndex(nearest);
        return;
      }
    }
    await skipOnFailure(myToken, () => trackToken);
  }
};

// 注册 controls 模块停止态播放委托
setPlayStoppedTrackHandler(async () => {
  const status = useStatusStore();
  await loadTrack(status.currentTrack, status.currentPlaybackContext);
});

/**
 * 热替换当前播放
 * 切换在线音质、或在线 URL 过期时调用：重新解析 URL 并从当前进度续播
 * @param forcePlay - 重载后强制播放
 * @returns 是否完成（成功或被更新的加载接管）；解析/加载失败返回 false，调用方据此决定是否跳曲
 */
export const reloadCurrentTrack = async (forcePlay?: boolean): Promise<boolean> => {
  const media = useMediaStore();
  const track = media.track;
  if (!track || track.source === "local") return false;
  const status = useStatusStore();
  const shouldPlay = forcePlay ?? status.isPlaying;
  const resumePosition = Math.round(playback.getCurrentTime());
  // 抢占加载令牌，与 loadTrack 互相取消
  const myToken = ++trackToken;
  // resolveTrackSource 联网解析较慢，先置加载态，让播放键立即给出反馈
  status.trackLoading = true;
  try {
    const loaded = await loadTrackSourceWithFallback(
      track,
      media.playbackContext,
      false,
      () => myToken === trackToken,
      true,
    );
    // 被更新的加载接管：由它负责结果，不算本次失败
    if (loaded.status === "cancelled") return true;
    if (loaded.status === "unresolved") {
      return false;
    }
    if (!loaded.result.ok) return false;
    if (resumePosition > 0) await seek(resumePosition);
    if (shouldPlay) await play();
    if (loaded.resolved.cacheRequest) {
      cacheScheduler.schedule(track.id, loaded.resolved.cacheRequest);
    }
    return true;
  } finally {
    if (myToken === trackToken) {
      status.trackLoading = false;
    }
  }
};

/**
 * 源失效恢复
 * 重载一次后仍失败则放弃跳曲
 */
export const recoverFromSourceFailure = async (): Promise<void> => {
  const track = useMediaStore().track;
  if (!track) return;
  // 本地文件源失效（文件被删/磁盘错误）没有重载意义，直接跳曲
  if (track.source === "local") {
    void queueDelegate?.nextTrack();
    return;
  }
  if (sourceRecoveryTrackId !== track.id) {
    sourceRecoveryTrackId = track.id;
    sourceRecoveryCount = 0;
  }
  // 最多重载一次
  if (sourceRecoveryCount >= 1) {
    sourceRecoveryCount = 0;
    void queueDelegate?.nextTrack();
    return;
  }
  sourceRecoveryCount++;
  // 重载失败（重新解析的 URL 仍失效 / 加载报错，且不会再有 sourceError 兜底）→ 立即跳曲
  const ok = await reloadCurrentTrack(true);
  if (!ok) {
    sourceRecoveryCount = 0;
    void queueDelegate?.nextTrack();
  }
};

/** 标签写入后恢复当前曲：暂停态加载 → seek 回原进度 → 视情况恢复播放 */
const resumeAfterTagWrite = async (
  track: Track,
  resumeMs: number,
  wasPlaying: boolean,
): Promise<void> => {
  if (!track.path) return;
  const myToken = ++trackToken;
  useMediaStore().setTrack(track);
  lyricLoader.beginLoad();
  const result = await load(track.path, false, track);
  if (myToken !== trackToken || !result.ok) return;
  if (resumeMs > 0) await seek(resumeMs);
  if (wasPlaying) await play();
};

/**
 * 写入本地文件标签并同步各处缓存。
 * 目标包含当前播放曲时：记录进度 → 停止释放文件句柄 → 写入 → 重载并恢复进度
 * @param edits - 标签编辑请求（按文件路径）
 * @returns 逐项写入结果；IPC 层失败时返回 null
 */
export const saveTrackTags = async (edits: TagEditRequest[]): Promise<TagWriteOutcome[] | null> => {
  if (edits.length === 0) return [];
  const media = useMediaStore();
  const status = useStatusStore();
  const current = media.track;
  const currentPath = current?.source === "local" ? current.path : undefined;
  const touchesCurrent = !!currentPath && edits.some((edit) => edit.path === currentPath);

  let resumeMs = 0;
  let wasPlaying = false;
  if (touchesCurrent) {
    resumeMs = Math.round(playback.getCurrentTime());
    wasPlaying = status.isPlaying;
    // Windows/macOS 下引擎持有文件句柄，必须先停止才能写入
    await window.api.player.stop();
  }

  const result = await window.api.library.writeTags(edits);
  if (!result.success || !result.data) {
    if (result.error) handleError(result.error);
    // 写入失败也要恢复被停掉的当前曲
    if (touchesCurrent && current) await resumeAfterTagWrite(current, resumeMs, wasPlaying);
    return null;
  }

  const updated = result.data
    .filter((outcome) => outcome.success && outcome.track)
    .map((outcome) => outcome.track!);
  if (updated.length > 0) {
    useLibraryStore().applyTrackUpdates(updated);
    queue.updateQueueTracks(updated);
  }

  if (touchesCurrent && current) {
    const newTrack = updated.find((track) => track.path === currentPath) ?? current;
    await resumeAfterTagWrite(newTrack, resumeMs, wasPlaying);
  }
  return result.data;
};
