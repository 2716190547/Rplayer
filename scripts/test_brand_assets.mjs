import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import {
  cpSync,
  globSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  statSync,
  symlinkSync,
} from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

process.chdir(resolve(import.meta.dirname, ".."));
const sharp = createRequire(resolve("target/brand-tools/package.json"))("sharp");

test("只复制路径、原稿摘要和脚本即可复现仓库中的品牌产物", (t) => {
  const cwd = mkdtempSync(join(tmpdir(), "rplayer-brand-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  for (const path of [
    "assets/brand/cerulean.json",
    "assets/brand/original.sha256",
    "scripts/generate-brand-assets.mjs",
    "scripts/package-app-icons.mjs",
  ]) {
    cpSync(path, join(cwd, path));
  }
  mkdirSync(join(cwd, "target"));
  symlinkSync(resolve("target/brand-tools"), join(cwd, "target/brand-tools"), "junction");
  for (const path of ["scripts/generate-brand-assets.mjs", "scripts/package-app-icons.mjs"]) {
    execFileSync(process.execPath, [path], { cwd });
  }
  const generated = (root) =>
    globSync(["assets/brand/**/*", "packaging/**/*", "docs/specs/rplayer-brand/sizes.png"], {
      cwd: root,
      exclude: [
        "packaging/linux/rplayer.desktop",
        ...(process.platform === "darwin" ? [] : ["packaging/macos/AppIcon.icns"]),
      ],
    })
      .filter((file) => statSync(join(root, file)).isFile())
      .sort();
  const files = generated(cwd);
  assert.deepEqual(files, generated("."));
  for (const file of files) {
    assert.ok(readFileSync(file).equals(readFileSync(join(cwd, file))), file);
  }
});

test(
  "macOS 图层清单逐个匹配文件，平面 ICNS 可解出十种规格",
  { skip: process.platform !== "darwin" },
  async (t) => {
    const dir = "packaging/macos/AppIcon.icon";
    const { groups } = JSON.parse(readFileSync(dir + "/icon.json"));
    const layers = groups.flatMap((g) => g.layers.map((l) => l["image-name"]));
    assert.equal(layers.length, 4);
    assert.deepEqual(layers.sort(), readdirSync(dir + "/Assets").sort());
    const cwd = mkdtempSync(join(tmpdir(), "rplayer-icons-"));
    t.after(() => rmSync(cwd, { recursive: true, force: true }));
    const set = join(cwd, "AppIcon.iconset");
    execFileSync("iconutil", ["-c", "iconset", "-o", set, "packaging/macos/AppIcon.icns"]);
    for (const pt of [16, 32, 128, 256, 512])
      for (const scale of [1, 2]) {
        const file = join(set, `icon_${pt}x${pt}${scale === 2 ? "@2x" : ""}.png`);
        const { width, height, hasAlpha } = await sharp(file).metadata();
        assert.deepEqual([width, height, hasAlpha], [pt * scale, pt * scale, true], file);
      }
  },
);

test("Windows 与 Web ICO 目录和帧内容一致", async () => {
  for (const [file, sizes] of [
    ["packaging/windows/rplayer.ico", [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]],
    ["packaging/web/favicon.ico", [16, 32]],
  ]) {
    const ico = readFileSync(file);
    assert.equal(ico.readUInt32LE(0), 65536);
    assert.equal(ico.readUInt16LE(4), sizes.length);
    let offset = 6 + 16 * sizes.length;
    for (const [i, size] of sizes.entries()) {
      const entry = 6 + 16 * i;
      assert.deepEqual([ico[entry] || 256, ico[entry + 1] || 256], [size, size]);
      assert.equal(ico.readUInt32LE(entry + 12), offset);
      const end = offset + ico.readUInt32LE(entry + 8);
      const { width, height } = await sharp(ico.subarray(offset, end)).metadata();
      assert.deepEqual([width, height], [size, size]);
      offset = end;
    }
    assert.equal(offset, ico.length);
  }
});

test("iOS 母图和逐尺寸声明匹配且无透明通道", async () => {
  const dir = "packaging/ios/Assets.xcassets/AppIcon.appiconset";
  const { images } = JSON.parse(readFileSync(dir + "/Contents.json"));
  assert.deepEqual(images.flatMap((i) => i.appearances?.map((a) => a.value) ?? []).sort(), [
    "dark",
    "tinted",
  ]);
  for (const { size, scale, filename } of images) {
    const px = parseFloat(size) * parseFloat(scale ?? "1x");
    const { width, height, hasAlpha } = await sharp(join(dir, filename)).metadata();
    assert.deepEqual([width, height, hasAlpha], [px, px, false], filename);
  }
});

test("Maskable 的底板满版且主体在中央 80% 安全圈内", async () => {
  const { data, info } = await sharp("packaging/web/maskable-512.png")
    .ensureAlpha()
    .raw()
    .toBuffer({ resolveWithObject: true });
  assert.deepEqual([info.width, info.height], [512, 512]);
  let count = 0;
  for (let i = 0; i < data.length; i += 4) {
    assert.equal(data[i + 3], 255);
    if (data[i] === 244 && data[i + 1] === 242 && data[i + 2] === 237) continue;
    count++;
    assert.ok(Math.hypot(((i / 4) % 512) - 255.5, Math.floor(i / 2048) - 255.5) <= 512 * 0.4);
  }
  assert.ok(count > 0);
});
