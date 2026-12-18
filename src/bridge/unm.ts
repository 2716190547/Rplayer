/**
 * SPlayer-Tauri 内置 UNM (UnblockNeteaseMusic) 音源智能解析器
 * 支持：酷我音乐 (Kuwo)、咪咕音乐 (Migu)、QQ音乐与第三方公共 API 解析
 */

export interface SongQuery {
  id?: string | number;
  name: string;
  singer: string;
  album?: string;
  interval?: string | number | null;
}

export interface ResolveResult {
  ok: boolean;
  url?: string;
  source?: string;
  bitrate?: number;
}

import { toSimplified } from "@/utils/zh";

/**
 * 将 interval 或毫秒数转为秒数
 */
function parseIntervalSeconds(interval?: string | number | null): number | null {
  if (!interval) return null;
  if (typeof interval === "number") {
    return interval > 1000 ? Math.round(interval / 1000) : interval;
  }
  if (typeof interval === "string") {
    if (interval.includes(":")) {
      const parts = interval.split(":").map(Number);
      if (parts.length === 2) return parts[0] * 60 + parts[1];
      if (parts.length === 3) return parts[0] * 3600 + parts[1] * 60 + parts[2];
    }
    const num = Number(interval);
    if (!isNaN(num)) return num > 1000 ? Math.round(num / 1000) : num;
  }
  return null;
}

/**
 * 清洗歌名与歌手名，剥离副标题并自动转为简体中文提高跨源命中率
 */
function cleanKeyword(str: string): string {
  if (!str) return "";
  const withoutBrackets = str
    .replace(/\(.*?\)|（.*?）|\[.*?\]|【.*?】|《.*?》|<.*?>/g, "")
    .replace(/\s+/g, " ")
    .trim();
  const withoutDashes = withoutBrackets.split(" - ")[0].split("——")[0].trim();
  const simp = toSimplified(withoutDashes);
  return simp || str.trim();
}

/**
 * 酷我音乐音源检索与多因子智能加权匹配
 */
async function resolveFromKuwo(query: SongQuery): Promise<string | null> {
  try {
    const targetSec = parseIntervalSeconds(query.interval);
    const keyword = encodeURIComponent(`${cleanKeyword(query.name)} ${cleanKeyword(query.singer)}`);
    let searchUrl = `https://search.kuwo.cn/r.s?client=kt&all=${keyword}&pn=0&rn=10&vipver=1&ft=music&encoding=utf8&rformat=json&mobi=1`;
    if (typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__) {
      searchUrl = `/kuwo-search/r.s?client=kt&all=${keyword}&pn=0&rn=10&vipver=1&ft=music&encoding=utf8&rformat=json&mobi=1`;
    }

    const searchRes = await fetch(searchUrl);
    if (!searchRes.ok) return null;
    const text = await searchRes.text();
    const data = JSON.parse(text.replace(/'/g, '"'));

    const list = data.abslist || [];
    if (list.length === 0) return null;

    // 智能多因子评分排序
    const scored = list.map((item: any) => {
      let score = 100;
      const itemSong = (item.SONGNAME || "").toLowerCase();
      const itemArtist = (item.ARTIST || "").toLowerCase();
      const dur = parseInt(item.DURATION, 10);

      // 伴奏 / DJ / 纯音乐 / 翻唱扣分 (除非原歌名本身带有)
      if (/伴奏|instrumental|karaoke|inst/i.test(itemSong)) score -= 60;
      if (/dj|remix|电音/i.test(itemSong) && !/dj|remix/i.test(query.name)) score -= 40;
      if (/live|现场|演唱会/i.test(itemSong) && !/live|现场/i.test(query.name)) score -= 30;
      if (/翻唱|cover/i.test(itemSong) || /翻唱/i.test(itemArtist)) score -= 40;

      // 精确时长匹配加分 (误差 <= 2秒为极高匹配)
      if (targetSec && !isNaN(dur) && dur > 0) {
        const diff = Math.abs(dur - targetSec);
        if (diff <= 2) score += 50;
        else if (diff <= 5) score += 30;
        else if (diff > 30) score -= 40;
      }

      return { item, score };
    });

    scored.sort((a: any, b: any) => b.score - a.score);

    // 逐一尝试高分候选直到直链解析成功
    for (const candidate of scored) {
      const topSong = candidate.item;
      const rid = topSong.MUSICRID ? topSong.MUSICRID.replace("MUSIC_", "") : null;
      if (!rid) continue;

      let playUrl = `https://antiserver.kuwo.cn/anti.s?type=convert_url&rid=${rid}&format=mp3&response=url`;
      if (typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__) {
        playUrl = `/kuwo-api/anti.s?type=convert_url&rid=${rid}&format=mp3&response=url`;
      }
      const playRes = await fetch(playUrl);
      if (playRes.ok) {
        const audioUrl = await playRes.text();
        const trimmed = audioUrl ? audioUrl.trim() : "";
        if (trimmed && trimmed.startsWith("http") && !trimmed.includes("588957081.mp3")) {
          return trimmed;
        }
      }
    }
  } catch (err) {
    console.warn("[UNM] Kuwo source resolution failed:", err);
  }
  return null;
}

/**
 * 咪咕音乐音源检索
 */
async function resolveFromMigu(query: SongQuery): Promise<string | null> {
  try {
    const keyword = encodeURIComponent(`${cleanKeyword(query.name)} ${cleanKeyword(query.singer)}`);
    const searchUrl = `https://m.music.migu.cn/migu/remoting/scr_search_tag?rows=5&type=2&keyword=${keyword}&pgc=1`;

    const res = await fetch(searchUrl, {
      headers: {
        Referer: "https://m.music.migu.cn",
        "User-Agent": "Mozilla/5.0 (iPhone; CPU iPhone OS 16_0 like Mac OS X)",
      },
    });
    if (!res.ok) return null;
    const data = await res.json();
    const musics = data.musics || [];
    if (musics.length > 0 && musics[0].mp3) {
      return musics[0].mp3;
    }
  } catch (err) {
    console.warn("[UNM] Migu source resolution failed:", err);
  }
  return null;
}

/**
 * UNM 核心入口：多源智能并发/降级匹配
 */
export async function resolvePlayableUrl(query: SongQuery): Promise<ResolveResult> {
  const songName = query.name || (query as any).title || "";
  const songArtist = query.singer || (query as any).artist || "";

  // 1. 若在 Tauri 桌面环境中，优先调用 Rust 嵌入的 unm_engine 原生系统网络
  if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const targetSec = parseIntervalSeconds(query.interval);
      const songIdStr = query.id ? String(query.id) : null;
      const rustUrl = await invoke<string>("resolve_unm_source", {
        title: songName,
        artist: songArtist,
        duration: targetSec || null,
        album: query.album || null,
        songId: songIdStr,
        song_id: songIdStr,
      });
      if (rustUrl) {
        return { ok: true, url: rustUrl, source: "unm-rust" };
      }
    } catch (e) {
      console.warn("[UNM-Rust] invoke primary query failed, trying cleaned keywords", e);
      try {
        const { invoke } = await import("@tauri-apps/api/core");
        const targetSec = parseIntervalSeconds(query.interval);
        const cleanName = cleanKeyword(songName);
        const cleanArtist = cleanKeyword(songArtist);
        if (cleanName !== songName || cleanArtist !== songArtist) {
          const songIdStr = query.id ? String(query.id) : null;
          const retryUrl = await invoke<string>("resolve_unm_source", {
            title: cleanName,
            artist: cleanArtist,
            duration: targetSec || null,
            album: query.album || null,
            songId: songIdStr,
            song_id: songIdStr,
          });
          if (retryUrl) {
            return { ok: true, url: retryUrl, source: "unm-rust" };
          }
        }
      } catch (retryErr) {
        console.warn("[UNM-Rust] cleaned keyword retry failed, falling back to JS network resolution", retryErr);
      }
    }
  }

  // 2. 若在 Web 浏览器环境，调用 Cloudflare Pages /unm 服务端函数 (集成 Kugou / Bilibili DASH)
  if (typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__) {
    try {
      const targetSec = parseIntervalSeconds(query.interval || (query as any).duration);
      const songIdStr = query.id ? String(query.id) : "";
      const params = new URLSearchParams({
        title: songName,
        artist: songArtist,
        album: query.album || "",
        duration: targetSec ? String(targetSec) : "",
        songId: songIdStr,
      });
      const res = await fetch(`/unm?${params.toString()}`);
      if (res.ok) {
        const json: any = await res.json();
        if (json.ok && json.url) {
          return { ok: true, url: json.url, source: json.source || "unm-cf" };
        }
      }
    } catch (e) {
      console.warn("[UNM-Web] call /unm failed:", e);
    }
  }

  // 3. 多音源前端备用匹配
  const kuwoUrl = await resolveFromKuwo(query);
  if (kuwoUrl) {
    return { ok: true, url: kuwoUrl, source: "kuwo" };
  }

  const miguUrl = await resolveFromMigu(query);
  if (miguUrl) {
    return { ok: true, url: miguUrl, source: "migu" };
  }

  return { ok: false };
}
