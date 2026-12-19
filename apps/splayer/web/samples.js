// P0 合成样本使用独立数据库。整个预览只保存一个有版本号的离线包，避免覆盖旧客户端数据。
async function offlinePackage(mode, value) {
  const db = await new Promise((resolve, reject) => {
    const request = indexedDB.open("rplayer-preview", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("samples");
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction("samples", mode);
      const store = tx.objectStore("samples");
      const request = mode === "readonly" ? store.get("p0-v1") : store.put(value, "p0-v1");
      tx.oncomplete = () => resolve(request.result);
      tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

async function read(name) {
  const response = await fetch(new URL(name, document.baseURI));
  if (!response.ok) throw new Error(`无法加载 ${name} (${response.status})`);
  return response.blob();
}

async function load(name) {
  const [audio, cover, lyrics] = await Promise.all(
    ["wav", "png", "json"].map((ext) => read(`${name}.${ext}`)),
  );
  return {
    name: name + ".wav",
    audio,
    cover: new Uint8Array(await cover.arrayBuffer()),
    lyrics: await lyrics.text(),
  };
}

const names = ["low", "high"];
const stored = await offlinePackage("readonly").catch(() => undefined);
const valid =
  Array.isArray(stored) &&
  stored.length === names.length &&
  names.every((name, index) => {
    const file = stored[index];
    return (
      file?.name === name + ".wav" &&
      file.audio instanceof Blob &&
      file.audio.size > 0 &&
      file.cover instanceof Uint8Array &&
      file.cover.length > 0 &&
      typeof file.lyrics === "string"
    );
  });
const files = valid ? stored : await Promise.all(names.map(load));
const samples = new Map(
  files.map((file) => [file.name, { ...file, audio: URL.createObjectURL(file.audio) }]),
);

let saved = valid;
export function saveSamples() {
  if (saved) return;
  saved = true;
  offlinePackage("readwrite", files).catch((error) => {
    saved = false;
    console.warn("测试样本未能离线保存", error);
  });
}

export function audioUrl(name) {
  return samples.get(name).audio;
}

export function coverBytes(name) {
  return samples.get(name).cover;
}

export function lyricsJson(name) {
  return samples.get(name).lyrics;
}

let lastSessionKey = "";
/** 同步浏览器 MediaSession 元数据与播放状态；不支持的浏览器静默跳过。 */
export function syncMediaSession(title, playing, positionSec, durationSec) {
  if (!("mediaSession" in navigator)) return;
  const key = `${title}:${playing}`;
  if (key !== lastSessionKey) {
    lastSessionKey = key;
    try {
      if (typeof MediaMetadata !== "undefined") {
        navigator.mediaSession.metadata = new MediaMetadata({
          title: String(title || "Rplayer"),
          artist: "Rplayer Web Preview",
        });
      }
      navigator.mediaSession.playbackState = playing ? "playing" : "paused";
    } catch {
      // 无头或受限浏览器可能拒绝更新 MediaSession
    }
  }
  if (
    playing &&
    Number.isFinite(durationSec) &&
    durationSec > 0 &&
    Number.isFinite(positionSec) &&
    typeof navigator.mediaSession.setPositionState === "function"
  ) {
    try {
      navigator.mediaSession.setPositionState({
        duration: durationSec,
        playbackRate: 1,
        position: Math.max(0, Math.min(durationSec, positionSec)),
      });
    } catch {
      // 忽略位置越界等短暂状态错误
    }
  }
}

/** 查询当前浏览器来源的缓存配额，供 P4-06 配额验证使用。 */
export async function storageEstimate() {
  if (!navigator.storage || typeof navigator.storage.estimate !== "function") {
    return { supported: false, usage: 0, quota: 0 };
  }
  const { usage = 0, quota = 0 } = await navigator.storage.estimate();
  return { supported: true, usage, quota };
}

if (typeof window !== "undefined") {
  window.__rplayerStorageEstimate = storageEstimate;
}

export function returnToVue() {
  location.assign(new URL("../", document.baseURI));
}
