import type { Track, TrackSource } from "@shared/types/player";
import type { Platform } from "@shared/types/platform";
import type { QualityLevel } from "@/utils/quality";
import { useStreamingStore } from "@/stores/streaming";
import { useSettingsStore } from "@/stores/settings";
import { usePluginsStore } from "@/stores/plugins";
import { useUserStore } from "@/stores/user";
import { resolveNeteaseUrl } from "@/apis/song/netease";
import { ErrorCode } from "@shared/types/errors";
import { handleError } from "@/utils/errors";
import { safeGetTrackTitle, safeGetArtistString, ensureSafeTrack } from "@/utils/trackCompat";
import { playDebugLogger } from "@/utils/debugLogger";
import * as webAudioCache from "@/services/webAudioCache";

/** 在线平台 source → 插件 source key */
const PLATFORM_TO_PLUGIN_SOURCE: Record<Platform, string> = {
  netease: "wy",
  qqmusic: "tx",
  kugou: "kg",
};

/** 解析选项 */
export interface ResolveTrackSourceOptions {
  /** 要跳过的插件 ID 列表 */
  skipPluginIds?: readonly string[];
  /** 是否跳过官方在线接口，直接进入插件兜底 */
  skipOfficialOnline?: boolean;
  /** 是否静默解析 */
  silent?: boolean;
  /** 流媒体 PlaySessionId，用于预载时隔离当前播放会话 */
  streamingPlaySessionId?: string;
}

/**
 * 检查给定 source 是否为在线平台
 * @param source - 要检查的 source
 */
const isOnlinePlatform = (source: TrackSource): source is Platform =>
  source === "netease" || source === "qqmusic" || source === "kugou";

/**
 * 派生缓存键
 * netease 把音质档位并入键，使不同音质的同一首歌互不覆盖
 * @param track - 要解析的 track
 * @param songLevel - 在线歌曲音质档位
 * @returns 派生缓存键，如果该 track 不参与歌曲缓存则返回 null
 */
export const cacheKeyForTrack = (track: Track, songLevel: QualityLevel): string | null => {
  if (track.source === "streaming" && track.serverId && track.originalId) {
    return `s:${track.serverId}:${track.originalId}:`;
  }
  if (track.source === "netease" && track.id) {
    return `o:netease:${track.id}:${songLevel}`;
  }
  if (isOnlinePlatform(track.source) && track.id) {
    return `o:${track.source}:${track.id}:`;
  }
  return null;
};

/** 在线 URL 解析结果 */
export type OnlineResolveResult =
  | {
      ok: true;
      url: string;
      isTrial: boolean;
      provider: "official" | "plugin" | "trial";
      pluginId?: string;
    }
  | { ok: false; errorCode: ErrorCode };

/**
 * 经插件解析在线音频源 URL
 * @param track - 要解析的 track
 * @param quality - 音质档位（播放默认 hq，下载传下载档位）
 * @returns 解析结果，失败时带原因码
 */
export const resolveByPlugin = async (
  track: Track,
  quality: QualityLevel = "hq",
  skipPluginIds: readonly string[] = [],
): Promise<OnlineResolveResult> => {
  const fail = (errorCode: ErrorCode): OnlineResolveResult => ({ ok: false, errorCode });
  if (!isOnlinePlatform(track.source)) return fail(ErrorCode.URL_RESOLVE_FAILED);
  const pluginSource = PLATFORM_TO_PLUGIN_SOURCE[track.source];
  if (!pluginSource) return fail(ErrorCode.URL_RESOLVE_FAILED);
  const skip = new Set(skipPluginIds);
  const plugins = usePluginsStore();
  if (!plugins.loaded) {
    await plugins.load();
  }
  let candidates = plugins.list.filter(
    (info) =>
      !skip.has(info.manifest.id) &&
      info.enabled &&
      info.status.state === "ready" &&
      info.status.sources[pluginSource]?.actions.includes("musicUrl"),
  );
  if (candidates.length === 0) {
    const list = await window.api.plugins.list();
    candidates = list.filter((info) => info.enabled && info.status.state === "ready");
  }
  ensureSafeTrack(track);
  const title = safeGetTrackTitle(track);
  const singer = safeGetArtistString(track, "/");
  const totalSec = track.duration > 0 ? Math.round(track.duration / 1000) : 0;
  const interval =
    totalSec > 0
      ? `${Math.floor(totalSec / 60)
          .toString()
          .padStart(2, "0")}:${(totalSec % 60).toString().padStart(2, "0")}`
      : null;
  const musicInfo = {
    id: track.id,
    songmid: track.id,
    songId: track.id,
    name: title,
    title,
    singer,
    artist: singer,
    source: pluginSource,
    interval,
    duration: track.duration,
    meta: {
      songId: track.id,
      albumName: track.album?.name ?? "",
      albumId: track.album?.id,
      picUrl: track.cover ?? null,
    },
  };
  playDebugLogger.startTimer(`plugin_${track.id}`);
  for (const plugin of candidates) {
    try {
      const res = await window.api.plugins.resolveUrl({
        pluginId: plugin.manifest.id,
        source: pluginSource,
        quality,
        musicInfo,
      });
      if (res?.url) {
        const cost = playDebugLogger.endTimer(`plugin_${track.id}`);
        playDebugLogger.log({
          trackId: track.id,
          title,
          artist: singer,
          stage: "resolve_plugin",
          status: "success",
          durationMs: cost,
          message: `通过插件 [${plugin.manifest.name}] 成功解析音源`,
          details: { url: res.url },
        });
        return {
          ok: true,
          url: res.url,
          isTrial: false,
          provider: "plugin",
          pluginId: plugin.manifest.id,
        };
      }
    } catch (err) {
      console.warn("[plugin] resolveUrl failed", plugin.manifest.id, err);
    }
  }
  const cost = playDebugLogger.endTimer(`plugin_${track.id}`);
  playDebugLogger.log({
    trackId: track.id,
    title,
    artist: singer,
    stage: "resolve_plugin",
    status: "warn",
    durationMs: cost,
    message: "所有插件换源未命中候选",
  });
  return fail(ErrorCode.URL_RESOLVE_FAILED);
};

/**
 * 解析在线音频源 URL
 * @param track - 要解析的 track
 * @param songLevel - 在线歌曲音质档位（仅内置官方接口生效）
 */
const resolveOnlineUrl = async (
  track: Track,
  songLevel: QualityLevel,
  options: ResolveTrackSourceOptions = {},
): Promise<OnlineResolveResult> => {
  ensureSafeTrack(track);
  const title = safeGetTrackTitle(track);
  const singer = safeGetArtistString(track, "/");
  const settings = useSettingsStore();
  let trialUrl: string | null = null;
  let officialErrorCode: ErrorCode | null = null;

  // 1. 若当前曲目为 VIP 专享或受限歌曲，优先走 UNM 全网多源无损解锁，杜绝播放网易云官方 VIP 提示语音
  const anyTrack = track as any;
  const isCloudTrack = Boolean(anyTrack.cloud || anyTrack.pc?.cloud);
  const isVipTrack = !isCloudTrack && Boolean(
    track.vip ||
    anyTrack.fee === 1 ||
    anyTrack.fee === 4 ||
    anyTrack.fee === 8 ||
    anyTrack.privilege?.fee === 1 ||
    anyTrack.privilege?.fee === 4 ||
    anyTrack.privilege?.fee === 8 ||
    anyTrack.privilege?.cp === 0 ||
    (anyTrack.privilege?.st != null && anyTrack.privilege?.st < 0) ||
    anyTrack.noCopyrightRcmd != null ||
    (track.duration > 0 && track.duration <= 50000 && track.source === "netease")
  );

  playDebugLogger.log({
    trackId: track.id,
    title,
    artist: singer,
    stage: "resolve_online",
    status: "info",
    message: `开始解析在线音频 [${title} - ${singer}] (VIP标记: ${isVipTrack ? "是" : "否"})`,
  });

  if (isVipTrack && !options.skipOfficialOnline) {
    playDebugLogger.log({
      trackId: track.id,
      title,
      artist: singer,
      stage: "resolve_vip_bypass",
      status: "info",
      message: "检测到 VIP/受限 歌曲，优先触发全网多源无损解灰降级链",
    });
    const pluginResolved = await resolveByPlugin(track, "hq", options.skipPluginIds ?? []);
    if (pluginResolved.ok) return pluginResolved;
  }

  // 2. 官方接口解析
  if (track.source === "netease" && !options.skipOfficialOnline) {
    const user = useUserStore();
    try {
      playDebugLogger.startTimer(`official_${track.id}`);
      const resolved = await resolveNeteaseUrl(track, songLevel, {
        authenticated: user.isLoggedIn,
        validate: () => user.fetchStatus(),
      });
      const cost = playDebugLogger.endTimer(`official_${track.id}`);
      if (!resolved.available) {
        officialErrorCode = resolved.errorCode;
        playDebugLogger.log({
          trackId: track.id,
          title,
          artist: singer,
          stage: "resolve_official",
          status: "warn",
          durationMs: cost,
          message: "官方在线源不可用，进入备用换源链",
        });
      } else if (!resolved.isTrial) {
        playDebugLogger.log({
          trackId: track.id,
          title,
          artist: singer,
          stage: "resolve_official",
          status: "success",
          durationMs: cost,
          message: "官方完整音频解析成功",
          details: { url: resolved.url },
        });
        return { ok: true, url: resolved.url, isTrial: false, provider: "official" };
      } else {
        trialUrl = resolved.url;
        playDebugLogger.log({
          trackId: track.id,
          title,
          artist: singer,
          stage: "resolve_official",
          status: "warn",
          durationMs: cost,
          message: "官方仅返回试听残篇，触发全网换源兜底",
        });
      }
    } catch (err) {
      console.warn("[audio-source] official URL resolve failed:", err);
      officialErrorCode = ErrorCode.URL_RESOLVE_FAILED;
    }
  }

  // 3. 官方解析失败或属于试听片段时，立即调用 UNM 引擎获取全曲直链
  const pluginResolved = await resolveByPlugin(track, "hq", options.skipPluginIds ?? []);
  if (pluginResolved.ok) return pluginResolved;

  // 彻底杜绝播放 45 秒截断试听片段，若全网多源无解直接提示无版权或需要 VIP
  if (trialUrl || isVipTrack) {
    playDebugLogger.log({
      trackId: track.id,
      title,
      artist: singer,
      stage: "resolve_vip_bypass",
      status: "warn",
      message: `全网多源降级链全部耗尽，该曲目为版权专享/VIP限制 (官方试听片段: ${Boolean(trialUrl)})`,
    });
    return { ok: false, errorCode: ErrorCode.NETEASE_VIP_REQUIRED };
  }

  if (officialErrorCode) return { ok: false, errorCode: officialErrorCode };
  return pluginResolved;
};

/**
 * 解析结果
 * - fromCache 为 true 时表示音源直接命中本地缓存
 * - cacheRequest 存在时表示尚未缓存，调用方应在合适时机（如播放达到阈值后）触发它
 */
export interface ResolvedTrackSource {
  source: string;
  fromCache: boolean;
  provider: "local" | "cache" | "streaming" | "official" | "plugin" | "trial";
  pluginId?: string;
  cacheRequest?: () => Promise<void>;
}

/**
 * 记录解析错误，支持静默模式抑制
 * @param err - 错误信息或错误码
 * @param silent - 是否开启静默模式
 */
const reportLoadError = (err: ErrorCode | string, silent?: boolean): void => {
  if (!silent) handleError(err);
};

/**
 * 根据 track 信息解析出最终的音频源 URL
 * @param track - 要解析的 track
 */
export const resolveTrackSource = async (
  track: Track,
  options: ResolveTrackSourceOptions = {},
): Promise<ResolvedTrackSource | null> => {
  ensureSafeTrack(track);
  const title = safeGetTrackTitle(track);
  const singer = safeGetArtistString(track, "/");

  // 本地文件
  if (track.source === "local") {
    const localPath = track.cueAudioPath ?? track.path;
    return localPath ? { source: localPath, fromCache: false, provider: "local" } : null;
  }
  const settings = useSettingsStore();
  const songLevel = settings.player.songLevel;
  const cacheKey = cacheKeyForTrack(track, songLevel);
  const isWeb = typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__;
  const cacheEnabled = (isWeb || settings.system.cache?.songCache?.enabled === true) && cacheKey !== null;
  if (cacheEnabled) {
    const cached = await window.api.cache.song.lookup(cacheKey!);
    if (cached) {
      if (isWeb) {
        void webAudioCache.applyCachedMetadata(track, cacheKey!);
      }
      return { source: cached, fromCache: true, provider: "cache" };
    }
  }
  // 流媒体
  if (track.source === "streaming") {
    try {
      const store = useStreamingStore();
      const streamUrl = await store.getStreamUrl(
        track,
        options.streamingPlaySessionId
          ? { playSessionId: options.streamingPlaySessionId }
          : undefined,
      );
      const result: ResolvedTrackSource = {
        source: streamUrl,
        fromCache: false,
        provider: "streaming",
      };
      if (cacheEnabled && (isWeb || settings.system.cache.songCache.cacheStreaming)) {
        // 缓存下载用独立 PlaySessionId
        result.cacheRequest = async () => {
          try {
            const cacheUrl = await store.getStreamUrl(track, {
              playSessionId: crypto.randomUUID(),
            });
            void window.api.cache.song.fetch(cacheKey, "streaming", cacheUrl);
          } catch (err) {
            console.warn("[cache] streaming getStreamUrl failed", err);
          }
        };
      }
      return result;
    } catch (err) {
      reportLoadError(err instanceof Error ? err.message : String(err), options.silent);
      return null;
    }
  }
  // 在线源（netease / qqmusic / kugou）
  if (isOnlinePlatform(track.source)) {
    try {
      const resolved = await resolveOnlineUrl(track, songLevel, options);
      if (!resolved.ok) {
        playDebugLogger.log({
          trackId: track.id,
          title,
          artist: singer,
          stage: "resolve_finish",
          status: "error",
          message: `在线音源解析失败 (错误码: ${resolved.errorCode})`,
        });
        reportLoadError(resolved.errorCode, options.silent);
        return null;
      }
      const url = resolved.url;
      const result: ResolvedTrackSource = {
        source: url,
        fromCache: false,
        provider: resolved.provider,
        pluginId: resolved.pluginId,
      };
      playDebugLogger.log({
        trackId: track.id,
        title,
        artist: singer,
        stage: "resolve_finish",
        status: "success",
        message: `音源解析成功 [提供方: ${resolved.provider}]`,
        details: { url },
      });
      if (cacheEnabled && !resolved.isTrial) {
        result.cacheRequest = async () => {
          void window.api.cache.song.fetch(cacheKey, track.source, url);
        };
      }
      return result;
    } catch (err) {
      playDebugLogger.log({
        trackId: track.id,
        title,
        artist: singer,
        stage: "resolve_finish",
        status: "error",
        message: `音源解析异常: ${String(err)}`,
      });
      reportLoadError(err instanceof Error ? err.message : String(err), options.silent);
      return null;
    }
  }
  return null;
};
