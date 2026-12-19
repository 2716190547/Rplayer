// 将 Rune 预览和旧版静态站点放到同一个临时站点，不向 dist 或 Tauri 安装包写入测试资源。
import { execFileSync } from "node:child_process";
import { cpSync, existsSync, mkdirSync, rmSync } from "node:fs";
import { join, resolve } from "node:path";

process.chdir(resolve(import.meta.dirname, ".."));
const standalone = process.argv.includes("--standalone");
const preview = "target/p2-web";
const out = standalone ? "target/web" : join(preview, "rune");
const localTool = "target/p2-tools/bin/wasm-bindgen";
const bindgen = existsSync(localTool) ? localTool : "wasm-bindgen";
if (!standalone && !existsSync("dist/index.html")) throw new Error("先运行 pnpm build 生成 Vue 入口");
if (execFileSync(bindgen, ["--version"], { encoding: "utf8" }).trim() !== "wasm-bindgen 0.2.129") {
  throw new Error("需要与 Cargo.lock 一致的 wasm-bindgen-cli 0.2.129");
}
execFileSync(
  "cargo",
  [
    "+1.100.0",
    "build",
    "-p",
    "splayer",
    "--bin",
    "splayer",
    ...(standalone ? [] : ["--features", "legacy-vue"]),
    "--locked",
    "--release",
    "--target",
    "wasm32-unknown-unknown",
  ],
  { stdio: "inherit" },
);
rmSync(standalone ? out : preview, { recursive: true, force: true });
if (!standalone) cpSync("dist", preview, { recursive: true });
mkdirSync(out);
execFileSync(
  bindgen,
  [
    "target/wasm32-unknown-unknown/release/splayer.wasm",
    "--target",
    "web",
    "--no-typescript",
    "--out-dir",
    out,
  ],
  { stdio: "inherit" },
);
for (const file of ["index.html", "manifest.webmanifest"]) {
  cpSync(join("apps/splayer/web", file), join(out, file));
}
cpSync("packaging/web", join(out, "icons"), { recursive: true });
for (const name of ["low", "high"]) {
  for (const ext of ["wav", "json", "png"]) {
    const file = name + "." + ext;
    cpSync(join("fixtures/p0-01", file), join(out, file));
  }
}
