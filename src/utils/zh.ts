/**
 * 简繁汉字双向对齐转换模块 (基于 OpenCC)
 */
import zhData from "./zhData.json";

const t2sMap: Record<string, string> = zhData.t2s;
const s2tMap: Record<string, string> = zhData.s2t;

export function toSimplified(text: string): string {
  if (!text) return "";
  let out = "";
  for (const c of text) {
    out += t2sMap[c] || c;
  }
  return out;
}

export function toTraditional(text: string): string {
  if (!text) return "";
  let out = "";
  for (const c of text) {
    out += s2tMap[c] || c;
  }
  return out;
}
