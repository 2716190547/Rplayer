/**
 * 本地曲库 SQLite IPC 桥接 (适配 Tauri 2)
 */

const isTauri = typeof window !== "undefined" && Boolean((window as any).__TAURI_INTERNALS__);

export const libraryBridge = {
  scan: async (incremental?: boolean) => {
    if (!isTauri) return { success: true };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("library_scan", { incremental: incremental ?? true });
      return { success: true };
    } catch (err: any) {
      console.warn("[library] scan error:", err);
      return { success: false, error: String(err) };
    }
  },
  cancelScan: async () => {
    if (!isTauri) return { success: true };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("library_cancel_scan");
      return { success: true };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getTracks: async () => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_tracks");
      const formatted = list.map((t) => {
        if (t.cover && !t.cover.startsWith("http") && !t.cover.startsWith("data:")) {
          t.cover = convertFileSrc(t.cover);
        }
        return t;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      console.warn("[library] getTracks error:", err);
      return { success: false, error: String(err) };
    }
  },
  getAlbums: async () => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_albums");
      const formatted = list.map((a) => {
        if (a.cover && !a.cover.startsWith("http") && !a.cover.startsWith("data:")) {
          a.cover = convertFileSrc(a.cover);
        }
        return a;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getArtists: async () => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_artists");
      const formatted = list.map((a) => {
        if (a.cover && !a.cover.startsWith("http") && !a.cover.startsWith("data:")) {
          a.cover = convertFileSrc(a.cover);
        }
        return a;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getAlbumTracks: async (albumName: string) => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_album_tracks", { albumName });
      const formatted = list.map((t) => {
        if (t.cover && !t.cover.startsWith("http") && !t.cover.startsWith("data:")) {
          t.cover = convertFileSrc(t.cover);
        }
        return t;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getArtistTracks: async (artistName: string) => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_artist_tracks", { artistName });
      const formatted = list.map((t) => {
        if (t.cover && !t.cover.startsWith("http") && !t.cover.startsWith("data:")) {
          t.cover = convertFileSrc(t.cover);
        }
        return t;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getTracksByIds: async (ids: string[]) => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_tracks_by_ids", { ids });
      const formatted = list.map((t) => {
        if (t.cover && !t.cover.startsWith("http") && !t.cover.startsWith("data:")) {
          t.cover = convertFileSrc(t.cover);
        }
        return t;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  searchTracks: async (query: string) => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_search_tracks", { query });
      const formatted = list.map((t) => {
        if (t.cover && !t.cover.startsWith("http") && !t.cover.startsWith("data:")) {
          t.cover = convertFileSrc(t.cover);
        }
        return t;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getTrackCount: async () => {
    if (!isTauri) return { success: true, data: 0 };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const count = await invoke<number>("library_get_track_count");
      return { success: true, data: count };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getRandomTrack: async () => {
    if (!isTauri) return { success: true, data: null };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_random_tracks", { limit: 1 });
      if (list.length > 0) {
        const t = list[0];
        if (t.cover && !t.cover.startsWith("http") && !t.cover.startsWith("data:")) {
          t.cover = convertFileSrc(t.cover);
        }
        return { success: true, data: t };
      }
      return { success: true, data: null };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getRandomTracks: async (limit: number) => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_get_random_tracks", { limit });
      const formatted = list.map((t) => {
        if (t.cover && !t.cover.startsWith("http") && !t.cover.startsWith("data:")) {
          t.cover = convertFileSrc(t.cover);
        }
        return t;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  isScanning: async () => {
    if (!isTauri) return { success: true, data: false };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const res = await invoke<boolean>("library_is_scanning");
      return { success: true, data: res };
    } catch {
      return { success: true, data: false };
    }
  },
  addScanDir: async () => {
    if (!isTauri) return { success: false, error: "canceled" };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const dir = await invoke<string | null>("library_add_scan_dir");
      if (dir) {
        return { success: true, data: dir };
      }
      return { success: false, error: "canceled" };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  removeScanDir: async (dir: string) => {
    if (!isTauri) return { success: true };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("library_remove_scan_dir", { dir });
      return { success: true };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  getScanDirs: async () => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const list = await invoke<string[]>("library_get_scan_dirs");
      return { success: true, data: list };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  deleteTracks: async (paths: string[]) => {
    if (!isTauri) return { success: true, data: { deleted: 0, failed: 0 } };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const res = await invoke<{ deleted: number; failed: number }>("library_delete_tracks", { paths });
      return { success: true, data: res };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  readTags: async (path: string) => {
    if (!isTauri) return { success: false, error: "not supported" };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const res = await invoke<any>("library_read_tags", { path });
      return { success: true, data: res };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  writeTags: async (edits: any[]) => {
    if (!isTauri) return { success: true, data: [] };
    try {
      const { invoke, convertFileSrc } = await import("@tauri-apps/api/core");
      const list = await invoke<any[]>("library_write_tags", { edits });
      const formatted = list.map((out) => {
        if (out.track?.cover && !out.track.cover.startsWith("http") && !out.track.cover.startsWith("data:")) {
          out.track.cover = convertFileSrc(out.track.cover);
        }
        return out;
      });
      return { success: true, data: formatted };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  pickCoverImage: async () => {
    if (!isTauri) return { success: false, error: "canceled" };
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const res = await invoke<any>("library_pick_cover_image");
      if (res) return { success: true, data: res };
      return { success: false, error: "canceled" };
    } catch (err: any) {
      return { success: false, error: String(err) };
    }
  },
  fetchArtistAvatar: async () => ({ success: true, data: null }),
  prefetchArtistAvatars: async () => ({ success: true, data: {} }),
  onScanProgress: (callback: (progress: any) => void) => {
    let unlisten: (() => void) | null = null;
    if (isTauri) {
      import("@tauri-apps/api/event")
        .then(({ listen }) => {
          listen("library:scan-progress", (event) => {
            callback(event.payload);
          })
            .then((un) => {
              unlisten = un;
            })
            .catch((err) => {
              console.warn("[library] listen scan-progress failed:", err);
            });
        })
        .catch((err) => {
          console.warn("[library] import event failed:", err);
        });
    }
    return () => {
      if (unlisten) unlisten();
    };
  },
};
