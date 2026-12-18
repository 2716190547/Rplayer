/**
 * 系统状态与辅助功能桥接
 */

export const systemBridge = {
  installType: "portable" as const,
  platform: typeof navigator !== "undefined" && navigator.userAgent.includes("Mac") ? "darwin" : "win32",
  osInfo: {
    type: typeof navigator !== "undefined" && navigator.userAgent.includes("Mac") ? "Darwin" : "Windows_NT",
    arch: "arm64",
    release: "14.0",
  },
  toggleDevTools: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("window_toggle_devtools");
      }
    } catch (e) {
      console.warn("[system] toggleDevTools error:", e);
    }
  },
  showInExplorer: async () => {},
  openLogsDir: async () => {},
  setLocale: (locale: string) => {
    localStorage.setItem("locale", locale);
  },
  focusMainWindow: async () => {},
  openSettings: async () => {},
  onOpenSettings: () => () => {},
  listFonts: async () => ["Microsoft YaHei", "Segoe UI", "PingFang SC", "sans-serif"],
  fetchRemoteBytes: async (url: string) => {
    const res = await fetch(url);
    return await res.arrayBuffer();
  },
  saveFile: async () => {},
  relaunch: async () => {
    window.location.reload();
  },
  testNetworkProxy: async () => ({ ok: true, delay: 50 }),
  onProtocolUrl: () => () => {},
  consumePendingProtocolUrl: async () => null,
};
