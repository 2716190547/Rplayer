# Rplayer

Rplayer 以 SPlayer-Tauri 为基础，计划使用 Rust + Rune 统一桌面、移动和 Web 客户端。

当前可运行版本使用 Vue 3、TypeScript 和 Tauri 2。Web 与桌面端共用播放界面，
桌面端由 Rust 提供本地曲库、音源请求和系统集成。音频播放目前使用 HTMLAudioElement。

**[Rust + Rune 全平台迁移规划](docs/specs/rust-rune.md)** 覆盖 macOS、Windows、Linux、
iOS、Android 和 Web。Rune 客户端尚未接入，迁移期间保留现有客户端作为行为基准和回退版本。
开发顺序、任务依赖与验收条件见 [P0–P5 阶段任务表](docs/specs/rust-rune-tasks.md)。

## 本地开发

在仓库根目录执行。首次运行可用 `pnpm install --frozen-lockfile` 安装锁定的前端依赖。
桌面开发还需要 Rust 和对应平台的构建工具。macOS 可复用已安装的 Rust 1.100.0 和 Xcode。

| 命令 | 用途 |
| --- | --- |
| `pnpm dev` | 启动 Web 开发服务器，地址为 <http://localhost:14558> |
| `pnpm build` | 构建主页面和三个辅助窗口页面，输出到 `dist/` |
| `pnpm preview` | 预览前端构建产物 |
| `pnpm tauri:dev` | 启动 Tauri 开发版 |
| `pnpm tauri:build` | 构建并打包当前平台的 Tauri 应用 |

当前 Rust 工程独立位于 [src-tauri](src-tauri/Cargo.toml)。使用 rustup 时可单次选择已有工具链，
无需切换全局默认版本。先执行 `pnpm build` 生成桌面端要嵌入的前端资源。

```sh
cargo +1.100.0 check --locked --manifest-path src-tauri/Cargo.toml
cargo +1.100.0 test --locked --manifest-path src-tauri/Cargo.toml --lib
```

Node.js 24 可直接运行 `node scripts/test_web_cache.ts`。该脚本仅自查缓存算法样例，
不覆盖真实浏览器离线播放。Tauri 的权限 schema 在构建时生成，安装包和生成的 schema 不纳入版本管理。

### 可选的口令登录

默认关闭。仅在受信任的私有环境中使用。Vite 开发服务器从启动进程读取
`AUTH_PIN`（六位数字）和 `NETEASE_COOKIE`，Pages Functions 从服务端环境读取同名变量。
口令验证成功会返回完整会话，公开部署应保持关闭。不要使用 `VITE_` 前缀，也不要提交真实配置。

## 代码与文档

| 入口 | 内容 |
| --- | --- |
| [播放控制](src/core/player/) · [桥接层](src/bridge/) | 队列、换源、播放事件、Web 和 Tauri 适配 |
| [桌面核心](src-tauri/src/) · [服务端函数](functions/) | Rust 曲库、标签、音频代理和 Web 部署接口 |
| [辅助窗口](windows/) · [共享类型](shared/types/) | 歌词窗口、播放模型与时间单位约定 |
| [术语表](GLOSSARY.md) · [离线缓存决策](docs/adr/0001-web-offline-audio-storage.md) | 跨端词汇与已有设计约束 |
| [历史交接记录](docs/history/交接文档.md) · [旧版功能规划](docs/history/NEXT_COMPATIBILITY_ROADMAP_PRD.md) | 供排查旧问题与追溯需求使用，版本和性能数据仅代表当时记录 |

## 来源与许可

界面源自 [SPlayer-Next](https://github.com/SPlayer-Dev/SPlayer-Next)（@imsyy），
感谢 [SPlayer](https://github.com/SPlayer-Dev/SPlayer)、
[applemusic-like-lyrics](https://github.com/Steve-xmh/applemusic-like-lyrics)、
[NeteaseCloudMusicApiEnhanced](https://github.com/neteasecloudmusicapienhanced/api-enhanced)、
[UnblockNeteaseMusic](https://github.com/UnblockNeteaseMusic/server) 与
[Tauri](https://tauri.app/)。

本项目基于 [GNU Affero General Public License v3.0 (AGPL-3.0)](https://www.gnu.org/licenses/agpl-3.0.html) 许可开源。

- **修改与分发：** 任何修改或分发都必须同样基于 **AGPL-3.0**，并一并提供完整源代码。
- **派生作品：** 必须同样采用 **AGPL-3.0**，并在适当位置保留本项目的许可与版权信息。
- **署名：** 必须保留原作者及版权信息。可为二次开发添加你自己的署名，但不得移除或篡改原始信息。
- **商业用途：** 如用于售卖或其他盈利用途，必须提供源代码及原项目链接。由于本项目涉及第三方服务，商业使用可能存在法律风险。
- **免责：** 本软件按「现状」提供，不附带任何形式的担保，详见 AGPL-3.0。

## 免责声明

本项目仅供个人学习与研究使用，禁止用于商业及非法用途。部分功能依赖第三方 API，使用者须自行确保其使用符合相关法律法规及服务协议。对于因使用本项目而产生的任何直接或间接后果，作者不承担任何责任。
