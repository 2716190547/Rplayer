/**
 * 本地存储配置管理器 (适配 Web & Tauri)
 */

const configStore: Record<string, any> = (() => {
  try {
    const raw = localStorage.getItem("splayer_config");
    return raw ? JSON.parse(raw) : {};
  } catch {
    return {};
  }
})();

function saveConfig() {
  try {
    localStorage.setItem("splayer_config", JSON.stringify(configStore));
  } catch (e) {
    console.warn("Save config failed:", e);
  }
}

export const configBridge = {
  get: async (keyPath: string) => {
    const keys = keyPath.split(".");
    let cur = configStore;
    for (const k of keys) {
      if (cur && typeof cur === "object" && k in cur) {
        cur = cur[k];
      } else {
        return undefined;
      }
    }
    return cur;
  },
  set: async (keyPath: string, value: unknown) => {
    const keys = keyPath.split(".");
    let cur = configStore;
    for (let i = 0; i < keys.length - 1; i++) {
      const k = keys[i];
      if (!cur[k] || typeof cur[k] !== "object") cur[k] = {};
      cur = cur[k];
    }
    cur[keys[keys.length - 1]] = value;
    saveConfig();
  },
  getAll: async () => ({ ...configStore }),
  reset: async () => {
    Object.keys(configStore).forEach((k) => delete configStore[k]);
    saveConfig();
  },
  replaceAll: async (newConfig: any) => {
    Object.assign(configStore, newConfig);
    saveConfig();
  },
  exportToFile: async () => ({ ok: true }),
  importFromFile: async () => ({ ok: false, reason: "canceled" as const }),
};
