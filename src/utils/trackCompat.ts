/**
 * 曲目字段安全兼容与回退工具
 * 对 track.title / track.name 以及 track.artists / track.ar 提供完整缺省安全回退，
 * 杜绝任何因为缺失字段或格式差异引发的 TypeError 异常。
 */

export interface SafeArtist {
  id?: string | number;
  name: string;
}

/**
 * 安全获取曲目标题（兼容 track.title 与 track.name）
 */
export function safeGetTrackTitle(track: any): string {
  if (!track) return "未知歌曲";
  const title = track.title ?? track.name ?? "";
  const trimmed = String(title).trim();
  return trimmed.length > 0 ? trimmed : "未知歌曲";
}

/**
 * 安全获取曲目歌手列表（兼容 track.artists、track.ar、track.artist、track.singer）
 * 无论输入是对象数组、字符串数组、单字符串、单对象还是逗号/斜杠复合串，
 * 均可 100% 提取出规范的 SafeArtist 数组，彻底避免 TypeError。
 */
export function safeGetTrackArtists(track: any): SafeArtist[] {
  if (!track || typeof track !== "object") return [{ name: "未知歌手" }];

  const rawCandidates = [
    track.artists,
    track.ar,
    track.artist,
    track.singer,
  ];

  const result: SafeArtist[] = [];
  const seen = new Set<string>();

  const addName = (name: string, id?: string | number) => {
    const trimmed = name.trim();
    if (!trimmed || seen.has(trimmed.toLowerCase())) return;
    seen.add(trimmed.toLowerCase());
    result.push(id != null ? { id, name: trimmed } : { name: trimmed });
  };

  const parseString = (str: string) => {
    const parts = str.split(/[/\\&、，,;；|]/);
    for (const part of parts) {
      addName(part);
    }
  };

  for (const cand of rawCandidates) {
    if (!cand) continue;
    if (Array.isArray(cand)) {
      for (const item of cand) {
        if (!item) continue;
        if (typeof item === "string") {
          parseString(item);
        } else if (typeof item === "object") {
          const n = String(item.name ?? item.title ?? "").trim();
          if (n) {
            if (/[/\\&、，,;；|]/.test(n)) {
              parseString(n);
            } else {
              addName(n, item.id);
            }
          }
        }
      }
    } else if (typeof cand === "string") {
      parseString(cand);
    } else if (typeof cand === "object") {
      const n = String(cand.name ?? cand.title ?? "").trim();
      if (n) {
        if (/[/\\&、，,;；|]/.test(n)) {
          parseString(n);
        } else {
          addName(n, cand.id);
        }
      }
    }
    if (result.length > 0) {
      break;
    }
  }

  return result.length > 0 ? result : [{ name: "未知歌手" }];
}

/**
 * 安全获取格式化歌手字符串（如 "周杰伦 / 阿信"）
 */
export function safeGetArtistString(track: any, separator = " / "): string {
  const artists = safeGetTrackArtists(track);
  return artists.map((a) => a.name).filter(Boolean).join(separator);
}

/**
 * 对 track 对象执行安全规范化，确保 title、artists、duration 字段一定存在且合法
 */
export function ensureSafeTrack<T extends object>(track: T): T {
  if (!track || typeof track !== "object") return track;
  const anyTrack = track as any;

  const safeTitle = safeGetTrackTitle(anyTrack);
  anyTrack.title = safeTitle;
  anyTrack.name = safeTitle;

  const safeArtists = safeGetTrackArtists(anyTrack);
  anyTrack.artists = safeArtists;
  anyTrack.ar = safeArtists;

  const singer = safeGetArtistString(anyTrack, " / ");
  anyTrack.singer = singer;
  anyTrack.artist = singer;

  if (typeof anyTrack.duration !== "number" || isNaN(anyTrack.duration) || anyTrack.duration < 0) {
    const dt = Number(anyTrack.dt);
    anyTrack.duration = !isNaN(dt) && dt > 0 ? dt : 0;
  }
  return track;
}
