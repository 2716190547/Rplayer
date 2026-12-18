/**
 * 歌词获取与匹配桥接
 */

import { callNeteaseApi } from "../neteaseApi";

export const lyricsBridge = {
  matchById: async (platform: string, id: string | number) => {
    if (platform === "netease") {
      try {
        const res = await callNeteaseApi("lyric_new", { id });
        const yrc = res.yrc?.lyric;
        const lrc = res.lrc?.lyric || "";
        const tlyric = res.tlyric?.lyric;
        const klyric = res.klyric?.lyric || res.romalrc?.lyric;
        if (!lrc && !yrc) {
          return { ok: false, data: null };
        }
        return {
          ok: true,
          data: {
            platform: "netease" as const,
            format: yrc ? "yrc" : "lrc",
            content: yrc || lrc,
            translation: tlyric || undefined,
            translationFormat: tlyric ? "lrc" : undefined,
            romaji: klyric || undefined,
            romajiFormat: klyric ? "lrc" : undefined,
          },
        };
      } catch {
        return { ok: false, data: null };
      }
    }
    return { ok: false, data: null };
  },
  readEmbeddedLyrics: async () => null,
};
