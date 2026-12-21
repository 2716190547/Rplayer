// 仅重建图标时需要 sharp，常规构建直接使用仓库里的产物。
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createRequire } from "node:module";

const sharp = createRequire(new URL("../target/brand-tools/package.json", import.meta.url))(
  "sharp",
);

process.chdir(resolve(import.meta.dirname, ".."));
if (sharp.versions.sharp !== "0.34.5" || sharp.versions.rsvg !== "2.61.2")
  throw new Error("请使用 sharp 0.34.5 和内置 librsvg 2.61.2");
function save(file, data) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, data);
}
// 将目标像素尺寸交给 SVG 渲染器，避免先栅格化再缩小。
function render(name, size) {
  const src = readFileSync(`assets/brand/${name}.svg`, "utf8").replace(
    "<svg ",
    `<svg width="${size}" height="${size}" `,
  );
  return sharp(Buffer.from(src));
}
const app = (size) => (size <= 24 ? "derived/app-small" : "app-icon-paper");
const png = (name, size) => render(name, size).png().toBuffer();
const square = (size, mode = "light") =>
  render("derived/square-" + mode, size)
    .removeAlpha()
    .png()
    .toBuffer();

async function ico(file, sizes, source) {
  const images = await Promise.all(sizes.map((size) => png(source(size), size)));
  const header = Buffer.alloc(6 + 16 * sizes.length);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(sizes.length, 4);
  let offset = header.length;
  images.forEach((data, i) => {
    const entry = 6 + 16 * i;
    header[entry] = header[entry + 1] = sizes[i] % 256;
    header.writeUInt16LE(1, entry + 4);
    header.writeUInt16LE(32, entry + 6);
    header.writeUInt32LE(data.length, entry + 8);
    header.writeUInt32LE(offset, entry + 12);
    offset += data.length;
  });
  save(file, Buffer.concat([header, ...images]));
}
await ico("packaging/windows/rplayer.ico", [16, 20, 24, 32, 40, 48, 64, 96, 128, 256], (size) =>
  size <= 24 ? "derived/windows-small" : "derived/windows-master",
);
const hicolor = "packaging/linux/hicolor";
for (const n of [16, 24, 32, 48, 64, 128, 256, 512])
  save(`${hicolor}/${n}x${n}/apps/rplayer.png`, await png(app(n), n));
save(hicolor + "/scalable/apps/rplayer.svg", readFileSync("assets/brand/app-icon-paper.svg"));
for (const n of [16, 20, 24, 32]) {
  for (const mode of ["light", "dark"])
    save(`packaging/tray/${mode}-${n}.png`, await png("derived/tray-" + mode, n));
  save(`packaging/tray/paper-${n}.png`, await png("derived/app-small", n));
}
for (const n of [16, 32]) save(`packaging/macos/tray-${n}.png`, await png("tray-mono", n));

if (process.platform === "darwin") {
  const temp = mkdtempSync(join(tmpdir(), "rplayer-"));
  try {
    const set = join(temp, "AppIcon.iconset");
    for (const pt of [16, 32, 128, 256, 512])
      for (const scale of [1, 2]) {
        const size = pt * scale;
        const margin = Math.round((size * 100) / 1024);
        const image = await render(
          pt === 16 ? "derived/dock-small" : "derived/dock-master",
          size - 2 * margin,
        )
          .extend({ top: margin, bottom: margin, left: margin, right: margin, background: "#0000" })
          .png()
          .toBuffer();
        save(`${set}/icon_${pt}x${pt}${scale === 2 ? "@2x" : ""}.png`, image);
      }
    execFileSync("iconutil", ["-c", "icns", "-o", "packaging/macos/AppIcon.icns", set]);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
}
const web = "packaging/web/";
save(web + "favicon.svg", readFileSync("assets/brand/favicon-small.svg"));
await ico(web + "favicon.ico", [16, 32], () => "favicon-small");
for (const n of [16, 32]) save(web + `favicon-${n}.png`, await png("favicon-small", n));
save(web + "apple-touch-icon.png", await square(180));
for (const n of [192, 512]) save(web + `icon-${n}.png`, await png("app-icon-paper", n));
save(web + "maskable-512.png", await png("app-icon-maskable", 512));

const ios = "packaging/ios/Assets.xcassets/";
const set = ios + "AppIcon.appiconset/";
const info = { author: "xcode", version: 1 };
const images = [];
for (const [idiom, points, scales] of [
  ["iphone", [20, 29, 40, 60], [2, 3]],
  ["ipad", [20, 29, 40, 76], [1, 2]],
  ["ipad", [83.5], [2]],
  ["ios-marketing", [1024], [1]],
]) {
  for (const pt of points)
    for (const scale of scales) {
      const filename = `icon-${pt * scale}.png`;
      save(set + filename, await square(pt * scale));
      images.push({ idiom, filename, size: `${pt}x${pt}`, scale: scale + "x" });
    }
}
// 保留逐尺寸的 iPhone、iPad 与商店图，让新系统按外观选择附加的通用母图。
for (const value of ["dark", "tinted"]) {
  const filename = "icon-" + value + ".png";
  const image = render("derived/square-dark", 1024).removeAlpha();
  if (value === "tinted") image.grayscale();
  save(set + filename, await image.png().toBuffer());
  images.push({
    idiom: "universal",
    platform: "ios",
    size: "1024x1024",
    filename,
    appearances: [{ appearance: "luminosity", value }],
  });
}
save(ios + "Contents.json", JSON.stringify({ info }, null, 2) + "\n");
save(set + "Contents.json", JSON.stringify({ images, info }, null, 2) + "\n");

// 原尺寸像素对照，较大的母图可在单独文件中查看。
const rows = [];
for (const [i, background] of ["#e7e4dc", "#252422"].entries()) {
  let left = 16;
  for (const n of [16, 20, 24, 32, 48, 128]) {
    rows.push({ input: await png(app(n), n), left, top: i * 160 + 80 - n / 2 });
    left += n + 12;
  }
  for (const source of ["app-icon-paper", "derived/dock-master"]) {
    rows.push({ input: await png(source, 64), left, top: i * 160 + 48 });
    left += 80;
  }
  for (const n of [16, 18, 32, 36]) {
    const tray = render("tray-mono", n);
    if (i) tray.negate({ alpha: false });
    rows.push({ input: await tray.png().toBuffer(), left, top: i * 160 + 80 - n / 2 });
    left += n + 12;
  }
  rows.unshift({
    input: { create: { width: 720, height: 160, channels: 4, background } },
    top: 160 * i,
    left: 0,
  });
}
save(
  "docs/specs/rplayer-brand/sizes.png",
  await sharp({ create: { width: 720, height: 320, channels: 4, background: "#0000" } })
    .composite(rows)
    .png()
    .toBuffer(),
);
// 尚无 Android 宿主，独立生成可复制到 res/ 的资源。保留 108dp 图层中心安全区。
const android = "packaging/android";
const { theme, master, small } = JSON.parse(readFileSync("assets/brand/cerulean.json"));
for (const [density, size] of Object.entries({
  mdpi: 48,
  hdpi: 72,
  xhdpi: 96,
  xxhdpi: 144,
  xxxhdpi: 192,
})) {
  save(`${android}/res/mipmap-${density}/ic_launcher.png`, await png("app-icon-paper", size));
}
save(android + "/store.png", await square(512));
save(
  android + "/res/values/rplayer.xml",
  `<resources>
  <color name="rplayer_paper">${theme.paperBg}</color>
</resources>
`,
);
for (const api of [26, 33]) {
  save(
    `${android}/res/mipmap-anydpi-v${api}/ic_launcher.xml`,
    `<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
  <background android:drawable="@color/rplayer_paper" />
  <foreground android:drawable="@drawable/rplayer_foreground" />
${api === 33 ? '  <monochrome android:drawable="@drawable/rplayer_monochrome" />\n' : ""}</adaptive-icon>
`,
  );
}
for (const layer of ["foreground", "monochrome", "notification"]) {
  const notification = layer === "notification";
  const side = notification ? 24 : 108;
  const scale = notification ? 1 : 0.65;
  const paths = (notification ? small : master)
    .map(({ part, d }) => {
      const color =
        layer !== "foreground" ? "#FFFFFF" : part === "leaf" ? theme.accentLight : theme.inkLight;
      return `    <path android:fillColor="${color}" android:pathData="${d}" />`;
    })
    .join("\n");
  save(
    `${android}/res/drawable/rplayer_${layer}.xml`,
    `<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="${side}dp" android:height="${side}dp"
    android:viewportWidth="256" android:viewportHeight="256">
  <group android:pivotX="128" android:pivotY="128" android:scaleX="${scale}" android:scaleY="${scale}">
${paths}
  </group>
</vector>
`,
  );
}
