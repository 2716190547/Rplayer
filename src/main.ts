import "@/bridge";
import "virtual:uno.css";
import "@/styles/global.css";

import piniaPersistedstate from "pinia-plugin-persistedstate";
import App from "./App.vue";
import router from "./router";
import i18n from "./i18n";

import { useThemeStore } from "./stores/theme";
import { useSettingsStore } from "./stores/settings";
import { useHotkeyStore } from "./stores/hotkey";
import { usePluginsStore } from "./stores/plugins";
import { useUserStore } from "./stores/user";
import { initPlayer } from "./core/player";
import { installHotkeyManager } from "./core/hotkey/manager";
import { vRipple } from "./directives/ripple";
import { initTraySleepListener } from "./services/traySleep";

const pinia = createPinia();
pinia.use(piniaPersistedstate);

const app = createApp(App);
app.directive("ripple", vRipple);
app.use(pinia);
app.use(router);
app.use(i18n);

// 初始化主题与托盘轻量休眠监听
useThemeStore().init();
initTraySleepListener();

// 同步语言设置
watch(
  () => useSettingsStore().locale,
  (v) => {
    i18n.global.locale.value = v;
    window.api.system.setLocale(v);
  },
  { immediate: true },
);

/** splash 笔画动画总时长（ms） */
const SPLASH_ANIM_MS = 1800;

/** 移除 splash 层 */
const removeSplash = (): void => {
  const el = document.getElementById("app-loading");
  if (!el) return;
  el.classList.add("hidden");
  el.style.opacity = "0";
  el.style.pointerEvents = "none";
  setTimeout(() => {
    try {
      el.remove();
    } catch {}
  }, 350);
};

// 挂载应用
app.mount("#app");

// 快捷键切换开发者工具 (F12 或 Ctrl+Shift+I)
window.addEventListener("keydown", (e) => {
  if (e.key === "F12" || (e.ctrlKey && e.shiftKey && (e.key === "I" || e.key === "i"))) {
    e.preventDefault();
    void window.api.window.toggleDevTools();
  }
});

// 兜底：确保 2 秒内无论何种情况启动蒙层必定移除
setTimeout(removeSplash, SPLASH_ANIM_MS);

// 初始化程序
router.isReady().then(() => {
  removeSplash();
  // 初始化内置插件与音源解锁器
  usePluginsStore().load().catch(console.error);
  // 自动恢复用户登录态
  useUserStore().fetchStatus().catch(console.error);
  // 初始化播放器
  initPlayer().catch(console.error);
  // 初始化快捷键
  useHotkeyStore()
    .init()
    .then(installHotkeyManager)
    .catch((err) => console.error("[hotkey] init failed", err));
}).catch((err) => {
  console.error("[router] isReady error:", err);
  removeSplash();
});
