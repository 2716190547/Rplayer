/**
 * 插件与 UNM 智能音源解锁桥接
 */

import { resolvePlayableUrl } from "../unm";

export const pluginsBridge = {
  list: async () => [
    {
      manifest: {
        id: "builtin-unm",
        name: "UNM 智能音源解锁引擎 (Tauri/Rust)",
        version: "1.0.0",
        author: "SPlayer-Tauri",
        description: "内置多源智能降级与 VIP 歌曲解锁支持",
      },
      enabled: true,
      status: {
        state: "ready",
        sources: {
          wy: { actions: ["musicUrl"] },
          tx: { actions: ["musicUrl"] },
          kg: { actions: ["musicUrl"] },
        },
      },
    },
  ],
  install: async () => {},
  pickAndInstall: async () => {},
  installFromUrl: async () => {},
  uninstall: async () => {},
  setEnabled: async () => {},
  setSetting: async () => {},
  checkUpdate: async () => {},
  applyUpdate: async () => {},
  // 核心音源解析入口：被 audioSource.ts 的 resolveByPlugin 调用
  resolveUrl: async (args: any) => {
    const musicInfo = args?.musicInfo;
    if (!musicInfo) return null;
    const res = await resolvePlayableUrl({
      id: musicInfo.id || musicInfo.songId,
      name: musicInfo.name || musicInfo.title || "",
      singer: musicInfo.singer || musicInfo.artist || "",
      album: musicInfo.meta?.albumName || musicInfo.meta?.album?.name || musicInfo.album,
      interval: musicInfo.interval || musicInfo.duration,
    });
    if (res.ok && res.url) {
      return { url: res.url };
    }
    return null;
  },
  invokeMenu: async () => {},
  matchLyric: async () => null,
  matchCover: async () => null,
  market: async () => [],
  onStatus: () => () => {},
};
