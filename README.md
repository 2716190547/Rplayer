<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-horizontal-dark.svg">
  <img src="assets/brand/lockup-horizontal-color.svg" width="240" alt="Rplayer Logo" />
</picture>

# Rplayer

**基于 Rust + Rune 构建的原生跨平台音乐播放器，面向 macOS、Windows、Linux、iOS、Android 与 WebAssembly。**

[![Release](https://img.shields.io/github/v/release/2716190547/Rplayer?include_prereleases&label=Release&color=3D6599&style=flat-square)](https://github.com/2716190547/Rplayer/releases)
[![Rust](https://img.shields.io/badge/Rust-1.100.0-AD583B?logo=rust&logoColor=white&style=flat-square)](Cargo.toml)
[![UI](https://img.shields.io/badge/UI-Rune%20GPU%20Native-3D6599?style=flat-square)](https://github.com/anomalyco/rune)
[![Platforms](https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20iOS%20%7C%20Android%20%7C%20Web-485260?style=flat-square)](#下载与安装)
[![License](https://img.shields.io/badge/License-AGPL--3.0-537566?style=flat-square)](LICENSE)

**简体中文** · [English](README.en.md) · [官方网站](https://2716190547.github.io/Rplayer/zh-cn/) · [下载安装包](https://github.com/2716190547/Rplayer/releases) · [llms.txt](https://2716190547.github.io/Rplayer/llms.txt) · [GitHub 仓库](https://github.com/2716190547/Rplayer)

</div>

---

## 为什么选择 Rplayer？

**Rplayer** 是一款开源、GPU 原生渲染的 **Rust 跨平台音乐播放器**，基于 **Rune** 界面框架打造。它用单一原生代码库替代笨重的 Electron / Chromium 桌面套壳，同时覆盖桌面、移动与 WebAssembly，融合本地 SQLite 曲库、多格式逐字歌词（`.ttml`、`.yrc`、`.qrc`、`.lrc`）以及可选的网易云音乐账号与评论能力。

- **轻量原生渲染（无 Electron 开销）**：采用 **Rust 1.100.0** 与 **Rune** 构建，桌面端关窗后可进入 macOS 菜单栏轻量后台模式，暂停呼吸动效并释放 GPU 表面，音频持续播放。
- **多格式逐字歌词引擎**：支持 `.json`（P0 时间轴）、`.ttml`、`.yrc`、明文 `.qrc` 与 `.lrc`，支持同名 `.trans.lrc` 译文与 `.roma.lrc` 音译、时间偏移调节、播放栏歌词以及 LRC 导出。
- **本地曲库 + 可选云端服务**：使用 SQLite 管理本地曲库，支持目录扫描、CUE 分轨解析与 `lofty` 标签编辑；原生桌面与移动端可选接入网易云音乐（扫码 / Cookie 登录、账号同步与热评 / 最新评论），旧版 SPlayer-Tauri 只读迁移仅限桌面端。
- **暖纸 × 霁蓝视觉与 Beta 通道**：支持跟随系统 / 浅色 / 深色三态主题、三种窗口布局、封面取色与对比度校验，并在「设置 → 关于」提供官网直达、GitHub Releases 检测和 **Beta 测试版更新开关**。

> 主分支（`main`）已整理为以 Rust 为主的代码结构。旧版 Vue 3 + TypeScript + Tauri 2 基线源码已从主分支跟踪中移除（完整历史保留在提交 `a484fb2`）。

---

## 核心特性矩阵

| 模块 | 能力说明 |
| --- | --- |
| **播放与音频控制** | 支持播放本地音频与内置离线样本（`low.wav` / `high.wav`）；列表循环 / 单曲循环 / 随机播放；均衡器、倍速与音调、定时关闭弹窗；进度条支持拖动预览后松手定位。 |
| **多格式歌词引擎** | 按顺序解析 `.json`（P0 时间轴）、`.ttml`、`.yrc`、明文 `.qrc` 与 `.lrc`，可搭配 `.trans.lrc` 和 `.roma.lrc`（UTF-8，单个上限 4 MiB）；支持 `-10s` 到 `+10s` 时间偏移、译文开关、播放栏单行歌词、临时载入外部歌词与导出 LRC。 |
| **本地曲库与元数据** | 原生 SQLite 曲库（`rusqlite`）、目录扫描（`walkdir`）、CUE 分轨解析、音频标签读取与编辑（`lofty`）、本地音频代理、离线缓存与 OpenCC 简繁映射。 |
| **网易云音乐（可选）** | 原生桌面与移动端支持扫码 / Cookie 登录、启动恢复与账号同步；桌面凭据保存在 Rplayer 数据目录并限制为 `0600`，移动凭据保存在应用私有目录；桌面端另支持只读导入旧版 SPlayer-Tauri 登录态；提供本地 / 在线红心、歌单、每日推荐、云盘、收藏歌手热门歌曲分页、专辑曲目与歌曲热评 / 最新评论。 |
| **跨平台布局与品牌** | 桌面与窄屏自适应壳（含移动端悬浮 Dock 与侧滑抽屉）；Windows 融合标题栏；默认 / 通高侧栏 / 悬浮 Dock 三种布局；三态主题（跟随系统 / 浅色 / 深色）；默认霁蓝配色、自选强调色与封面取色；全屏播放器联动开合动效并遵循减弱动态效果偏好。 |
| **关于页与 Beta 更新通道** | 「设置 → 关于」提供官网入口、Releases 下载链接、使用引导以及基于 GitHub Releases API 的版本检测与**「接收 Beta 测试版更新」**开关（`include_beta_updates`）；桌面端可在应用内下载并核对 SHA-256，安装与重启仍需手动完成。 |
| **桌面集成与快捷键** | macOS 菜单栏托盘与后台轻量模式；桌面端可选启用全局播放快捷键（注册冲突时自动回滚）；应用内快捷键在编辑输入框时自动暂停。 |

---

## 架构与技术栈

```mermaid
flowchart LR
    Local["本地音频 · CUE · 歌词"] --> Native["splayer-native"]
    Cloud["网易云 EAPI · GitHub Releases"] --> Native
    subgraph Core["splayer-core（无宿主依赖）"]
        Playback["播放时钟与队列"]
        Lyrics["TTML / YRC / QRC / LRC 解析"]
        Models["脱敏模型与缓存策略"]
        SemVer["SemVer 与 Beta 通道筛选"]
    end
    Native --> App["apps/splayer（Rune 界面）"]
    UI["splayer-ui"] --> App
    State["splayer-state"] --> App
    Core --> App
    App --> Targets["macOS · Windows · Linux · iOS · Android · Web (WASM)"]
```

| 层级 | 技术栈 | 在 Rplayer 中的职责 |
| --- | --- | --- |
| **语言与工具链** | **Rust `1.100.0`** | 统一工作区构建桌面、移动与 WebAssembly 目标（见 [`Cargo.toml`](Cargo.toml)）。 |
| **跨平台 UI 框架** | **Rune**（[工作区锁定版本](Cargo.toml)） | GPU 原生绘制、音频播放、系统托盘、SVG/图像缓存、文本编辑、虚拟列表与 `web-browser` WASM 启动。 |
| **[设计系统](crates/splayer-ui/README.md)** | `splayer-ui` | 主题色、品牌标识、响应式布局、导航、设置控件与歌曲行。 |
| **共享核心（`splayer-core`）** | 纯 Rust + `serde` + `roxmltree` | 无宿主依赖的播放时钟、队列、歌词解析、请求编号防竞态、缓存策略、脱敏网易云模型与 SemVer 更新比较。 |
| **原生服务（`splayer-native`）** | `rusqlite`、`lofty`、`walkdir`、`reqwest`、`tokio`、`sha2`、`aes` | SQLite 曲库、扫描器、CUE 解析、标签编辑、音频代理、UNM 解析、离线缓存、账号迁移、EAPI 客户端与更新检查。 |
| **图标与简繁转换** | **Lucide** (ISC) · **OpenCC** | 图标提取至 `crates/splayer-ui/src/icons.rs`，简繁映射位于 `crates/splayer-zh/src/lib.rs`。 |

### 仓库结构

```text
Rplayer/
├── apps/splayer/          # Rune 跨平台客户端（界面、设置、关于与更新状态、托盘、品牌与 Web 入口）
├── crates/
│   ├── splayer-core/      # 无宿主依赖共享核心（播放、队列、歌词、请求编号、缓存、网易云模型、SemVer 更新）
│   ├── splayer-native/    # 原生服务（SQLite、扫描、CUE、标签编辑、代理、UNM、迁移、EAPI、GitHub Releases 检测）
│   ├── splayer-state/     # 页面状态、现场恢复、听歌统计与桌面控制
│   ├── splayer-ui/        # 设计系统、图标、品牌标识与共享 Rune 组件
│   └── splayer-zh/        # 繁简映射表
├── assets/brand/          # Rplayer 品牌矢量原稿与配色令牌
├── packaging/             # 多端图标、macOS AppIcon.icon、Windows NSIS、Linux desktop、Android/iOS 清单
├── scripts/               # 样本生成、macOS 安装脚本、多平台打包与品牌资产校验脚本
├── docs/                  # 迁移规划（rust-rune.md）、任务验收记录、品牌规范与版本发布说明
├── README.md              # 简体中文说明（默认）
├── README.en.md           # 英文说明
└── llms.txt               # 面向 AI 助手与检索系统的结构化项目摘要
```

---

## 下载与安装

请前往 **[GitHub Releases](https://github.com/2716190547/Rplayer/releases)** 或 **[Rplayer 官方网站](https://2716190547.github.io/Rplayer/zh-cn/download/)** 下载对应平台安装包，并使用同页的 `SHA256SUMS` 校验完整性。

**最新版本：`v0.2.3`**（[发布说明](docs/releases/v0.2.3.md)）——Android 采用固定签名，支持应用内下载更新，修复后台播放中断和系统返回动效丢失。

| 平台 | 文件后缀 | 当前验证状态 | 安装说明 |
| --- | --- | --- | --- |
| **macOS 13+（Apple Silicon）** | `macos-arm64.dmg` / `.zip` | 本机已验证 | 将 `Rplayer.app` 拖入 `/Applications`。仅本地 Ad-Hoc 签名，尚未经 Apple 公证。 |
| **Windows `x86_64`** | `windows-x86_64-setup.exe` / `.zip` | 已交叉构建与 CI 打包，待实机验收 | 运行安装器，或完整解压 ZIP 后运行 `Rplayer/bin/Rplayer.exe`。未签名。 |
| **Linux `x86_64` / `ARM64`** | `linux-{x86_64,aarch64}.{deb,tar.gz}` | Ubuntu 24.04 CI 打包，待实机验收 | 安装 `.deb` 或解压后运行 `Rplayer/bin/splayer`（需图形环境与 GStreamer 插件）。 |
| **Android 8+** | `android-{arm64-v8a,x86_64}-test.apk` | CI 打包，待真机验收 | 常见手机选 `arm64-v8a`。从旧测试版迁移请先看[更新说明](#android-更新)。 |
| **iOS 15+（真机 / 模拟器）** | `ios-arm64-unsigned.ipa` / `ios-simulator-arm64.zip` | 本机打包，待真机验收 | 真机 IPA 未签名，需自行配置 Apple 签名与描述文件。 |
| **Web（WASM）** | `web-wasm.zip` | Chromium 156 已验证 | 完整解压并通过 HTTP 静态服务访问（例如 `python3 -m http.server 8080`）。 |

### Android 更新

v0.2.1 和 v0.2.2 的测试包签名不同，无法直接覆盖安装。首次使用固定签名版时，请从官方 Release 手动安装。新版使用 `local.rplayer.android`，可与旧版 `local.rplayer.prototype` 并存。旧版数据留在原应用内，新版需重新登录。请先确认需要保留的数据，再决定是否移除旧版。

之后在「设置 → 关于 → 软件更新」检查更新，下载匹配设备的 APK。应用会核对 SHA-256、包名、签名和版本，安装由 Android 确认。若系统询问安装权限，授权后返回应用再点「安装更新」。文件名保留 `-test.apk` 以兼容已有官网下载链接。

### 当前能力边界（如实说明）

- 流媒体服务器（**Subsonic / Navidrome / Jellyfin**）**暂未实现**。
- 当前版本**不支持在线音频下载**（支持导出当前歌词为 `.lrc`）。
- 原生移动账号登录与同步已接入共享代码路径，但 Android NDK 交叉编译、iOS / Android 真机登录和进程重启恢复仍待验收。
- Android 发布包使用固定签名。桌面更新下载后会核对 GitHub Release 同源的 `SHA256SUMS`，该校验不能替代发布者签名验证。

---

## 默认快捷键速查

应用内快捷键在编辑输入框时自动暂停，可在「**设置 → 快捷键**」中开关：

| 操作 | 快捷键 |
| --- | --- |
| 播放 / 暂停 | `Space` |
| 后退 / 前进 5 秒 | `←` / `→` |
| 上一首 / 下一首 | `Shift + ←` / `Shift + →` |
| 音量 −5% / +5% | `↓` / `↑` |
| 静音 / 恢复声音 | `M` |
| 展开 / 收起播放队列 | `Q` |
| 展开 / 收起全屏播放器 | `F` |
| 关闭最上层面板 / 弹窗 | `Esc` |

桌面端还提供默认关闭的**全局播放快捷键**开关，系统注册冲突时自动回滚。

---

## 从源码构建

需要 **Rust `1.100.0`** 与 **Node.js 24**（用于生成离线合成样本）。首次构建会自动拉取 [`Cargo.toml`](Cargo.toml) 锁定的 Rune 提交：

```sh
git clone https://github.com/2716190547/Rplayer.git
cd Rplayer
node scripts/generate_p0_samples.mjs
cargo +1.100.0 run --locked --release -p splayer
cargo +1.100.0 run --locked --release -p splayer -- fixtures/p0-01/high.wav
cargo +1.100.0 test --locked --release --workspace
```

可将音频参数替换为本地音频文件，同目录同名 `.png` 将作为封面加载。歌词按 `.json`（P0 时间轴）、`.ttml`、`.yrc`、`.qrc`（明文）、`.lrc` 顺序查找，可搭配 `.trans.lrc` 与 `.roma.lrc`。

### macOS 本机打包与多平台发行

```sh
bash scripts/install_macos_app.sh --package-only  # 仅打包至 target/macos/Rplayer.app
bash scripts/install_macos_app.sh                 # 构建、安装并重启 /Applications/Rplayer.app
bash scripts/package_release.sh <平台>            # macos | windows | linux | android | ios | web
```

正式发版前，在 Apple Silicon Mac 上准备 Xcode、已登录的 GitHub CLI 和 jq，更新工作区版本、Android 清单和 `docs/releases/v<版本>.md`，提交并推送到 `main`。以下步骤使用同一提交。前两项构建可以并行，完成后用成功的打包运行编号发布。

Android 发布需先配置[固定签名](packaging/android/SIGNING.md)。正式版和 Beta 共用同一密钥与递增的 `versionCode`。

~~~sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
bash scripts/stage_macos_release.sh  # 本机上传 macOS DMG、ZIP 和 iOS 未签名 IPA、模拟器 ZIP 至草稿
gh workflow run packages.yml --ref main  # 构建 Windows、Linux、Android 和 Web 的 9 个包
gh workflow run prerelease.yml --ref main -f run_id=<运行编号>
~~~

发布工作流核对草稿和 CI 的 SHA256，生成 13 项 `SHA256SUMS` 并发布。正式版同时更新官网，带预发布后缀的版本不更新官网。

安装脚本仅操作 `/Applications/Rplayer.app`，不会覆盖本机已有的 `/Applications/SPlayer.app`。完整构建依赖见 [`.github/workflows/packages.yml`](.github/workflows/packages.yml)，架构迁移规划见 [`docs/specs/rust-rune.md`](docs/specs/rust-rune.md)，品牌规范与自测记录见 [`docs/specs/rplayer-brand.md`](docs/specs/rplayer-brand.md)。

---

## 常见问题（FAQ）

**Rplayer 是什么？**
Rplayer 是一款基于 **Rust + Rune** 构建的开源跨平台音乐播放器（**AGPL-3.0**），演进自 SPlayer-Tauri，界面设计参考自 SPlayer-Next（@imsyy）。

**Rplayer 是 Electron 应用吗？**
不是。Rplayer 通过 Rune 的 GPU 原生后端直接渲染，桌面端不内置 Electron 或 Chromium；Web 端编译为 WebAssembly 独立静态站。

**Rplayer 支持哪些歌词格式？**
支持 `.json`（P0 时间轴）、`.ttml`、`.yrc`、明文 `.qrc` 与 `.lrc`（UTF-8，单个上限 4 MiB），并可配对 `.trans.lrc` 译文与 `.roma.lrc` 音译。

**如何开启 Beta 测试版更新？**
打开「**设置 → 关于**」，开启「**接收 Beta 测试版更新**」。开启后按 SemVer 规则同时检查正式版与预发布版；关闭时仅接收更高正式版（若当前已在测试版，仍会提示升级到更高正式版）。

**安装 Rplayer 会覆盖旧版 SPlayer.app 或其数据吗？**
不会。macOS 安装到 `/Applications/Rplayer.app`（保留 `/Applications/SPlayer.app`），配置与凭据保存在独立的 Rplayer 数据目录，旧版账号迁移为只读操作。

**目前是否支持 Subsonic / Navidrome / Jellyfin？**
暂不支持。流媒体服务器连接与在线音频下载在当前版本中标记为不可用。

---

## 来源与许可

Rplayer 演进自 SPlayer-Tauri，界面与交互设计参考自 [SPlayer-Next](https://github.com/SPlayer-Dev/SPlayer-Next)（@imsyy）。`crates/splayer-native` 复用了原 `src-tauri` 的本地曲库、CUE、标签、扫描、音频代理与音源解析模块；品牌图形（`assets/brand/`、`packaging/`）、共享核心 `splayer-core` 与 Rune 客户端（`apps/splayer/`）为本项目面向全平台架构的重构与重写部分。

- **主要依赖与素材**：[Rune](https://github.com/anomalyco/rune)（MIT）、[roxmltree](https://github.com/RazrFalcon/roxmltree)（MIT / Apache-2.0）、[Lucide](https://github.com/lucide-icons/lucide) 图标集（ISC，提取至 `crates/splayer-ui/src/icons.rs`）与 OpenCC 简繁映射表（`crates/splayer-zh/src/lib.rs`）。
- **沿用项目与致谢**：[SPlayer](https://github.com/SPlayer-Dev/SPlayer)、[UnblockNeteaseMusic](https://github.com/UnblockNeteaseMusic/server)。
- **历史基线（提交 `a484fb2`）曾使用**：[Tauri](https://tauri.app/)、[applemusic-like-lyrics](https://github.com/Steve-xmh/applemusic-like-lyrics) 与 [NeteaseCloudMusicApiEnhanced](https://github.com/neteasecloudmusicapienhanced/api-enhanced)。

本项目基于 **[GNU Affero General Public License v3.0 (AGPL-3.0)](LICENSE)** 开源（自 2026-12-19 起由 Rplayer 持续演进，完整保留原始版权与许可声明）：

- 任何修改或分发必须同样基于 **AGPL-3.0** 并提供完整源代码。
- 必须保留原作者与版权署名，不得移除或篡改原始声明。
- 商业用途须提供源代码及原项目链接；涉及第三方服务时需自行评估法律风险。
- 本软件按「现状」提供，不附带任何担保。

## 免责声明

本项目仅供个人学习与研究使用，禁止用于商业及非法用途。部分功能依赖第三方 API，使用者须自行确保符合相关法律法规及服务协议。
