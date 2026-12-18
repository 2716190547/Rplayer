/**
 * 窗口控制 IPC 桥接 (适配 Tauri 原生窗口)
 */

export const windowBridge = {
  openDesktopLyric: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        const isOpen = await invoke<boolean>("window_is_desktop_lyric_open");
        if (!isOpen) await invoke("window_toggle_desktop_lyric");
      }
    } catch (e) {
      console.warn("[window] openDesktopLyric error:", e);
    }
  },
  closeDesktopLyric: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        const isOpen = await invoke<boolean>("window_is_desktop_lyric_open");
        if (isOpen) await invoke("window_toggle_desktop_lyric");
      }
    } catch (e) {
      console.warn("[window] closeDesktopLyric error:", e);
    }
  },
  toggleDesktopLyric: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        return await invoke<boolean>("window_toggle_desktop_lyric");
      }
    } catch (e) {
      console.warn("[window] toggleDesktopLyric error:", e);
    }
    return false;
  },
  isDesktopLyricOpen: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        return await invoke<boolean>("window_is_desktop_lyric_open");
      }
    } catch (e) {
      return false;
    }
    return false;
  },
  onDesktopLyricVisibilityChange: () => () => {},
  toggleDynamicIsland: async () => {},
  closeDynamicIsland: async () => {},
  isDynamicIslandOpen: async () => false,
  onDynamicIslandVisibilityChange: () => () => {},
  toggleTaskbarLyric: async () => {},
  closeTaskbarLyric: async () => {},
  isTaskbarLyricOpen: async () => false,
  onTaskbarLyricVisibilityChange: () => () => {},
  minimize: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("window_minimize");
      }
    } catch (e) {
      console.warn("[window] minimize error:", e);
    }
  },
  toggleMaximize: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("window_toggle_maximize");
      }
    } catch (e) {
      console.warn("[window] toggleMaximize error:", e);
    }
  },
  isMaximized: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        return await invoke<boolean>("window_is_maximized");
      }
    } catch (e) {
      console.warn("[window] isMaximized error:", e);
    }
    return false;
  },
  onMaximizeChange: () => () => {},
  toggleFullscreen: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        const fs = await getCurrentWindow().isFullscreen();
        await getCurrentWindow().setFullscreen(!fs);
      }
    } catch (e) {
      console.warn("[window] toggleFullscreen error:", e);
    }
  },
  isFullscreen: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { getCurrentWindow } = await import("@tauri-apps/api/window");
        return await getCurrentWindow().isFullscreen();
      }
    } catch (e) {
      console.warn("[window] isFullscreen error:", e);
    }
    return false;
  },
  onFullscreenChange: () => () => {},
  hide: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("window_hide");
      }
    } catch (e) {
      console.warn("[window] hide error:", e);
    }
  },
  show: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("window_show");
      }
    } catch (e) {
      console.warn("[window] show error:", e);
    }
  },
  toggleDevTools: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("window_toggle_devtools");
      }
    } catch (e) {
      console.warn("[window] toggleDevTools error:", e);
    }
  },
  quit: async () => {
    try {
      if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("window_close");
      }
    } catch (e) {
      console.warn("[window] quit error:", e);
    }
  },
};
