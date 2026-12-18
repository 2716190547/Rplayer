import { getCurrentTime, getDuration, isPlaying } from "@/services/playback";
import { isAnimationFrozen } from "@/services/traySleep";

/**
 * 高频播放时间 composable
 *
 * 通过 RAF 循环读取非响应式时间源，不触发 Vue 响应式系统。
 * 支持显式 start/stop 控制，在进托盘休眠时自动挂起，避免不需要时白跑 RAF。
 *
 * @param onTick 每帧回调，接收当前播放位置（毫秒，整数）和总时长（毫秒，整数）
 * @returns { start, stop } 手动控制 RAF 循环
 */
export const usePlaybackTime = (
  onTick: (currentMs: number, durationMs: number, playing: boolean) => void,
): { start: () => void; stop: () => void } => {
  let rafId: number | null = null;
  let active = false;

  const tick = (): void => {
    if (isAnimationFrozen.value) {
      rafId = null;
      return;
    }
    onTick(Math.round(getCurrentTime()), Math.round(getDuration()), isPlaying());
    rafId = requestAnimationFrame(tick);
  };

  const start = (): void => {
    active = true;
    if (rafId !== null || isAnimationFrozen.value) return;
    rafId = requestAnimationFrame(tick);
  };

  const stop = (): void => {
    active = false;
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      rafId = null;
    }
  };

  watch(isAnimationFrozen, (frozen) => {
    if (frozen) {
      if (rafId !== null) {
        cancelAnimationFrame(rafId);
        rafId = null;
      }
    } else if (active) {
      start();
    }
  });

  onUnmounted(stop);

  return { start, stop };
};
