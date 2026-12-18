/**
 * 核心播放器 Facade 统一门面
 * 整合播放控制 (controls)、音源解析与加载重试 (sourceResolver)、队列切歌调度 (queueController)，
 * 负责应用启动时的播放器初始化、系统配置挂载与生命周期管理
 */
import { handleEvent } from "./events";
import { useMediaStore } from "@/stores/media";
import { useSettingsStore } from "@/stores/settings";
import { useStatusStore } from "@/stores/status";
import { useStreamingStore } from "@/stores/streaming";
import { usePluginsStore } from "@/stores/plugins";
import * as queue from "@/stores/queue";
import * as playback from "@/services/playback";
import * as lyricLoader from "@/services/lyric/loader";
import * as cacheScheduler from "@/services/cacheScheduler";
import {
  disposeNextTrackPreload,
  installNextTrackPreloadWatchers,
  scheduleNextTrackPreload,
} from "@/services/nextTrackPreloader";
import { installPlayStats } from "./stats";
import { useFavorite } from "@/composables/useFavorite";
import {
  play,
  pause,
  togglePlay,
  stop,
  seek,
  markSeek,
  hasReachedSeekTarget,
  isSeeking,
  clearSeekTarget,
  setVolume,
  setSpeed,
  setPitch,
  setPitchSync,
  refreshDevices,
  switchDevice,
} from "./controls";
import {
  load,
  loadTrack,
  loadTrackSourceWithFallback,
  reloadCurrentTrack,
  recoverFromSourceFailure,
  saveTrackTags,
  type LoadOutcome,
  type LoadRuntimeOptions,
  type LoadSourceResult,
} from "./sourceResolver";
import {
  nextTrack,
  prevTrack,
  playAtIndex,
  playFrom,
  removeFromQueue,
  purgeDeletedTracks,
  insertToQueue,
  insertManyToQueue,
  playNow,
  moveInQueue,
  onQueueEnded,
  syncPlayMode,
  setRepeatMode,
  cycleRepeatMode,
  toggleShuffleMode,
  setShuffleMode,
  playHeartMode,
  exitHeartMode,
  playPersonalFm,
  dislikeFmTrack,
} from "./queueController";

// 重新导出所有子模块的核心方法与类型
export {
  play,
  pause,
  togglePlay,
  stop,
  seek,
  markSeek,
  hasReachedSeekTarget,
  isSeeking,
  clearSeekTarget,
  setVolume,
  setSpeed,
  setPitch,
  setPitchSync,
  refreshDevices,
  switchDevice,
  load,
  loadTrack,
  loadTrackSourceWithFallback,
  reloadCurrentTrack,
  recoverFromSourceFailure,
  saveTrackTags,
  nextTrack,
  prevTrack,
  playAtIndex,
  playFrom,
  removeFromQueue,
  purgeDeletedTracks,
  insertToQueue,
  insertManyToQueue,
  playNow,
  moveInQueue,
  onQueueEnded,
  syncPlayMode,
  setRepeatMode,
  cycleRepeatMode,
  toggleShuffleMode,
  setShuffleMode,
  playHeartMode,
  exitHeartMode,
  playPersonalFm,
  dislikeFmTrack,
};

export type { LoadOutcome, LoadRuntimeOptions, LoadSourceResult };

let unsubscribe: (() => void) | null = null;
let initialized = false;

/** 初始化播放器 */
export const initPlayer = async (): Promise<void> => {
  if (initialized) return;
  initialized = true;
  console.log("[player] init");

  // 先订阅底层事件，确保任何后续异步或外部 store 异常都不会影响播放事件推送
  if (unsubscribe) unsubscribe();
  unsubscribe = window.api.player.onEvent(handleEvent);

  // 从主进程同步后端配置，确保 system 设置可用
  const settings = useSettingsStore();
  try {
    await settings.syncSystem();
  } catch (err) {
    console.warn("[player] sync system settings failed:", err);
  }

  // 流媒体 store
  try {
    await useStreamingStore().init();
  } catch (err) {
    console.warn("[player] init streaming store failed:", err);
  }

  // 插件 store 与队列恢复
  try {
    void usePluginsStore().load();
    await queue.restoreQueue();
  } catch (err) {
    console.warn("[player] restore queue failed:", err);
  }

  const status = useStatusStore();
  // 兼容移除“不循环”前持久化的旧状态
  if ((status.repeatMode as string) === "off") status.repeatMode = "list";

  // 恢复上次的音量和播放模式到主进程
  try {
    await window.api.player.setVolume(status.volume);
    syncPlayMode();
  } catch (err) {
    console.warn("[player] sync volume/mode failed:", err);
  }

  // 应用渐入渐出配置
  try {
    const { fadeEnabled, fadeDuration, loudnessNormalization, equalizer } = settings.system.player;
    await window.api.player.setFadeDuration(fadeEnabled ? fadeDuration : 0);
    await window.api.player.setNormalizationEnabled(loudnessNormalization ?? false);
    if (equalizer) {
      await window.api.player.setEqualizerBands([...equalizer.bands]);
      await window.api.player.setPreampGain(equalizer.preamp);
      await window.api.player.setEqualizerEnabled(equalizer.enabled);
    }
  } catch (err) {
    console.warn("[player] apply audio settings failed:", err);
  }

  // 刷新设备列表并恢复上次选择的输出设备
  try {
    await refreshDevices();
    if (settings.player.outputDevice) {
      await window.api.player.setOutputDevice(settings.player.outputDevice);
    }
  } catch (err) {
    console.warn("[player] set output device failed:", err);
  }

  // 安装播放统计累加器
  installPlayStats();

  // 订阅主进程下发的歌词偏移变化
  const media = useMediaStore();
  const fav = useFavorite();
  watch(
    () => fav.isLiked(media.track),
    (liked) => window.api.player.syncLikeState(liked),
    { immediate: true },
  );

  window.api.nowPlaying.onLyricOffsetChange(({ offsetMs }) => {
    status.lyricOffsetMs = offsetMs;
    media.updateLyricIndex(playback.getCurrentTime() + offsetMs);
  });

  // 获取歌曲偏移
  try {
    const snap = await window.api.nowPlaying.requestSnapshot();
    status.lyricOffsetMs = snap.lyricOffsetMs;
  } catch (error) {
    console.error("[player] requestSnapshot failed", error);
  }

  const lastTrack = status.currentTrack;
  if (lastTrack) {
    const lastPosition = status.position;
    media.setTrack(lastTrack);
    media.setPlaybackContext(status.currentPlaybackContext);
    lyricLoader.beginLoad();
    const loaded = await loadTrackSourceWithFallback(
      lastTrack,
      status.currentPlaybackContext,
      settings.system.player.autoPlay,
      () => true,
    );
    if (loaded.status === "loaded" && loaded.result.ok) {
      if (settings.system.player.rememberLastTrack && lastPosition > 0) {
        await seek(lastPosition);
      }
      if (loaded.resolved.cacheRequest) {
        cacheScheduler.schedule(lastTrack.id, loaded.resolved.cacheRequest);
      }
    } else {
      status.state = "idle";
    }
  } else {
    status.state = "idle";
  }

  // 下一首预载的监听器
  installNextTrackPreloadWatchers();
  scheduleNextTrackPreload();
};

/** 清理事件订阅与预加载监听 */
export const disposePlayer = (): void => {
  disposeNextTrackPreload();
  if (unsubscribe) {
    unsubscribe();
    unsubscribe = null;
  }
};
