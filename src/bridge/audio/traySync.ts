/**
 * 系统托盘与浏览器 MediaSession 状态同步管理器
 */

let currentTrayTitle = "SPlayer";
let currentTrayPlaying = false;
let currentTrayLiked = false;

export async function syncTrayState(title?: string, playing?: boolean, liked?: boolean, meta?: any) {
  if (title !== undefined) currentTrayTitle = title;
  if (playing !== undefined) currentTrayPlaying = playing;
  if (liked !== undefined) currentTrayLiked = liked;

  if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      await invoke("update_tray_state", {
        title: currentTrayTitle,
        playing: currentTrayPlaying,
        liked: currentTrayLiked,
      });
    } catch (e) {
      console.warn("[Tray] update_tray_state failed:", e);
    }
  }

  // 浏览器原生 MediaSession 支持（iOS 锁屏控制与后台播放）
  if (typeof navigator !== "undefined" && "mediaSession" in navigator) {
    try {
      if (title !== undefined) {
        const parts = title.split(" - ");
        const songName = parts[0] || "SPlayer";
        const artist = parts[1] || "";
        const artwork: MediaImage[] = [];
        const coverUrl = meta?.cover || meta?.picUrl || meta?.album?.picUrl;
        if (coverUrl && typeof coverUrl === "string") {
          artwork.push({ src: coverUrl, sizes: "512x512", type: "image/jpeg" });
        }
        navigator.mediaSession.metadata = new MediaMetadata({
          title: songName,
          artist,
          album: meta?.album?.name || meta?.album || "SPlayer",
          artwork,
        });
      }
      navigator.mediaSession.playbackState = currentTrayPlaying ? "playing" : "paused";
    } catch {}
  }
}
