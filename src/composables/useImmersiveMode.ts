import type { Ref } from "vue";
import { useSettingsStore } from "@/stores/settings";

/** 沉浸模式闲置时间（ms） */
const IMMERSIVE_IDLE_MS = 3000;

/**
 * 全屏播放器沉浸模式
 * 闲置指定时间后自动隐藏顶栏/底栏，鼠标移动时恢复。移动端禁用自动沉浸避免控制死锁。
 * @param isPlayerExpanded - 播放器是否展开
 */
export const useImmersiveMode = (isPlayerExpanded: Ref<boolean>) => {
  const settings = useSettingsStore();
  const isMobile = useMediaQuery("(max-width: 768px)");

  const immersive = ref(false);
  const barHovered = ref(false);
  let idleTimer: ReturnType<typeof setTimeout> | undefined;

  // 移动端/触屏窄屏下禁用自动沉浸隐藏，避免操作栏消失造成无法退出与切歌
  const enabled = computed(
    () => !isMobile.value && settings.player.autoImmersive && isPlayerExpanded.value,
  );

  const armIdle = (): void => {
    clearTimeout(idleTimer);
    immersive.value = false;
    if (!enabled.value) return;
    idleTimer = setTimeout(() => {
      if (!barHovered.value) immersive.value = true;
    }, IMMERSIVE_IDLE_MS);
  };

  /** 手动唤醒控件栏（触屏点击或按键） */
  const wake = (): void => {
    armIdle();
  };

  const onPlayerMouseEnter = (): void => armIdle();

  const onPlayerMouseLeave = (): void => {
    clearTimeout(idleTimer);
    if (enabled.value) immersive.value = true;
  };

  const onMainMove = (): void => {
    if (!barHovered.value) armIdle();
  };

  const onBarEnter = (): void => {
    barHovered.value = true;
    clearTimeout(idleTimer);
    immersive.value = false;
  };

  const onBarLeave = (): void => {
    barHovered.value = false;
    armIdle();
  };

  watch(enabled, (on) => {
    if (!on) {
      clearTimeout(idleTimer);
      immersive.value = false;
      barHovered.value = false;
    }
  });

  onBeforeUnmount(() => clearTimeout(idleTimer));

  return {
    immersive,
    wake,
    onPlayerMouseEnter,
    onPlayerMouseLeave,
    onMainMove,
    onBarEnter,
    onBarLeave,
  };
};
