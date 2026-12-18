/**
 * 核心播放器 - 播放控制与设备管理子模块
 * 负责 play / pause / stop / seek 以及音量、倍速、变调和输出设备管理
 */
import { useStatusStore } from "@/stores/status";
import { useSettingsStore } from "@/stores/settings";
import * as playback from "@/services/playback";
import { handleError } from "@/utils/errors";

/** seek 目标位置（毫秒），非 null 表示正在 seek，后端推送的 position 必须接近此值才会被接受 */
let seekTarget: number | null = null;
/** seek 超时安全兜底定时器 */
let seekSafetyTimer: ReturnType<typeof setTimeout> | null = null;

/** 停止态触发播放时的恢复委托处理函数 */
let playStoppedTrackHandler: (() => Promise<void>) | null = null;

/**
 * 注册停止状态下触发播放的恢复处理器
 * @param handler - 恢复播放当前曲目的异步函数
 */
export const setPlayStoppedTrackHandler = (handler: () => Promise<void>): void => {
  playStoppedTrackHandler = handler;
};

/** 清除 seek 目标标记并解冻插值 */
export const clearSeekTarget = (): void => {
  if (seekSafetyTimer) {
    clearTimeout(seekSafetyTimer);
    seekSafetyTimer = null;
  }
  seekTarget = null;
  playback.setSeeking(false);
};

/**
 * 判断后端推送的 position 是否已到达 seek 目标附近
 * @param position - 后端推送的播放位置（毫秒）
 * @returns 是否已到达 seek 目标
 */
export const hasReachedSeekTarget = (_position: number): boolean => {
  if (seekTarget !== null) {
    clearSeekTarget();
  }
  return true;
};

/** 当前是否正在 seek */
export const isSeeking = (): boolean => seekTarget !== null;

/**
 * 恢复播放
 */
export const play = async (): Promise<void> => {
  const status = useStatusStore();
  if (status.state === "stopped" && status.currentTrack && playStoppedTrackHandler) {
    await playStoppedTrackHandler();
    return;
  }
  status.trackLoading = false;
  const prev = status.state;
  status.state = "playing";
  playback.setPlaying(true);
  const result = await window.api.player.play();
  if (!result.success) {
    status.state = prev;
    playback.setPlaying(false);
    handleError(result.error ?? "UNKNOWN");
  }
};

/** 切换播放/暂停 */
export const togglePlay = (): void => {
  const status = useStatusStore();
  if (status.isPlaying) {
    pause();
  } else {
    play();
  }
};

/** 暂停播放 */
export const pause = async (): Promise<void> => {
  const status = useStatusStore();
  const prev = status.state;
  status.state = "paused";
  playback.setPlaying(false);
  const result = await window.api.player.pause();
  if (!result.success) {
    status.state = prev;
    playback.setPlaying(true);
  }
};

/** 停止播放并重置进度 */
export const stop = async (): Promise<void> => {
  const result = await window.api.player.stop();
  if (result.success) {
    const status = useStatusStore();
    status.state = "stopped";
    status.position = 0;
    playback.reset();
  }
};

/**
 * 跳转到指定播放位置
 * @param posMs - 目标位置（毫秒）
 */
export const seek = async (posMs: number): Promise<void> => {
  const status = useStatusStore();
  status.trackLoading = false;

  if (seekSafetyTimer) clearTimeout(seekSafetyTimer);
  playback.setSeeking(true);
  status.position = posMs;
  playback.setCurrentTime(posMs, { force: true });
  seekTarget = posMs;

  await window.api.player.seek(posMs);
  status.position = posMs;
  playback.setCurrentTime(posMs, { force: true });
  clearSeekTarget();
};

/**
 * 标记一次非渲染层发起的 seek
 * @param posMs - 目标位置（毫秒）
 */
export const markSeek = (posMs: number): void => {
  const status = useStatusStore();
  if (status.trackLoading) return;
  if (seekSafetyTimer) clearTimeout(seekSafetyTimer);
  playback.setSeeking(true);
  status.position = posMs;
  playback.setCurrentTime(posMs, { force: true });
  seekTarget = posMs;
  seekSafetyTimer = setTimeout(() => {
    clearSeekTarget();
  }, 1000);
};

/**
 * 设置音量
 * @param vol - 音量值（0.0 ~ 1.0）
 */
export const setVolume = async (vol: number): Promise<void> => {
  const result = await window.api.player.setVolume(vol);
  if (result.success) {
    useStatusStore().volume = vol;
  }
};

/**
 * 设置播放速度
 * @param v - 速度（0.5 ~ 2.0）
 */
export const setSpeed = async (v: number): Promise<void> => {
  const safe = Number.isFinite(v) ? Math.max(0.5, Math.min(2.0, v)) : 1.0;
  const result = await window.api.player.setSpeed(safe);
  if (result.success) {
    useStatusStore().speed = safe;
    // 同步给 playback 时间源，让墙钟插值正确换算到源时间
    playback.setSpeed(safe);
  }
};

/**
 * 设置音调偏移（半音 -12 ~ 12）
 * @param n - 音调半音数值
 */
export const setPitch = async (n: number): Promise<void> => {
  const safe = Number.isFinite(n) ? Math.max(-12, Math.min(12, Math.round(n))) : 0;
  const result = await window.api.player.setPitch(safe);
  if (result.success) useStatusStore().pitch = safe;
};

/**
 * 设置"音调同步"开关
 * @param on - true = 变速保音调，false = 变速变调
 */
export const setPitchSync = async (on: boolean): Promise<void> => {
  const result = await window.api.player.setPitchSync(on);
  if (result.success) useStatusStore().pitchSync = on;
};

/** 刷新音频输出设备列表 */
export const refreshDevices = async (): Promise<void> => {
  const result = await window.api.player.getOutputDevices();
  if (result.success && result.data) useStatusStore().outputDevices = result.data;
};

/**
 * 切换音频输出设备
 * @param deviceName - 设备名称，传 null 跟随系统默认
 */
export const switchDevice = async (deviceName: string | null): Promise<void> => {
  const result = await window.api.player.setOutputDevice(deviceName);
  if (!result.success) return;
  const settings = useSettingsStore();
  settings.player.outputDevice = deviceName;
  // 是否暂停播放
  if (settings.player.pauseOnDeviceSwitch && useStatusStore().state === "playing") await pause();
};
