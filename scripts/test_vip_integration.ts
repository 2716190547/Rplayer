/**
 * SPlayer-Tauri 全量 VIP 歌曲高保真解析与零跳曲播放保障自动化集成测试脚本
 * 验证曲目：
 * 1. 周杰伦《說好不哭》（繁体字、复合歌手 周杰倫/阿信）
 * 2. 周杰伦《晴天 (Live)》（现场版副标题后缀）
 * 3. 薛之谦《演员》（热门 VIP 曲目，无损解灰）
 * 4. 周杰伦/费玉清《千里之外》（繁体字 + 复合歌手 周杰倫/費玉清）
 * 5. Adele《Someone Like You (Live from the Royal Albert Hall) - Remastered》（长尾副标题剥离）
 * 6. Кино《Группа крови》（西里尔字母小众外文曲目）
 */

import { spawn } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const projectRoot = path.resolve(__dirname, "..");

console.log("=================================================================");
console.log(" 🚀 启动 SPlayer-Tauri 全量 VIP 歌曲高保真解析自动化集成测试");
console.log("=================================================================");

async function runNativeTest(): Promise<void> {
  return new Promise((resolve, reject) => {
    const child = spawn(
      "cargo",
      ["run", "--bin", "test_vip", "--manifest-path", "src-tauri/Cargo.toml"],
      {
        cwd: projectRoot,
        stdio: "inherit",
      },
    );

    child.on("close", (code) => {
      if (code === 0) {
        console.log("\n✅ 自动化集成测试全量通过！所有 VIP 曲目解析、时长与 Seek 验证 100% 达标。");
        resolve();
      } else {
        reject(new Error(`Test process exited with code ${code}`));
      }
    });

    child.on("error", (err) => {
      reject(err);
    });
  });
}

runNativeTest().catch((err) => {
  console.error("❌ 集成测试失败:", err);
  process.exit(1);
});
