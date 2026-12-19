# Rplayer

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-horizontal-dark.svg">
  <img src="assets/brand/lockup-horizontal-color.svg" width="210" alt="Rplayer">
</picture>

Rplayer 是一款使用 Rust + Rune 构建的跨平台音乐播放器，目标统一覆盖桌面、移动和 Web 客户端。

[下载多平台预发布版](https://github.com/2716190547/Rplayer/releases) · [v0.1.0 选包与安装说明](docs/releases/v0.1.0.md)

**[Rust + Rune 全平台迁移规划](docs/specs/rust-rune.md)** 覆盖 macOS、Windows、Linux、
iOS、Android 和 Web。开发顺序、任务依赖与验收条件见 [P0–P5 阶段任务表](docs/specs/rust-rune-tasks.md)。

> 主分支（`main`）已整理为以 Rust 为主的代码结构。旧版 Vue 3 + TypeScript + Tauri 2
> 基线源码已从主分支跟踪中移除（完整历史保留在提交 `a484fb2`）。

## 仓库结构

| 路径 | 内容 |
| --- | --- |
| [apps/splayer/](apps/splayer/) | Rune 跨平台客户端入口、界面、设置、托盘与品牌渲染 |
| [crates/splayer-core/](crates/splayer-core/) | 无宿主依赖的共享核心（播放时钟、队列、歌词解析、请求编号、缓存策略、脱敏模型） |
| [crates/splayer-native/](crates/splayer-native/) | 原生服务（SQLite 曲库、扫描、CUE、标签编辑、音频代理、音源解析、离线缓存、账号迁移与 EAPI 客户端） |
| [assets/brand/](assets/brand/) · [packaging/](packaging/) | Rplayer 品牌矢量原稿及多端图标、桌面文件与 Android/iOS 打包资源 |
| [scripts/](scripts/) | 样本生成、macOS 打包安装、Web/iOS/Android 构建与品牌校验脚本 |
| [docs/specs/](docs/specs/) · [docs/adr/](docs/adr/) | 迁移规划、任务验收记录、品牌规范与架构决策 |

## 本地开发与测试

在仓库根目录执行。macOS 可使用 Rust 1.100.0 与 Xcode；首次构建会拉取 [Cargo.toml](Cargo.toml) 锁定的 Rune 提交。

### macOS 原生客户端

先生成合成样本，再运行客户端或工作区测试：

```sh
node scripts/generate_p0_samples.mjs
cargo +1.100.0 run --locked --release -p splayer
cargo +1.100.0 run --locked --release -p splayer -- fixtures/p0-01/high.wav
cargo +1.100.0 test --locked --release --workspace
```

可将音频参数换成本地文件，同目录同名的 `.png` 用作封面。歌词按 `.json`（P0 时间轴）、
`.ttml`、`.yrc`、`.qrc`（明文）、`.lrc` 顺序查找，文本歌词可搭配同名 `.trans.lrc`
与 `.roma.lrc`（UTF-8，单个上限 4 MiB）。

打包与安装：

```sh
bash scripts/install_macos_app.sh --package-only  # 仅打包至 target/macos/
bash scripts/install_macos_app.sh                 # 安装并重启 /Applications/Rplayer.app
```

安装脚本仅操作 `/Applications/Rplayer.app`，不会覆盖本机已有的 `/Applications/SPlayer.app`。
[品牌资源与验收记录](docs/specs/rplayer-brand.md#本机交付记录)包含图标重建命令、浅深色截图与各平台验证范围。

### 多平台打包

在对应平台执行 `bash scripts/package_release.sh <平台>`。脚本会先生成合成音频，输出到
`target/packages/`。本地打包不上传文件。

| 平台参数 | 构建环境 | 产物 |
| --- | --- | --- |
| `macos` | Apple Silicon、Xcode | DMG、ZIP |
| `windows` | x86_64、MSVC、Git Bash、NSIS、7-Zip | 安装 EXE、便携 ZIP |
| `linux` | Ubuntu 24.04 x86_64 或 ARM64、dpkg | DEB、tar.gz |
| `android` | Ubuntu、JDK、Android SDK/NDK、Kotlin、两个 Android Rust 目标 | arm64-v8a 和 x86_64 测试签名 APK |
| `ios` | Apple Silicon、Xcode、两个 iOS ARM64 Rust 目标 | 未签名真机 IPA、模拟器 ZIP |
| `web` | Rust wasm32-unknown-unknown、wasm-bindgen-cli 0.2.129、zip | 独立静态站 ZIP |

[打包工作流](.github/workflows/packages.yml)列出各环境依赖。在 GitHub Actions 手动运行
**Rplayer packages** 可生成全部产物及 `SHA256SUMS`。维护者可在核验后手动运行
[预发布工作流](.github/workflows/prerelease.yml)，填写成功打包的运行编号。
该流程会校验文件和源码版本，读取 `docs/releases/v版本号.md`，将预发布标签指向打包提交。

## 来源与许可

Rplayer 演进自 SPlayer-Tauri，界面与交互设计参考自
[SPlayer-Next](https://github.com/SPlayer-Dev/SPlayer-Next)（@imsyy）。
`crates/splayer-native` 复用了原 `src-tauri` 的本地曲库、CUE、标签、扫描、音频代理与音源解析模块；
品牌图形（`assets/brand/`、`packaging/`）为 Rplayer 原创设计，
共享核心 `splayer-core` 与 Rune 客户端（`apps/splayer/`）为本项目面向全平台架构的重构与重写部分。

- **主要依赖与素材：** [Rune](https://github.com/anomalyco/rune)（MIT）、
  [roxmltree](https://github.com/RazrFalcon/roxmltree)（MIT / Apache-2.0）、
  [Lucide](https://github.com/lucide-icons/lucide) 图标集（ISC，提取至 `apps/splayer/src/icons.rs`）与
  OpenCC 简繁映射表（`crates/splayer-native/src/zh.rs`）。
- **沿用项目与致谢：** [SPlayer](https://github.com/SPlayer-Dev/SPlayer)、
  [UnblockNeteaseMusic](https://github.com/UnblockNeteaseMusic/server)。
- **历史基线（提交 `a484fb2`）曾使用：** [Tauri](https://tauri.app/)、
  [applemusic-like-lyrics](https://github.com/Steve-xmh/applemusic-like-lyrics) 与
  [NeteaseCloudMusicApiEnhanced](https://github.com/neteasecloudmusicapienhanced/api-enhanced)。

本项目基于 [GNU Affero General Public License v3.0 (AGPL-3.0)](https://www.gnu.org/licenses/agpl-3.0.html) 许可开源。
自 2026-12-19 起由 Rplayer 持续修改并演进，原始版权与许可声明完整保留。

- **修改与分发：** 任何修改或分发都必须同样基于 **AGPL-3.0**，并一并提供完整源代码。
- **派生作品：** 必须同样采用 **AGPL-3.0**，并在适当位置保留本项目的许可与版权信息。
- **署名：** 必须保留原作者及版权信息。可为二次开发添加你自己的署名，但不得移除或篡改原始信息。
- **商业用途：** 如用于售卖或其他盈利用途，必须提供源代码及原项目链接。由于本项目涉及第三方服务，商业使用可能存在法律风险。
- **免责：** 本软件按「现状」提供，不附带任何形式的担保，详见 AGPL-3.0。

## 免责声明

本项目仅供个人学习与研究使用，禁止用于商业及非法用途。部分功能依赖第三方 API，使用者须自行确保其使用符合相关法律法规及服务协议。对于因使用本项目而产生的任何直接或间接后果，作者不承担任何责任。
