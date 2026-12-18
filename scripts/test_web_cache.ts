import assert from "node:assert/strict";

// 1. 验证音源缓存键构建逻辑
const cacheKeyForTrack = (track: { source: string; id: string }, songLevel?: string): string | null => {
  if (track.source === "local") return null;
  if (track.source === "streaming") return track.id ? `streaming:${track.id}` : null;
  const isOnline = ["netease", "qqmusic", "kugou"].includes(track.source);
  if (isOnline) return `${track.source}:${track.id}:${songLevel ?? "standard"}`;
  return null;
};

assert.equal(cacheKeyForTrack({ source: "netease", id: "12345" }, "standard"), "netease:12345:standard");
assert.equal(cacheKeyForTrack({ source: "streaming", id: "s-99" }), "streaming:s-99");
assert.equal(cacheKeyForTrack({ source: "local", id: "local-1" }), null);

// 2. 验证音质档位降级候选探测
const getCandidateKeys = (key: string): string[] => {
  const parts = key.split(":");
  if (parts.length !== 3) return [key];
  const [source, id, level] = parts;
  const levels = ["standard", "exhigh", "lossless", "hires"];
  const alts = levels.filter((l) => l !== level).map((l) => `${source}:${id}:${l}`);
  return [key, ...alts];
};

const candidates = getCandidateKeys("netease:1001:lossless");
assert.deepEqual(candidates, [
  "netease:1001:lossless",
  "netease:1001:standard",
  "netease:1001:exhigh",
  "netease:1001:hires",
]);

// 3. 验证最近缓存曲目向后环形扫描算法
const findNearestCached = (
  currentIndex: number,
  tracks: Array<{ id: string; source: string }>,
  cachedSet: Set<string>,
): number | null => {
  for (let i = currentIndex + 1; i < tracks.length; i++) {
    const k = cacheKeyForTrack(tracks[i], "standard");
    if (k && cachedSet.has(k)) return i;
  }
  for (let i = 0; i < currentIndex; i++) {
    const k = cacheKeyForTrack(tracks[i], "standard");
    if (k && cachedSet.has(k)) return i;
  }
  return null;
};

const playlist = [
  { source: "netease", id: "1" },
  { source: "netease", id: "2" },
  { source: "netease", id: "3" },
  { source: "netease", id: "4" },
];
const cached = new Set(["netease:3:standard"]);

// 在 index 0 遇到断网，应向后找到已缓存的 index 2
assert.equal(findNearestCached(0, playlist, cached), 2);
// 在 index 2 (已是这首)，向后没找到，回绕前缀也没其他缓存曲目，返回 null
assert.equal(findNearestCached(2, playlist, cached), null);

console.log("All web offline cache self-checks passed!");
