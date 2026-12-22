import { existsSync, mkdirSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { crc32, deflateSync } from "node:zlib";

const args = new Set(process.argv.slice(2));
const bundleOnly = args.has("--bundle-only");
const force = args.has("--force");
const output = "fixtures/p0-01";
const scriptMtime = statSync(import.meta.filename).mtimeMs;
const bundleFiles = ["low", "high"].flatMap((id) => [`${id}.wav`, `${id}.json`, `${id}.png`]);
const fullFiles = [
  ...bundleFiles,
  "low.yrc",
  "low.en.yrc",
  "high.yrc",
  "high.en.yrc",
  "album.wav",
  "album.cue",
  "manifest.json",
];
const expectedFiles = bundleOnly ? bundleFiles : fullFiles;
if (
  !force &&
  expectedFiles.every((file) => {
    const path = join(output, file);
    if (!existsSync(path)) return false;
    const stat = statSync(path);
    return stat.size > 0 && stat.mtimeMs >= scriptMtime;
  })
) {
  console.log(`跳过生成：${output} 已包含最新${bundleOnly ? "打包" : "测试"}样本`);
  process.exit(0);
}
mkdirSync(output, { recursive: true });
const write = (name, data) => writeFileSync(join(output, name), data);
const json = (name, data) => write(name, JSON.stringify(data, null, 2) + "\n");

const sampleRate = 24000;
const seconds = 20;
const beatsPerLine = 5;
const cut = 73;
const total = 300;

// 每个整秒从零相位起音，标记音首尾各淡入淡出 5 ms，避免把接缝误听成节拍。
function beat(hz, markerHz) {
  const pcm = Buffer.alloc(sampleRate * 2);
  for (let i = 0; i < sampleRate; i++) {
    const t = i / sampleRate;
    const phase = 2 * Math.PI * t;
    const gain = Math.max(0, Math.min(1, t / 0.005, (0.08 - t) / 0.005));
    const signal = 3000 * Math.sin(hz * phase) + gain * 5000 * Math.sin(markerHz * phase);
    pcm.writeInt16LE(Math.round(signal), i * 2);
  }
  return pcm;
}

function tone(hz, length) {
  const downbeat = beat(hz, 1600);
  const tick = beat(hz, 1200);
  return Array.from({ length }, (_, i) => (i % beatsPerLine === 0 ? downbeat : tick));
}

function wav(beats) {
  const size = beats.length * sampleRate * 2;
  const header = Buffer.alloc(44);
  header.write("RIFF");
  header.writeUInt32LE(36 + size, 4);
  header.write("WAVEfmt ", 8);
  header.writeUInt32LE(16, 16);
  header.writeUInt16LE(1, 20); // PCM
  header.writeUInt16LE(1, 22); // 单声道
  header.writeUInt32LE(sampleRate, 24);
  header.writeUInt32LE(sampleRate * 2, 28);
  header.writeUInt16LE(2, 32);
  header.writeUInt16LE(16, 34);
  header.write("data", 36);
  header.writeUInt32LE(size, 40);
  return Buffer.concat([header, ...beats]);
}

// 直接生成 RGB PNG，避免依赖字体、图形环境或外部图片。
function chunk(type, data) {
  const bytes = Buffer.alloc(data.length + 12);
  bytes.writeUInt32BE(data.length);
  bytes.write(type, 4);
  data.copy(bytes, 8);
  bytes.writeUInt32BE(crc32(bytes.subarray(4, -4)), bytes.length - 4);
  return bytes;
}

function cover(color) {
  const size = 256;
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8;
  header[9] = 2;
  const stride = 1 + size * 3;
  const rows = Buffer.alloc(stride * size);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const r = Math.hypot(x - 127.5, y - 127.5);
      let pixel = color;
      if (r < 106 && r > 36) pixel = r % 8 < 1 ? [55, 62, 80] : [23, 26, 42];
      if (r < 7) pixel = [255, 249, 226];
      rows.set(pixel, y * stride + 1 + x * 3);
    }
  }
  return Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", header),
    chunk("IDAT", deflateSync(rows)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

function lyrics(lines) {
  return lines.map(([zh, en], i) => {
    const startTime = i * beatsPerLine * 1000;
    const words = [...zh].map((word, j) => ({
      word,
      startTime: startTime + j * 1000,
      endTime: startTime + (j + 1) * 1000,
    }));
    return {
      startTime,
      endTime: startTime + beatsPerLine * 1000,
      words,
      translatedLyric: en,
      romanLyric: "",
      isBG: false,
      isDuet: false,
    };
  });
}

function yrc(lines, english) {
  return lines
    .map(({ startTime, endTime, words, translatedLyric }) => {
      const text = english ? translatedLyric.split(" ") : words.map((w) => w.word);
      const tokens = text.map((word, i) => {
        const span = words[i];
        return `(${span.startTime},${span.endTime - span.startTime},0)${word}`;
      });
      return `[${startTime},${endTime - startTime}]` + tokens.join(english ? " " : "") + "\n";
    })
    .join("");
}

const tracks = [
  { id: "low", hz: 440, color: [90, 216, 192], first: ["低音轻轻响", "A low tone rings softly"] },
  { id: "high", hz: 660, color: [255, 141, 99], first: ["高音轻轻响", "A high tone rings softly"] },
].map(({ id, hz, color, first }) => {
  const timeline = lyrics([
    first,
    ["秒针向前走", "The second hand moves on"],
    ["回声穿过窗", "An echo crosses the window"],
    ["余音慢慢散", "The last note fades away"],
  ]);
  write(`${id}.wav`, wav(tone(hz, seconds)));
  write(`${id}.png`, cover(color));
  if (!bundleOnly) {
    write(`${id}.yrc`, yrc(timeline, false));
    write(`${id}.en.yrc`, yrc(timeline, true));
  }
  json(`${id}.json`, timeline);
  return {
    id,
    source: "local",
    path: `${id}.wav`,
    title: `${hz} Hz`,
    artists: [{ name: "Rplayer" }],
    duration: seconds * 1000,
    cover: `${id}.png`,
    hz,
    timeline: `${id}.json`,
    lyrics: `${id}.yrc`,
    translation: `${id}.en.yrc`,
  };
});

if (bundleOnly) {
  console.log(`已生成打包样本 ${output}/{low,high}.{wav,json,png}`);
  process.exit(0);
}

write("album.wav", wav([...tone(tracks[0].hz, cut), ...tone(tracks[1].hz, total - cut)]));
const mm = String(Math.floor(cut / 60)).padStart(2, "0");
const ss = String(cut % 60).padStart(2, "0");
write(
  "album.cue",
  `PERFORMER "Rplayer"
TITLE "P0-01"
FILE "album.wav" WAVE
  TRACK 01 AUDIO
    TITLE "Low"
    INDEX 01 00:00:00
  TRACK 02 AUDIO
    TITLE "High"
    INDEX 01 ${mm}:${ss}:00
`,
);

json("manifest.json", {
  tracks,
  queue: [
    { queueItemId: "A", trackId: "low" },
    { queueItemId: "B", trackId: "high" },
    { queueItemId: "C", trackId: "low" },
  ],
  markersMs: Array.from({ length: seconds }, (_, i) => i * 1000),
  cue: { path: "album.cue", audio: "album.wav", cutMs: cut * 1000, durationMs: total * 1000 },
});
console.log(`已生成 ${output}/manifest.json`);
