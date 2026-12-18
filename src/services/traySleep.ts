import { ref } from "vue";
import { useStatusStore } from "@/stores/status";

/** 是否处于托盘隐藏态（动画冻结，暂停 RAF 与渲染循环） */
export const isAnimationFrozen = ref(false);

/** 记录进托盘前全屏播放器是否处于展开状态 */
let wasPlayerExpanded = false;

/**
 * 进入托盘轻量化流程：
 * 1. 立即冻结所有动画与 RAF 循环
 * 2. 自动收起全屏播放器，彻底卸载重度歌词 DOM、WebGL 上下文与模糊画布
 */
export function enterTraySleep(): void {
  isAnimationFrozen.value = true;
  try {
    const status = useStatusStore();
    if (status.isPlayerExpanded) {
      wasPlayerExpanded = true;
      status.isPlayerExpanded = false;
    }
  } catch {}
}

/**
 * 退出托盘休眠，快速唤醒视图与恢复全屏状态
 */
export function exitTraySleep(): void {
  isAnimationFrozen.value = false;
  try {
    if (wasPlayerExpanded) {
      wasPlayerExpanded = false;
      const status = useStatusStore();
      status.isPlayerExpanded = true;
    }
  } catch {}
}

/**
 * 初始化托盘休眠与轻量化状态监听器
 */
export function initTraySleepListener(): void {
  if (typeof window === "undefined") return;

  if ((window as any).__TAURI_INTERNALS__) {
    import("@tauri-apps/api/event")
      .then(({ listen }) => {
        listen<boolean>("tray:sleep", (event) => {
          if (event.payload) {
            enterTraySleep();
          } else {
            exitTraySleep();
          }
        }).catch((err) => {
          console.warn("[TraySleep] 监听 tray:sleep 失败:", err);
        });
      })
      .catch((err) => {
        console.warn("[TraySleep] 引入 event 模块失败:", err);
      });
  }

  document.addEventListener("visibilitychange", () => {
    if (document.visibilityState === "visible") {
      exitTraySleep();
    } else {
      enterTraySleep();
    }
  });

  window.addEventListener("focus", () => {
    exitTraySleep();
  });
}
