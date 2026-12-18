/**
 * Web 端音频离线持久化缓存与预加载服务 (IndexedDB)
 * 采用 Blob 存储 + Object URL 原生回放，彻底避开 iOS WebKit Range 请求与 Service Worker 缺陷
 */

import localforage from "localforage";
import type { Track } from "@shared/types/player";
import { useSettingsStore } from "@/stores/settings";
import { useMediaStore } from "@/stores/media";
import { normalizeWebAudioUrl } from "@/bridge/audio/engine";
import { cacheKeyForTrack } from "@/services/audioSource";

/** 默认缓存配额：1.5 GB */
const DEFAULT_MAX_BYTES = 1.5 * 1024 * 1024 * 1024;

export interface AudioCacheRecord {
  key: string;
  trackId: string;
  title?: string;
  artist?: string;
  source: string;
  audioBlob: Blob;
  lyric?: { source: any; input: any } | null;
  coverDataUrl?: string;
  size: number;
  cachedAt: number;
  lastAccessedAt: number;
}

const audioDb = localforage.createInstance({
  name: "splayer",
  storeName: "audio-cache",
});

/** 当前正在使用的活跃 Blob URL，切歌时安全注销以释放 WebKit 内存 */
let activeBlobUrl: string | null = null;

/** 正在进行的网络下载任务映射，防止同一曲目并发重复下载 */
const inFlightFetches = new Map<string, Promise<boolean>>();

/**
 * 注销当前活跃的 Blob URL
 */
export const revokeActiveBlobUrl = (): void => {
  if (activeBlobUrl) {
    try {
      URL.revokeObjectURL(activeBlobUrl);
    } catch {}
    activeBlobUrl = null;
  }
};

/**
 * 获取指定曲目的离线协同元数据（歌词与封面），具备多档位回退查找
 */
export const getCachedRecord = async (cacheKey: string): Promise<AudioCacheRecord | null> => {
  if (!cacheKey) return null;
  try {
    let record = await audioDb.getItem<AudioCacheRecord>(cacheKey);
    if (!record) {
      const parts = cacheKey.split(":");
      if (parts.length === 3) {
        const [source, id] = parts;
        const levels = ["standard", "exhigh", "lossless", "hires"];
        for (const lvl of levels) {
          const altKey = `${source}:${id}:${lvl}`;
          if (altKey === cacheKey) continue;
          const alt = await audioDb.getItem<AudioCacheRecord>(altKey);
          if (alt) {
            record = alt;
            break;
          }
        }
      }
    }
    return record;
  } catch {
    return null;
  }
};

/**
 * 查验缓存中是否存在指定音频
 * @param cacheKey - 派生缓存键
 * @returns 命中时返回可供 <audio> 播放的 Blob URL，未命中返回 null
 */
export const lookup = async (cacheKey: string): Promise<string | null> => {
  if (!cacheKey) return null;
  try {
    const record = await getCachedRecord(cacheKey);
    if (record && record.audioBlob && record.audioBlob.size > 1024) {
      // 异步刷新最后访问时间，供 LRU 淘汰使用
      record.lastAccessedAt = Date.now();
      void audioDb.setItem(record.key, record);

      revokeActiveBlobUrl();
      activeBlobUrl = URL.createObjectURL(record.audioBlob);
      return activeBlobUrl;
    }
  } catch (err) {
    console.warn("[webAudioCache] lookup failed:", err);
  }
  return null;
};

/**
 * 快速检查指定 key 是否已在缓存中
 */
export const isCached = async (cacheKey: string): Promise<boolean> => {
  if (!cacheKey) return false;
  try {
    const record = await getCachedRecord(cacheKey);
    return Boolean(record && record.audioBlob && record.audioBlob.size > 1024);
  } catch {
    return false;
  }
};

/**
 * 下载并写入离线音频与元数据
 * @param cacheKey - 派生缓存键
 * @param source - 音源平台类型
 * @param rawUrl - 音频下载地址
 * @param metadata - 可选的歌曲、歌词、封面元数据
 */
export const fetchAndSave = async (
  cacheKey: string,
  source: string,
  rawUrl: string,
  metadata?: { track?: Track; lyric?: any; cover?: string },
): Promise<boolean> => {
  if (!cacheKey || !rawUrl) return false;

  // 若已有相同下载正在进行，直接复用 Promise
  const existing = inFlightFetches.get(cacheKey);
  if (existing) return existing;

  const task = (async (): Promise<boolean> => {
    try {
      // 若已缓存，直接返回成功并刷新访问时间
      const existed = await audioDb.getItem<AudioCacheRecord>(cacheKey);
      if (existed && existed.audioBlob && existed.audioBlob.size > 1024) {
        existed.lastAccessedAt = Date.now();
        await audioDb.setItem(cacheKey, existed);
        return true;
      }

      const fetchUrl = normalizeWebAudioUrl(rawUrl);
      const res = await fetch(fetchUrl, { mode: "cors" });
      if (!res.ok) {
        console.warn(`[webAudioCache] fetch failed: status ${res.status}`);
        return false;
      }

      const blob = await res.blob();
      // 忽略小于 1KB 的错误响应体
      if (!blob || blob.size <= 1024) {
        return false;
      }

      const media = useMediaStore();
      const currentTrack = metadata?.track ?? (media.track?.id ? media.track : undefined);

      // 协同抓取封面位图为 Data URL，确保离线有图
      let coverDataUrl: string | undefined = undefined;
      const coverUrl = metadata?.cover ?? currentTrack?.cover;
      if (coverUrl && coverUrl.startsWith("http")) {
        try {
          const coverRes = await fetch(coverUrl, { mode: "cors" });
          if (coverRes.ok) {
            const coverBlob = await coverRes.blob();
            coverDataUrl = await new Promise<string>((resolve) => {
              const reader = new FileReader();
              reader.onloadend = () => resolve(reader.result as string);
              reader.readAsDataURL(coverBlob);
            });
          }
        } catch {
          // 封面下载失败不阻塞音频主缓存
        }
      }

      // 协同保存歌词
      let lyricData = metadata?.lyric;
      if (!lyricData && media.activeLyric && media.lyricContent) {
        lyricData = {
          source: toRaw(media.activeLyric),
          input: toRaw(media.lyricContent),
        };
      }

      const record: AudioCacheRecord = {
        key: cacheKey,
        trackId: currentTrack?.id ?? cacheKey,
        title: currentTrack?.title,
        artist: currentTrack?.artist,
        source,
        audioBlob: blob,
        lyric: lyricData,
        coverDataUrl,
        size: blob.size,
        cachedAt: Date.now(),
        lastAccessedAt: Date.now(),
      };

      await audioDb.setItem(cacheKey, record);

      // 触发 LRU 空间容量检查与修剪
      void pruneLru();
      return true;
    } catch (err) {
      console.warn("[webAudioCache] save error:", err);
      return false;
    } finally {
      inFlightFetches.delete(cacheKey);
    }
  })();

  inFlightFetches.set(cacheKey, task);
  return task;
};

/**
 * 依据 LRU 策略检查并裁剪超额缓存
 */
export const pruneLru = async (): Promise<void> => {
  try {
    const settings = useSettingsStore();
    const limitGb = settings.system.cache?.songCache?.sizeLimitGb ?? 1.5;
    const maxBytes = limitGb > 0 ? limitGb * 1024 * 1024 * 1024 : DEFAULT_MAX_BYTES;

    let totalSize = 0;
    const entries: Array<{ key: string; size: number; lastAccessedAt: number }> = [];

    await audioDb.iterate<AudioCacheRecord, void>((val, key) => {
      if (val && val.size) {
        totalSize += val.size;
        entries.push({
          key,
          size: val.size,
          lastAccessedAt: val.lastAccessedAt || val.cachedAt || 0,
        });
      }
    });

    if (totalSize > maxBytes) {
      // 按最后访问时间升序排（最久没听的排在最前面淘汰）
      entries.sort((a, b) => a.lastAccessedAt - b.lastAccessedAt);
      const targetSize = maxBytes * 0.85;

      for (const entry of entries) {
        await audioDb.removeItem(entry.key);
        totalSize -= entry.size;
        if (totalSize <= targetSize) break;
      }
    }
  } catch (err) {
    console.warn("[webAudioCache] pruneLru failed:", err);
  }
};

/**
 * 统计当前 Web 端音频缓存占用体积
 */
export const getStats = async (): Promise<{ totalSize: number; count: number }> => {
  let totalSize = 0;
  let count = 0;
  try {
    await audioDb.iterate<AudioCacheRecord, void>((val) => {
      if (val && val.size) {
        totalSize += val.size;
        count++;
      }
    });
  } catch {}
  return { totalSize, count };
};

/**
 * 清空所有离线歌曲缓存
 */
export const clear = async (): Promise<void> => {
  try {
    revokeActiveBlobUrl();
    await audioDb.clear();
  } catch (err) {
    console.warn("[webAudioCache] clear failed:", err);
  }
};

/**
 * 当离线播放命中缓存时，协同将离线歌词与离线封面注入 MediaStore
 */
export const applyCachedMetadata = async (track: Track, cacheKey: string): Promise<void> => {
  try {
    const record = await getCachedRecord(cacheKey);
    if (!record) return;
    const media = useMediaStore();
    if (record.coverDataUrl) {
      const isOffline = typeof navigator !== "undefined" && !navigator.onLine;
      const currentCover = media.track?.cover;
      if (isOffline || !currentCover || !currentCover.startsWith("data:")) {
        if (media.track) {
          media.track = {
            ...media.track,
            cover: record.coverDataUrl,
            coverOriginal: record.coverDataUrl,
          };
        }
      }
    }
  } catch {}
};

/**
 * 在无网络断线时，向后扫描播放队列，找到最近一首已缓存的曲目索引
 * @param currentIndex - 当前播放索引
 * @param tracks - 播放队列曲目列表
 * @returns 命中曲目索引，未找到返回 null
 */
export const findNearestCachedIndex = async (
  currentIndex: number,
  tracks: Track[],
): Promise<number | null> => {
  if (!tracks || tracks.length === 0) return null;
  const settings = useSettingsStore();
  const songLevel = settings.player.songLevel;

  // 先从当前曲目向后找
  for (let i = currentIndex + 1; i < tracks.length; i++) {
    const t = tracks[i];
    const key = cacheKeyForTrack(t, songLevel);
    if (key && (await isCached(key))) {
      return i;
    }
  }
  // 向后没找到则从头找到当前曲目
  for (let i = 0; i < currentIndex; i++) {
    const t = tracks[i];
    const key = cacheKeyForTrack(t, songLevel);
    if (key && (await isCached(key))) {
      return i;
    }
  }
  return null;
};
