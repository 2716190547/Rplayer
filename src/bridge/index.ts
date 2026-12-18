/**
 * SPlayer-Tauri 统一 API 桥接层
 * 统一聚合各领域子模块并挂载至 window.api，保证已有业务代码完全免修改
 */

import { engine } from "./audio/engine";
import { syncTrayState } from "./audio/traySync";
import { configBridge } from "./config";
import { windowBridge } from "./ipc/window";
import { libraryBridge } from "./ipc/library";
import { hotkeyBridge } from "./ipc/hotkey";
import { systemBridge } from "./system";
import { pluginsBridge } from "./plugins";
import { lyricsBridge } from "./lyrics";
import { streamingBridge } from "./streaming";
import {
  callNeteaseApi,
  clearStoredCookie,
  saveStoredCookie,
} from "./neteaseApi";
import * as statsEngine from "./stats";
import * as webAudioCache from "@/services/webAudioCache";
import { safeGetTrackTitle, safeGetArtistString } from "@/utils/trackCompat";

// 监听 Tauri Rust 后端系统托盘广播的控制指令 (player:event)
if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
  import("@tauri-apps/api/event")
    .then(({ listen }) => {
      listen<any>("player:event", (event) => {
        const payload = event.payload;
        if (!payload) return;
        if (payload.type === "togglePlay") {
          if (engine.getStatus().playing) {
            engine.emitEvent({ type: "pause" });
          } else {
            engine.emitEvent({ type: "play" });
          }
        } else {
          engine.emitEvent(payload);
        }
      }).catch((err) => {
        console.warn("[Tray] listen player:event failed:", err);
      });
    })
    .catch((err) => {
      console.warn("[Tray] import @tauri-apps/api/event failed:", err);
    });
}

// 注册 Web MediaSession 播放控制事件（支持 iOS/Android 锁屏切歌与控制）
if (typeof navigator !== "undefined" && "mediaSession" in navigator) {
  try {
    navigator.mediaSession.setActionHandler("play", () => {
      void engine.play();
    });
    navigator.mediaSession.setActionHandler("pause", () => {
      engine.pause();
    });
    navigator.mediaSession.setActionHandler("previoustrack", () => {
      engine.startSilentKeepAlive();
      engine.emitEvent({ type: "prev" });
    });
    navigator.mediaSession.setActionHandler("nexttrack", () => {
      engine.startSilentKeepAlive();
      engine.emitEvent({ type: "next" });
    });
    navigator.mediaSession.setActionHandler("seekto", (details) => {
      if (details.seekTime != null) {
        void engine.seek(details.seekTime * 1000);
      }
    });
  } catch (err) {
    console.warn("[MediaSession] register action handler failed:", err);
  }
}

// 统一的 window.api
export const api = {
  config: configBridge,
  player: {
    load: async (source: string, options?: any) => {
      const ok = await engine.load(source, options);
      const meta = options?.meta;
      const dur =
        meta?.duration ||
        ((engine as any).audio?.duration ? (engine as any).audio.duration * 1000 : 0);
      if (ok && meta) {
        const songName = safeGetTrackTitle(meta);
        const artistStr = safeGetArtistString(meta, "/");
        const title = artistStr && artistStr !== "未知歌手" ? `${songName} - ${artistStr}` : songName;
        void syncTrayState(title, options?.autoPlay ?? true, undefined, meta);
      }
      return {
        success: ok,
        error: ok ? undefined : (engine.getLastError() || "LOAD_FAILED"),
        data: ok
          ? {
              mediaInfo: {
                duration: dur,
                title: meta ? safeGetTrackTitle(meta) : "",
                artist: meta ? safeGetArtistString(meta, "/") : "",
                album: meta?.album?.name || meta?.album || "",
              },
              detail: {},
            }
          : undefined,
      };
    },
    play: async () => {
      const res = await engine.play();
      if (res.success) void syncTrayState(undefined, true);
      return res;
    },
    pause: async () => {
      const res = engine.pause();
      void syncTrayState(undefined, false);
      return res;
    },
    stop: async () => {
      const res = engine.stop();
      void syncTrayState(undefined, false);
      return res;
    },
    seek: async (position: number) => engine.seek(position),
    setVolume: async (volume: number) => engine.setVolume(volume),
    getVolume: async () => engine.getVolume(),
    setFadeDuration: async () => {},
    getFadeDuration: async () => 0,
    getStatus: async () => engine.getStatus(),
    getFftData: async () => engine.getFftData(),
    setFftEnabled: async (enabled: boolean) => engine.setFftEnabled(enabled),
    setNormalizationEnabled: async () => {},
    setEqualizerEnabled: async () => {},
    setEqualizerBands: async () => {},
    setPreampGain: async () => {},
    setSpeed: async () => {},
    setPitch: async () => {},
    setPitchSync: async () => {},
    reinit: async () => {},
    getOutputDevices: async () => [],
    getDefaultDeviceName: async () => "Default",
    setOutputDevice: async () => {},
    getSelectedDeviceName: async () => "Default",
    getCoverRaw: async () => null,
    readLyricFile: async () => null,
    syncPlayMode: () => {},
    syncLikeState: (liked: boolean) => {
      void syncTrayState(undefined, undefined, liked);
    },
    dispatch: (type: string) => {
      if (type === "togglePlay") {
        if (engine.getStatus().playing) {
          engine.emitEvent({ type: "pause" });
        } else {
          engine.emitEvent({ type: "play" });
        }
      } else {
        engine.emitEvent({ type });
      }
    },
    onEvent: (callback: (event: unknown) => void) => engine.onEvent(callback),
  },
  system: systemBridge,
  library: libraryBridge,
  playlist: {
    list: async () => [],
    get: async () => null,
    create: async (input: any) => ({ id: "1", ...input }),
    update: async () => {},
    remove: async () => {},
    addTracks: async () => {},
    removeTracks: async () => {},
    importLegacy: async () => {},
    clear: async () => {},
  },
  window: windowBridge,
  desktopLyric: {
    onConfigChange: () => () => {},
    setHeight: async () => {},
    setMouseIgnore: () => {},
    move: () => {},
    saveState: () => {},
    onCursorInside: () => () => {},
  },
  dynamicIsland: {
    onConfigChange: () => () => {},
    move: () => {},
    saveState: () => {},
    resize: () => {},
    setShape: () => {},
    setHeight: () => {},
    getMode: async () => "floating" as const,
    onModeChange: () => () => {},
    onCursorInside: () => () => {},
  },
  taskbarLyric: {
    setContentWidth: () => {},
    onLayout: () => () => {},
    onConfigChange: () => () => {},
  },
  plugins: pluginsBridge,
  apis: {
    call: async (platform: string, name: string, params: any) => {
      if (platform === "netease") {
        try {
          const body = await callNeteaseApi(name, params || {});
          return { ok: true, status: 200, body };
        } catch (err: any) {
          return {
            ok: false,
            error: err?.message || "Netease API Call Failed",
            status: 500,
          };
        }
      }
      return {
        ok: false,
        error: `Platform [${platform}] not implemented`,
        status: 404,
      };
    },
    clearSession: async (platform: string) => {
      if (platform === "netease") {
        clearStoredCookie();
      }
    },
    openLoginWeb: async (_platform: string) => {
      return { ok: false, error: "Web login dialog not supported in browser preview" };
    },
    setCookie: async (platform: string, cookie: string) => {
      if (platform === "netease") {
        saveStoredCookie(cookie);
        return { ok: true };
      }
      return { ok: false, error: "Unsupported platform" };
    },
  },
  cloud: {
    pickSongs: async () => [],
    uploadSong: async () => {},
    onUploadProgress: () => () => {},
  },
  lyrics: lyricsBridge,
  comments: {
    sources: async () => [{ id: "netease", name: "网易云音乐" }],
    get: async (args: any) => {
      try {
        const track = args.track;
        const songId = track?.source === "netease" ? track.id : (track?.matchedSongId || track?.id);
        if (!songId) {
          return { ok: true, data: { list: [], total: 0, page: args.page || 1, limit: args.limit || 20 } };
        }
        const limit = args.limit || 20;
        const page = args.page || 1;
        const offset = (page - 1) * limit;
        const url = `https://music.163.com/api/v1/resource/comments/R_SO_4_${songId}?limit=${limit}&offset=${offset}`;

        let json: any = null;
        try {
          const { invoke } = await import("@tauri-apps/api/core");
          const resp: any = await invoke("fetch_netease_api", {
            url,
            bodyParams: {},
            headers: {
              "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
              "Referer": "https://music.163.com",
            },
          });
          json = typeof resp.body === "string" ? JSON.parse(resp.body) : resp.body;
        } catch {
          const fetchUrl = url.replace("https://music.163.com", "/netease-web");
          const res = await fetch(fetchUrl, {
            headers: {
              "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
              "Referer": "https://music.163.com",
            },
          });
          json = await res.json();
        }

        if (!json || json.code !== 200) {
          return { ok: false, error: json?.message || "获取评论失败" };
        }

        const rawList = args.type === "hot" ? (json.hotComments || []) : (json.comments || []);
        const total = args.type === "hot" ? (json.hotComments?.length || 0) : (json.total || 0);

        const list = rawList.map((item: any) => ({
          id: String(item.commentId),
          userName: item.user?.nickname || "匿名用户",
          avatar: item.user?.avatarUrl,
          time: item.time,
          location: item.ipLocation?.location || item.user?.location || undefined,
          likedCount: item.likedCount,
          text: item.content,
          reply: item.beReplied?.map((r: any) => ({
            id: String(r.beRepliedCommentId),
            userName: r.user?.nickname || "",
            text: r.content,
          })),
        }));

        return {
          ok: true,
          data: {
            list,
            total,
            page,
            limit,
          },
        };
      } catch (e: any) {
        return { ok: false, error: e?.message || "网络请求异常" };
      }
    },
  },
  download: {
    start: async () => {},
    cancel: async () => {},
    retry: async () => {},
    remove: async () => {},
    clearFinished: async () => {},
    list: async () => [],
    pickDir: async () => null,
    getDir: async () => "",
    resetDir: async () => {},
    onProgress: () => () => {},
    onState: () => () => {},
  },
  nowPlaying: {
    update: () => {},
    requestSnapshot: async () => ({ lyricOffsetMs: 0, track: null, state: "stopped" }),
    setLyricOffset: () => {},
    onTrackChange: () => () => {},
    onLyricChange: () => () => {},
    onPositionSync: () => () => {},
    onLyricOffsetChange: () => () => {},
  },
  theme: {
    pickBackgroundImage: async () => null,
    clearBackgroundImages: async () => {},
  },
  cache: {
    getStats: async () => {
      const stats = await webAudioCache.getStats();
      return [
        { id: "songs", kind: "file" as const, path: "IndexedDB: audio-cache", size: stats.totalSize },
      ];
    },
    clear: async (id?: string) => {
      if (!id || id === "songs") {
        await webAudioCache.clear();
      }
    },
    clearAllByKind: async (kind?: string) => {
      if (!kind || kind === "file") {
        await webAudioCache.clear();
      }
    },
    getDir: async () => "浏览器本地存储 (IndexedDB)",
    pickDir: async () => null,
    resetDir: async () => "",
    song: {
      lookup: async (cacheKey: string) => webAudioCache.lookup(cacheKey),
      fetch: async (cacheKey: string, source: string, url: string) => {
        await webAudioCache.fetchAndSave(cacheKey, source, url);
        return null;
      },
      cancel: async () => {},
    },
  },
  streaming: streamingBridge,
  lastfm: {
    connect: async () => {},
    cancelConnect: async () => {},
    disconnect: async () => {},
    getStatus: async () => ({ connected: false }),
    love: async () => {},
  },
  externalApi: {
    restart: async () => {},
    getStatus: async () => ({ running: false, port: 0 }),
    onStatus: () => () => {},
  },
  mcp: {
    restart: async () => {},
    getStatus: async () => ({ running: false }),
    getClientConfigParams: async () => ({}),
    detectAgents: async () => [],
    injectAgentConfig: async () => {},
    onStatus: () => () => {},
  },
  aiModel: {
    list: async () => [],
    save: async () => {},
    remove: async () => {},
    setActive: async () => {},
  },
  update: {
    check: async () => null,
    download: async () => {},
    install: async () => {},
    openDownloadPage: async () => {},
    onEvent: () => () => {},
  },
  stats: {
    recordPlay: (event: any) => statsEngine.recordPlay(event),
    recordFavorite: (event: any) => statsEngine.recordFavorite(event),
    getStatsSummary: () => statsEngine.getStatsSummary(),
    getTopTracks: (limit?: number) => statsEngine.getTopTracks(limit),
    getLibraryStats: () => statsEngine.getLibraryStats(),
    getPlayHistoryDaily: (days?: number) => statsEngine.getPlayHistoryDaily(days),
    getPlayHistoryHourly: () => statsEngine.getPlayHistoryHourly(),
    getTopAlbums: (limit?: number) => statsEngine.getTopAlbums(limit),
    getTopArtists: (limit?: number) => statsEngine.getTopArtists(limit),
  },
  hotkey: hotkeyBridge,
};

// 挂载到全局 window
if (typeof window !== "undefined") {
  (window as any).api = api;
}

export { syncTrayState };
