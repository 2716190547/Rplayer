/**
 * 播放统计与历史分析引擎 (SPlayer-Tauri 本地持久化实现)
 */

import type { Track, Artist } from "@shared/types/player";
import type {
  PlayEventInput,
  FavoriteEventInput,
  PlayStatsSummary,
  TopTrack,
  DailyPlayStats,
  HourlyPlayStats,
  TopAlbum,
  TopArtist,
  LibraryStats,
} from "@shared/types/stats";

const STORAGE_KEY_PLAY = "splayer_play_history_records";
const STORAGE_KEY_FAV = "splayer_favorite_history_records";
const MAX_RECORDS = 5000;

interface StoredPlayRecord {
  track: Track;
  startedAt: number;
  listenedMs: number;
}

interface StoredFavRecord {
  track: Track;
  action: "add" | "remove";
  at: number;
}

const sanitizeTrack = (t: Track): Track => {
  if (!t) return t;
  const upgrade = (url?: string) => {
    if (!url || typeof url !== "string") return url;
    return url.startsWith("http://") ? "https://" + url.slice(7) : url;
  };
  return {
    ...t,
    cover: upgrade(t.cover),
    coverOriginal: upgrade(t.coverOriginal),
    album: t.album ? { ...t.album, cover: upgrade(t.album.cover) } : t.album,
  };
};

const getStoredPlays = (): StoredPlayRecord[] => {
  try {
    const raw = localStorage.getItem(STORAGE_KEY_PLAY);
    if (!raw) return [];
    const list: StoredPlayRecord[] = JSON.parse(raw);
    return list.map((r) => ({ ...r, track: sanitizeTrack(r.track) }));
  } catch {
    return [];
  }
};

const saveStoredPlays = (records: StoredPlayRecord[]): void => {
  try {
    const trimmed = records.slice(-MAX_RECORDS);
    localStorage.setItem(STORAGE_KEY_PLAY, JSON.stringify(trimmed));
  } catch (e) {
    console.warn("[stats] failed to save play history:", e);
  }
};

const getStoredFavs = (): StoredFavRecord[] => {
  try {
    const raw = localStorage.getItem(STORAGE_KEY_FAV);
    if (!raw) return [];
    const list: StoredFavRecord[] = JSON.parse(raw);
    return list.map((r) => ({ ...r, track: sanitizeTrack(r.track) }));
  } catch {
    return [];
  }
};

const saveStoredFavs = (records: StoredFavRecord[]): void => {
  try {
    const trimmed = records.slice(-MAX_RECORDS);
    localStorage.setItem(STORAGE_KEY_FAV, JSON.stringify(trimmed));
  } catch (e) {
    console.warn("[stats] failed to save fav history:", e);
  }
};

/** 本地日期 key：YYYY-MM-DD */
const dayKey = (date: Date): string => {
  const pad = (v: number): string => String(v).padStart(2, "0");
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
};

/** 今日 00:00 的 unix ms（本地时区） */
const dayStartMs = (now: number): number => {
  const d = new Date(now);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
};

/** 本周一 00:00 的 unix ms（本地时区） */
const weekStartMs = (now: number): number => {
  const d = new Date(now);
  const daysFromMonday = (d.getDay() + 6) % 7;
  const monday = new Date(d.getFullYear(), d.getMonth(), d.getDate() - daysFromMonday);
  return monday.getTime();
};

/** 计算连续收听天数 */
const computeStreak = (descDays: string[]): number => {
  if (descDays.length === 0) return 0;
  const today = new Date();
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);

  const todayStr = dayKey(today);
  const yesterdayStr = dayKey(yesterday);
  if (descDays[0] !== todayStr && descDays[0] !== yesterdayStr) return 0;

  const present = new Set(descDays);
  const cursor = new Date(today);
  if (descDays[0] !== todayStr) cursor.setDate(cursor.getDate() - 1);

  let streak = 0;
  while (present.has(dayKey(cursor))) {
    streak += 1;
    cursor.setDate(cursor.getDate() - 1);
  }
  return streak;
};

/** 写入一条播放记录 */
export const recordPlay = (event: PlayEventInput): void => {
  if (!event?.track || !event.listenedMs) return;
  const list = getStoredPlays();
  list.push({
    track: event.track,
    startedAt: event.startedAt || Date.now(),
    listenedMs: event.listenedMs,
  });
  saveStoredPlays(list);
};

/** 写入一条收藏记录 */
export const recordFavorite = (event: FavoriteEventInput): void => {
  if (!event?.track) return;
  const list = getStoredFavs();
  list.push({
    track: event.track,
    action: event.action,
    at: Date.now(),
  });
  saveStoredFavs(list);
};

/** 获取播放统计汇总 */
export const getStatsSummary = async (): Promise<PlayStatsSummary> => {
  const plays = getStoredPlays();
  const favs = getStoredFavs();
  const now = Date.now();
  const todayStart = dayStartMs(now);
  const weekStart = weekStartMs(now);
  const lastWeekStart = weekStart - 7 * 24 * 60 * 60 * 1000;

  let todayListenedMs = 0;
  let weekListenedMs = 0;
  let lastWeekListenedMs = 0;
  let totalListenedMs = 0;
  let weekPlayCount = 0;

  const daySet = new Set<string>();

  for (const item of plays) {
    totalListenedMs += item.listenedMs;
    const itemDay = dayKey(new Date(item.startedAt));
    daySet.add(itemDay);

    if (item.startedAt >= todayStart) {
      todayListenedMs += item.listenedMs;
    }
    if (item.startedAt >= weekStart) {
      weekListenedMs += item.listenedMs;
      weekPlayCount += 1;
    } else if (item.startedAt >= lastWeekStart && item.startedAt < weekStart) {
      lastWeekListenedMs += item.listenedMs;
    }
  }

  let weekFavoriteAdds = 0;
  for (const item of favs) {
    if (item.action === "add" && item.at >= weekStart) {
      weekFavoriteAdds += 1;
    }
  }

  const sortedDays = Array.from(daySet).sort().reverse();

  return {
    todayListenedMs,
    weekListenedMs,
    lastWeekListenedMs,
    totalListenedMs,
    weekPlayCount,
    totalPlayCount: plays.length,
    weekFavoriteAdds,
    streakDays: computeStreak(sortedDays),
  };
};

/** 最常播放单曲 TopN */
export const getTopTracks = async (limit = 10): Promise<TopTrack[]> => {
  const plays = getStoredPlays();
  const map = new Map<string, { track: Track; count: number; lastStartedAt: number }>();

  for (const item of plays) {
    if (!item.track) continue;
    const key = `${item.track.source}:${item.track.id}`;
    const existing = map.get(key);
    if (existing) {
      existing.count += 1;
      if (item.startedAt > existing.lastStartedAt) existing.lastStartedAt = item.startedAt;
    } else {
      map.set(key, { track: item.track, count: 1, lastStartedAt: item.startedAt });
    }
  }

  return Array.from(map.values())
    .sort((a, b) => (b.count !== a.count ? b.count - a.count : b.lastStartedAt - a.lastStartedAt))
    .slice(0, limit)
    .map((item) => ({
      track: item.track,
      playCount: item.count,
    }));
};

/** 最常播放专辑 TopN */
export const getTopAlbums = async (limit = 10): Promise<TopAlbum[]> => {
  const plays = getStoredPlays();
  const map = new Map<string, { track: Track; count: number; lastStartedAt: number }>();

  for (const item of plays) {
    const albumName = item.track?.album?.name?.trim();
    if (!albumName) continue;
    const key = `${item.track.source}:${item.track.album?.id || albumName}`;
    const existing = map.get(key);
    if (existing) {
      existing.count += 1;
      if (item.startedAt > existing.lastStartedAt) existing.lastStartedAt = item.startedAt;
    } else {
      map.set(key, { track: item.track, count: 1, lastStartedAt: item.startedAt });
    }
  }

  return Array.from(map.values())
    .sort((a, b) => (b.count !== a.count ? b.count - a.count : b.lastStartedAt - a.lastStartedAt))
    .slice(0, limit)
    .map((item) => ({
      track: item.track,
      playCount: item.count,
    }));
};

/** 最常播放歌手 TopN */
export const getTopArtists = async (limit = 10): Promise<TopArtist[]> => {
  const plays = getStoredPlays();
  const map = new Map<string, { artist: Artist; track: Track; count: number; lastStartedAt: number }>();

  for (const item of plays) {
    const artists = item.track?.artists || [];
    for (const art of artists) {
      const artName = art.name?.trim();
      if (!artName) continue;
      const key = `${item.track.source}:${art.id || artName}`;
      const existing = map.get(key);
      if (existing) {
        existing.count += 1;
        if (item.startedAt > existing.lastStartedAt) existing.lastStartedAt = item.startedAt;
      } else {
        map.set(key, { artist: art, track: item.track, count: 1, lastStartedAt: item.startedAt });
      }
    }
  }

  return Array.from(map.values())
    .sort((a, b) => (b.count !== a.count ? b.count - a.count : b.lastStartedAt - a.lastStartedAt))
    .slice(0, limit)
    .map((item) => ({
      artist: item.artist,
      track: item.track,
      playCount: item.count,
    }));
};

/** 最近 N 天每日播放统计 (热力图) */
export const getPlayHistoryDaily = async (days = 90): Promise<DailyPlayStats[]> => {
  const plays = getStoredPlays();
  const now = Date.now();
  const startMs = dayStartMs(now) - (days - 1) * 24 * 60 * 60 * 1000;

  const dayMap = new Map<string, number>();

  // 预填充完整连续日期
  for (let i = 0; i < days; i++) {
    const d = new Date(startMs + i * 24 * 60 * 60 * 1000);
    dayMap.set(dayKey(d), 0);
  }

  for (const item of plays) {
    if (item.startedAt >= startMs) {
      const k = dayKey(new Date(item.startedAt));
      dayMap.set(k, (dayMap.get(k) || 0) + 1);
    }
  }

  return Array.from(dayMap.entries()).map(([day, playCount]) => ({
    day,
    playCount,
  }));
};

/** 24 小时分时段播放统计 */
export const getPlayHistoryHourly = async (): Promise<HourlyPlayStats[]> => {
  const plays = getStoredPlays();
  const hourCounts = new Array(24).fill(0);

  for (const item of plays) {
    const hour = new Date(item.startedAt).getHours();
    hourCounts[hour] += 1;
  }

  return hourCounts.map((playCount, hour) => ({
    hour,
    playCount,
  }));
};

/** 曲库整体概览 */
export const getLibraryStats = async (): Promise<LibraryStats> => {
  const plays = getStoredPlays();
  const trackMap = new Map<string, Track>();
  const albumSet = new Set<string>();
  const artistSet = new Set<string>();
  let totalDurationMs = 0;
  const codecMap = new Map<string, number>();

  for (const item of plays) {
    if (!item.track) continue;
    const key = `${item.track.source}:${item.track.id}`;
    if (!trackMap.has(key)) {
      trackMap.set(key, item.track);
      totalDurationMs += (item.track.duration || 0) * 1000;

      if (item.track.album?.name) albumSet.add(item.track.album.name.trim());
      for (const a of item.track.artists || []) {
        if (a.name) artistSet.add(a.name.trim());
      }

      const codec = (item.track as any).codec || "MP3";
      codecMap.set(codec, (codecMap.get(codec) || 0) + 1);
    }
  }

  const codecs = Array.from(codecMap.entries())
    .map(([codec, count]) => ({ codec, count }))
    .sort((a, b) => b.count - a.count);

  if (codecs.length === 0) {
    codecs.push({ codec: "MP3 (320k)", count: trackMap.size || 1 });
  }

  return {
    trackCount: trackMap.size,
    albumCount: albumSet.size,
    artistCount: artistSet.size,
    totalDurationMs,
    totalFileSize: trackMap.size * 9 * 1024 * 1024,
    codecs,
  };
};
