/**
 * 全局热键 IPC 桥接 (适配 Tauri 2 global-shortcut)
 */

import { defaultHotkeyBindings } from "@shared/defaults/hotkeys";
import type { HotkeyActionId, HotkeyBinding, HotkeyConfig } from "@shared/types/hotkey";

export const hotkeyBridge = {
  getAll: async (): Promise<HotkeyConfig> => {
    const saved = localStorage.getItem("splayer:hotkey:config");
    let cfg: HotkeyConfig = {
      bindings: { ...defaultHotkeyBindings },
      globalEnabled: true,
    };
    if (saved) {
      try {
        const parsed = JSON.parse(saved);
        cfg = {
          bindings: { ...defaultHotkeyBindings, ...parsed.bindings },
          globalEnabled: parsed.globalEnabled ?? true,
        };
      } catch {}
    }

    if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("hotkey_set_global_enabled", { enabled: cfg.globalEnabled });
        if (cfg.globalEnabled) {
          for (const [id, binding] of Object.entries(cfg.bindings)) {
            if (binding?.global) {
              try {
                await invoke("hotkey_register", { id, accelerator: binding.global });
              } catch (err) {
                console.warn("[hotkey] register failed for", id, binding.global, err);
              }
            }
          }
        }
      } catch (e) {
        console.warn("[hotkey] getAll sync to native failed", e);
      }
    }
    return cfg;
  },

  set: async (id: HotkeyActionId, binding: HotkeyBinding): Promise<HotkeyConfig> => {
    const cfg = await hotkeyBridge.getAll();
    cfg.bindings[id] = binding;
    localStorage.setItem("splayer:hotkey:config", JSON.stringify(cfg));

    if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        if (binding.global && cfg.globalEnabled) {
          await invoke("hotkey_register", { id, accelerator: binding.global });
        } else {
          const oldGlobal = defaultHotkeyBindings[id]?.global;
          if (oldGlobal) {
            await invoke("hotkey_unregister", { accelerator: oldGlobal });
          }
        }
      } catch (e) {
        console.warn("[hotkey] set native invoke failed", e);
      }
    }
    return cfg;
  },

  reset: async (id?: HotkeyActionId): Promise<HotkeyConfig> => {
    const cfg = await hotkeyBridge.getAll();
    if (id) {
      cfg.bindings[id] = { ...defaultHotkeyBindings[id] };
    } else {
      cfg.bindings = { ...defaultHotkeyBindings };
    }
    localStorage.setItem("splayer:hotkey:config", JSON.stringify(cfg));

    if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("hotkey_unregister_all");
        if (cfg.globalEnabled) {
          for (const [actId, binding] of Object.entries(cfg.bindings)) {
            if (binding?.global) {
              await invoke("hotkey_register", { id: actId, accelerator: binding.global });
            }
          }
        }
      } catch (e) {
        console.warn("[hotkey] reset native invoke failed", e);
      }
    }
    return cfg;
  },

  setGlobalEnabled: async (enabled: boolean): Promise<HotkeyConfig> => {
    const cfg = await hotkeyBridge.getAll();
    cfg.globalEnabled = enabled;
    localStorage.setItem("splayer:hotkey:config", JSON.stringify(cfg));

    if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        await invoke("hotkey_set_global_enabled", { enabled });
      } catch (e) {
        console.warn("[hotkey] setGlobalEnabled native invoke failed", e);
      }
    }
    return cfg;
  },

  probe: async (accelerator: string): Promise<boolean> => {
    return Boolean(accelerator && accelerator.length > 0);
  },

  getConflicts: async () => [],

  onTrigger: (callback: (id: HotkeyActionId) => void) => {
    let unlisten: (() => void) | null = null;
    if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
      import("@tauri-apps/api/event").then(({ listen }) => {
        listen<string>("hotkey:trigger", (event) => {
          if (event.payload) {
            callback(event.payload as HotkeyActionId);
          }
        }).then((fn) => {
          unlisten = fn;
        });
      });
    }
    return () => {
      unlisten?.();
    };
  },

  onConflicts: () => () => {},
};
