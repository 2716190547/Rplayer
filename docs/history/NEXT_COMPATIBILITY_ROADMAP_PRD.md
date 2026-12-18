# 📋 SPlayer-Tauri 完美对齐 Next 版本功能规划与任务 PRD

> **文档版本**：v1.0.0  
> **编写日期**：2026-09-04  
> **对比基准**：SPlayer-Next v1.1.0（Electron 32 + Node C++ 原生扩展）  
> **目标架构**：SPlayer-Tauri 2.0+（Tauri 2 + Rust + Vue 3 + UNM-Rust 引擎）  
> **核心宗旨**：**100% 补全 Next 版本全部高级特性，同时坚守 6.5MB 极简体积、<80MB 极致内存与毫秒级启动的超强性能壁垒。**

---

## 目录
1. [执行摘要与定位](#1-执行摘要与定位)
2. [全维度技术架构对比与现状审计](#2-全维度技术架构对比与现状审计)
3. [功能差距全景矩阵与优先级划分](#3-功能差距全景矩阵与优先级划分)
4. [分阶段迭代实施路线图 (Roadmap)](#4-分阶段迭代实施路线图-roadmap)
   - [Phase 1: Windows 原生深度融合与多窗口系统 (P0)](#phase-1-windows-原生深度融合与多窗口系统-p0)
   - [Phase 2: 极致声学引擎与本地音乐数据库 (P1)](#phase-2-极致声学引擎与本地音乐数据库-p1)
   - [Phase 3: 全能下载管理、云盘与流媒体扩展 (P2)](#phase-3-全能下载管理云盘与流媒体扩展-p2)
   - [Phase 4: AI 协同生态、MCP 协议与歌词动力学 (P3)](#phase-4-ai-协同生态mcp-协议与歌词动力学-p3)
5. [技术方案与 Rust Crate 选型指南](#5-技术方案与-rust-crate-选型指南)
6. [质量保障、性能红线与验收标准](#6-质量保障性能红线与验收标准)
7. [版本发布与 Git 同步规范](#7-版本发布与-git-同步规范)
8. [专项缺陷排查与体验加固记录 (Bug & Enhancement Tracker)](#8-专项缺陷排查与体验加固记录-bug--enhancement-tracker)

---

## 1. 执行摘要与定位

### 1.1 背景
SPlayer-Next 是一款现代化的开源音乐播放器，拥有优雅的拟态视觉、流体动效、Apple Music 级流动歌词与丰富的系统整合特性。然而，其基于传统 Electron 架构，带来了：
* **包体臃肿**：安装包约 225 MB，解包后接近 500 MB；
* **内存占用高**：常驻运行时占用 250 MB ~ 450 MB 内存；
* **环境依赖重**：依赖 6 个预编译 Node C++ 动态链接库（`.node`），升级与跨平台维护成本高。

**SPlayer-Tauri** 采用 **Tauri 2 + Rust + WebView2** 全面重构，目前已实现：
* ✅ 安装包体积仅 **6.58 MB**（缩减 97%）；
* ✅ 运行时内存稳定在 **40 MB ~ 80 MB**（降低 80%）；
* ✅ 毫秒级秒开（< 0.5 秒）；
* ✅ 纯净无 DevTools 启动与 F12 自由切换；
* ✅ **Rust 原生 UNM 音源解锁引擎**：波点 320k 原版全曲 CDN、毫秒级 Range 探针，彻底治愈 45 秒截断与假音源；
* ✅ 日落熔岩暖橙专属品牌视觉与全尺寸 Windows ICO；
* ✅ 原生系统托盘常驻与后台唤醒。

### 1.2 本 PRD 核心目标
全面审计 SPlayer-Next v1.1.0 的底层实现（解构其 `out/main`、`out/renderer`、`native/` 原生模块），**层层检查缺失与打桩的功能**，制定详细的开发排期与技术选型方案，指导 SPlayer-Tauri 在后续迭代中分批次实现 100% 对齐。

---

## 2. 全维度技术架构对比与现状审计

经过对 `SPlayer-Next v1.1.0` 内部 220 个 IPC 接口、数据表结构、原生模块与 `splayer-tauri` 代码库的层层审计，双方架构现状对比如下：

| 架构层级 | SPlayer-Next v1.1.0 (Electron) | SPlayer-Tauri 现状 | 差距与对齐目标 |
| :--- | :--- | :--- | :--- |
| **运行时与架构** | Electron 32 + Node 20 + 6 个 `.node` C++ 扩展 (18MB asar) | Tauri 2.0 + Rust + 系统 WebView2 | **Tauri 胜出**。Tauri 具备压倒性体积与性能优势，后续保持无 Node 依赖的纯 Rust 方案。 |
| **音源解锁引擎** | Node 脚本解析，易被酷我/网易云防盗链超时拦截 | Rust 异步并发网络 + 毫秒级 Range 探针 + 波点 320k 原版 CDN + 完整性质检 | **Tauri 胜出**。已彻底解决 45 秒试听截断与假音源问题。 |
| **系统托盘** | Electron Tray，支持右键菜单与切歌 | Tauri 原生 TrayIconBuilder，支持后台常驻与单双击置顶 | **已齐平**。下一步需丰富托盘切歌、播放/暂停、喜欢等快捷菜单项。 |
| **桌面歌词窗口** | 独立穿透置顶窗口，支持鼠标穿透、锁定解锁、逐字动画 | `tauri.conf.json` 已配置窗口，前端路由就绪，但跨窗口事件与鼠标穿透未闭环 | **部分缺失**。需在 Rust 端实现跨窗口 `nowPlaying` 状态广播与 Win32 鼠标穿透 API。 |
| **灵动岛悬浮窗** | 独立置顶胶囊窗口，支持波形律动、切歌、展开收起形态 | 未在 Tauri 中注册该窗口与控制逻辑 | **缺失**。需新增 `dynamic-island` 窗口并对接布局与缩放协议。 |
| **任务栏歌词** | 基于 `taskbar-lyric.node` Hook Windows Shell Taskbar 嵌入 | 桥接层仅保留空接口桩 | **缺失**。需编写基于 Win32 API 的任务栏窗口吸附与自适应渲染。 |
| **任务栏缩略图控制** | 基于 `taskbar-thumbnail.node`，鼠标悬停任务栏图标显示播放/暂停/切歌 | 未实现 Windows `ITaskbarList3::ThumbBarAddButtons` | **缺失**。需通过 Rust 原生 Win32 COM 调用注册 Thumbar 按钮。 |
| **SMTC 系统媒体控制** | 基于 `media-ctrl.node`，对接 Win10/11 硬件媒体按键与音量 HUD 浮层 | 未对接系统媒体按键与系统音量浮层 | **缺失**。需接入 Rust `souvlaki` 或 WinRT SMTC 原生接口。 |
| **本地音乐库** | `better-sqlite3` 数据库存储，支持文件夹扫描、CUE分轨、ID3 标签修改 | 前端 UI 就绪，但桥接层 `library` 为 Mock 空桩，无 SQLite | **重点缺失**。需在 Rust 端引入 `rusqlite` + `lofty` 实现高速扫描与标签编辑。 |
| **下载管理器** | 完整任务队列、多音质下载、自动嵌入专辑封面与 ID3 标签、生成 LRC | 前端路由就绪，底层 `download` 接口为 Mock 空桩 | **重点缺失**。需基于 Tokio 实现多线程并发下载、进度流式通知与标签持久化。 |
| **专业声学引擎** | `audio-engine.node` 原生实现 10段EQ、响度均衡(EBU R128)、WASAPI设备切换 | WebAudio 基础播放，EQ 与设备切换接口为 Mock 空桩 | **缺失**。需在 WebAudio 层补齐 BiquadFilterNode 10段EQ与淡入淡出，或 Rust 原生音频流。 |
| **AI 协同与 MCP 服务** | 内置 MCP (Model Context Protocol) 服务，可对接 Claude/Cursor/Gemini 等 | 前端保留配置界面，后端无 MCP 服务 | **特色功能缺失**。需在 Rust 端启动轻量 HTTP/WebSocket 服务支持 MCP JSON-RPC。 |
| **流媒体与第三方** | 支持 Subsonic/Navidrome 自建流媒体服务器、Last.fm Scrobble 打卡 | 前端保留路由与页面，后端未发实际网络请求 | **次要缺失**。需打通 Subsonic API 客户端与 Last.fm OAuth。 |

---

## 3. 功能差距全景矩阵与优先级划分

为科学推进迭代，我们将所有待补全功能划分为 4 个优先级梯队：

| 模块名称 | 核心功能点 | Next 实现机制 | Tauri 目标方案 | 难易度 | 优先级 |
| :--- | :--- | :--- | :--- | :---: | :---: |
| **桌面歌词 (Desktop Lyric)** | 独立半透明置顶窗口、鼠标穿透锁定/解锁、单双行显示、逐字动画、跨窗口状态同步 | 独立 BrowserWindow + `setIgnoreMouseEvents` + IPC | Tauri WebviewWindow + Win32 `WS_EX_TRANSPARENT` + Tauri Event 状态广播 | 中 | **P0** |
| **系统媒体控制 (SMTC)** | 键盘多媒体键（播放/暂停/上一曲/下一曲）、Win10/11 任务栏/音量浮层显示曲名与封面 | `media-ctrl.node` (WinRT SMTC) | Rust `souvlaki` crate 或 `windows::Media::SystemMediaTransportControls` | 中 | **P0** |
| **任务栏缩略图按钮 (Thumbar)** | 悬浮任务栏图标展示缩略图控制器（播放/暂停/切歌/喜欢） | `taskbar-thumbnail.node` | Rust 调用 Win32 `ITaskbarList3` 注册 ThumbBarButtons | 中 | **P0** |
| **全局快捷键 (Global Hotkeys)** | 最小化或后台常驻时全局热键切歌、调音量、呼出歌词、按键冲突检测 | Electron `globalShortcut` | Tauri 原生 global-shortcut 插件或 Rust `rdev` | 低 | **P0** |
| **灵动岛悬浮窗 (Dynamic Island)** | 屏幕上方居中胶囊浮窗、展开/收起动效、歌曲信息、波形律动 | 独立浮窗 + CSS 拖拽 + IPC | Tauri 独立 WebviewWindow + 透明毛玻璃 | 中 | **P1** |
| **10段图形均衡器与音频音效** | 31Hz~16kHz 10段频段增益调节、预设方案、前级增益 (Preamp)、音频淡入淡出 (Crossfade) | `audio-engine.node` | Web Audio API (`BiquadFilterNode` 链式拓扑) 或 Rust 原生 DSP | 中 | **P1** |
| **本地音乐库与 SQLite 引擎** | 本地目录递归扫描、SQLite 数据库建表管理、CUE 分轨无损切分、元数据提取 | `better-sqlite3` + `music-metadata` | Rust `rusqlite` + `lofty` 音频标签库，性能提升 3~5 倍 | 中高 | **P1** |
| **本地标签编辑器 (Tag Editor)** | 歌曲名、歌手、唱片集、音轨号、内嵌专辑封面读取与编辑回写 | `music-metadata` + Node fs | Rust `lofty` / `id3` crate 直接读写音频文件元数据 | 中 | **P1** |
| **音频输出设备切换与守护** | 枚举扬声器/耳机输出设备、热切换、拔出耳机自动暂停 | `audio-engine.node` | Web Audio `setSinkId` + `navigator.mediaDevices.enumerateDevices` | 低 | **P1** |
| **离线下载管理队列** | 批量多并发下载、多音质选择、下载进度通知、自动注入 ID3 标签与保存 LRC | Node stream + pipeline + ID3注入 | Rust Tokio 异步并发下载 + `lofty` 标签写入 + 本地目录管理 | 中 | **P2** |
| **网易云音乐个人云盘** | 选择本地歌曲上传至网易云个人云盘，支持上传进度追踪 | 网易云云盘专属加密 API | 桥接网易云 API 实现分块上传协议 | 中 | **P2** |
| **自建流媒体客户端 (Subsonic)** | 兼容 Navidrome / Subsonic / Jellyfin，实现账号管理、歌单与音频串流 | Subsonic REST 协议对接 | 在桥接层封装 Subsonic 标准 API 客户端 | 中 | **P2** |
| **任务栏嵌入式歌词 (Taskbar Lyric)** | 嵌入 Windows 任务栏通知区旁边，随任务栏自适应宽度与亮暗配色 | `taskbar-lyric.node` (Shell Hook) | Win32 API 寻找 `Shell_TrayWnd` 句柄并创建嵌入式浮层 | 高 | **P2** |
| **Last.fm 听歌记录打卡** | 歌曲播放进度同步、自动 Scrobble、喜爱状态同步 | Last.fm 官方 API + OAuth | 标准 HTTPS API 对接 | 低 | **P2** |
| **AI 协同与 MCP 服务** | 本地 14558 端口启动 MCP 服务，暴露工具给 Claude Code / Cursor / Gemini，一键注入配置 | `@modelcontextprotocol/sdk` + Hono | Rust `axum` 轻量 HTTP/SSE 服务，实现标准 MCP JSON-RPC 2.0 | 中高 | **P3** |
| **TTML 歌词库与简繁转换** | 检索 AMLL 在线 TTML 数据库、本地歌词库映射、OpenCC 简繁体字转换 | `opencc.node` + 外部 TTML 服务 | Rust `opencc-rs` crate + TTML 解析适配器 | 中 | **P3** |
| **听歌识曲 (Audio Fingerprinting)** | 录制系统声卡声音，提取 PCM 频谱特征并在线匹配歌曲信息 | `audio-capture.node` + ACRCloud | WASAPI Loopback 录音 + ACRCloud / 接口对接 | 高 | **P3** |
| **外部插件沙箱与插件市场** | 动态加载第三方 JavaScript 音源/歌词/封面插件 | Node VM 沙箱 | Boa / QuickJS 嵌入式轻量引擎或 Web Worker 插件隔离 | 高 | **P3** |

---

## 4. 分阶段迭代实施路线图 (Roadmap)

### Phase 1: Windows 原生深度融合与多窗口系统 (P0 极高优先级)
> **工期预估**：3 ~ 5 个工作日  
> **核心目标**：实现 Windows 平台最佳原生融合体验，解决用户在后台听歌、办公时切歌与看词的强痛点。

#### 1. 桌面歌词 (Desktop Lyric) 独立悬浮窗
* **窗口规格**：宽 800px、高 120px、透明无边框、置顶（`alwaysOnTop: true`）、不在任务栏显示图标（`skipTaskbar: true`）；
* **鼠标穿透与锁定**：
  * 未锁定时：鼠标悬浮展示控制底板（拖拽手柄、关闭、锁定、字号缩放）；
  * 锁定后：调用 Tauri / Win32 `set_ignore_cursor_events(true)`，实现完全鼠标穿透，不影响用户在歌词下方的文档、游戏点击；
* **跨窗口数据同步**：
  * 主窗口在播放、切歌、时间轴推进时，通过 Tauri 原生事件系统（`app_handle.emit("now-playing-update", payload)`）广播当前曲目、逐字歌词结构（YRC/LRC）、播放进度；
  * 桌面歌词前端通过 `listen("now-playing-update")` 实现零延迟平滑渲染。

#### 2. Windows 系统媒体传输控制 (SMTC)
* **功能描述**：按键盘上的多媒体按键（播放/暂停、上一曲、下一曲、静音）能无延迟响应，Windows 10/11 屏幕左上角/右下角弹出系统音量条时显示当前专辑封面与歌曲名；
* **技术方案**：使用成熟轻量的 Rust `souvlaki` crate，监听 Windows SMTC 系统事件并双向同步状态。

#### 3. 任务栏缩略图悬浮控件 (Windows Thumbar Buttons)
* **功能描述**：鼠标悬停在任务栏 SPlayer 图标上时，缩略图预览下方呈现 4 个交互按钮：`上一首`、`播放/暂停`、`下一首`、`添加到喜欢`；
* **技术方案**：通过 Win32 `ITaskbarList3` 接口，在窗口句柄上注入 `ThumbBarAddButtons` 与按钮点击消息处理。

#### 4. 全局快捷键与后台热键拦截
* **功能描述**：即使窗口最小化或完全退至托盘后台，用户按下自定义快捷键（如 `Ctrl + Alt + Left/Right` 切歌、`Ctrl + Alt + Space` 播放暂停、`Ctrl + Alt + L` 切换桌面歌词）依然即时生效；
* **冲突检测**：支持探测按键是否已被其他软件占用并友好提示。

---

### Phase 2: 极致声学引擎与本地音乐数据库 (P1 高优先级)
> **工期预估**：5 ~ 7 个工作日  
> **核心目标**：彻底打通本地音乐播放与专业声学控制，摆脱对流媒体的单一依赖。

#### 1. 10 段专业图形均衡器 (10-band Equalizer) 与 DSP 音效
* **频段分布**：31Hz、62Hz、125Hz、250Hz、500Hz、1kHz、2kHz、4kHz、8kHz、16kHz（范围 -12dB ~ +12dB）；
* **前级增益 (Preamp Gain)**：支持整体增益补偿，防止频段过载破音；
* **内置预设方案**：流行、摇滚、低音轰炸、清亮人声、古典、电子、爵士、轻柔、纯净；
* **音频淡入淡出 (Crossfade)**：歌曲切换与暂停/继续时提供 200ms ~ 1000ms 自定义平滑淡入淡出，彻底消除爆音；
* **技术方案**：在 WebAudio 桥接层构建 `BiquadFilterNode` 串联滤波网络，零延迟直通输出。

#### 2. 真实 FFT 音频频谱数据流
* **功能描述**：接入真实的 `AnalyserNode` 频域数据（`getByteFrequencyData`），让播放界面的音浪频谱与流体动效随音乐鼓点真实跳动，告别数学随机伪动效。

#### 3. 音频输出设备枚举、热切换与拔出守护
* **功能描述**：支持在设置中选择音频输出设备（如 USB 声卡、蓝牙耳机、内置扬声器）；监听设备插拔事件，在蓝牙/耳机拔出时自动暂停播放，杜绝外放尴尬。

#### 4. 基于 SQLite 的本地音乐库扫描与持久化 (Local Library)
* **数据库建表**：在用户应用数据目录创建 `splayer.db`，严格对齐 Next 的核心表结构（`tracks`, `playlists`, `playlist_tracks`, `play_history`, `song_cache`）；
* **高性能多线程扫描**：使用 Rust `rayon` + `walkdir` + `lofty` 库并发扫描用户指定目录，每秒可解析上万首歌曲标签与内嵌封面，比 Electron 快 3 ~ 5 倍；
* **CUE 镜像分轨**：解析 `.cue` 索引文件，自动将单一整轨 FLAC/APE 切分为多个独立音轨收录入库。

#### 5. 歌曲标签编辑器 (Tag Editor)
* **功能描述**：用户在本地音乐列表中右键点击“编辑信息”，支持修改标题、艺术家、专辑名、音轨号，并将修改持久化回写至本地 MP3/FLAC 文件本身。

---

### Phase 3: 全能下载管理、云盘与流媒体扩展 (P2 中优先级)
> **工期预估**：5 ~ 6 个工作日  
> **核心目标**：提供完整的离线管理能力与私有云生态连接。

#### 1. 全功能批量下载管理队列
* **多音质选择**：支持标准 (128kbps)、极高 (320kbps)、无损 (FLAC 16bit)、Hi-Res (FLAC 24bit)；
* **并发控制与断点重试**：基于 Tokio 实现后台下载队列，支持暂停、重试、删除与清空已完成；
* **智能文件整理**：支持自定义保存路径与命名模板（如 `{Artist} - {Title}.{ext}`）；
* **全自动元数据注入**：歌曲下载完毕后，自动调取 UNM 匹配到的元数据与高清封面，利用 Rust `lofty` 回写进音频标签，并自动同步下载 `.lrc` 歌词文件。

#### 2. 网易云音乐个人云盘上传
* **功能描述**：用户可选择本地音乐文件，直接一键上传至个人的网易云音乐云盘，并在前端实时显示上传进度与剩余容量。

#### 3. 自建流媒体服务器 (Subsonic / Navidrome)
* **功能描述**：在“流媒体”页面支持添加私有 Navidrome / Subsonic / Jellyfin 音乐服务器，输入地址、用户名与 Token，实现私有曲库拉取、分类浏览与直接串流播放。

#### 4. Windows 任务栏嵌入式歌词 (Taskbar Lyric)
* **功能描述**：深度适配 Windows 10/11 任务栏，将滚动歌词嵌入到任务栏托盘图标左侧，支持自动感应任务栏主题色（浅色/深色模式）。

---

### Phase 4: AI 协同生态、MCP 协议与歌词动力学 (P3 进阶特性)
> **工期预估**：4 ~ 5 个工作日  
> **核心目标**：引入 AI 时代最前沿的互操作协议与更极致的歌词视效。

#### 1. Rust 原生轻量级 MCP (Model Context Protocol) 架构
* **运行机制**：在本地 `14558` 端口启动极轻量级的 HTTP/SSE 服务，遵循 Anthropic MCP 标准规范；
* **暴露核心工具 (Tools)**：
  * `get_playback_status`：获取播放进度、时长、音量、播放模式；
  * `get_now_playing`：获取当前曲目详细元数据与封面；
  * `play`, `pause`, `stop`, `next_track`, `previous_track`：基础播放控制；
  * `seek`：精准跳转毫秒时间轴；
  * `set_volume`：调整音量；
  * `search_music`：跨平台搜索音乐并可一键加入播放列表；
* **一键配置文件注入**：自动检测本地已安装的 AI 工具（Claude Code、Cursor、Gemini CLI、Antigravity、OpenCode 等），支持一键将 SPlayer MCP 服务注册到其配置文件中，实现“边写代码边用 AI 换歌”。

#### 2. TTML 在线数据库与 OpenCC 简繁转换
* **AMLL 在线数据库**：接入 AMLL 社区维护的高品质 TTML 逐字滚动歌词库，优先匹配录制级逐字动效；
* **OpenCC 简繁转换**：在 Rust 端引入 `opencc-rs`，支持歌词与歌名在简体中文、繁体中文（台湾/香港）之间实时转换，无网络依赖，转换耗时 < 1ms。

#### 3. 听歌识曲 (Audio Fingerprinting)
* **功能描述**：利用 WASAPI Loopback 抓取电脑声卡正在发出的声音片段（或麦克风声音），通过音频指纹算法匹配正在播放的未知背景音乐。

---

## 5. 技术方案与 Rust Crate 选型指南

为确保在快速实现功能的同时保持代码极简、内存不膨胀，推荐的 Rust 第三方生态与系统 API 选型清单如下：

| 功能需求 | 推荐 Rust Crate / 系统 API | 选型理由与优势 |
| :--- | :--- | :--- |
| **系统媒体控制 (SMTC)** | `souvlaki = "0.7"` | 跨平台轻量封装，原生支持 Windows SMTC、macOS MPRIS 与 Linux，无重型依赖。 |
| **本地数据库** | `rusqlite = { version = "0.31", features = ["bundled"] }` | 静态编译 SQLite 引擎，零外部 DLL 依赖，执行速度与内存消耗大幅优于 `better-sqlite3`。 |
| **音频元数据读写** | `lofty = "0.21"` | 目前 Rust 生态中最全面、性能最高的音频元数据库，支持 MP3、FLAC、OGG、M4A、WAV 等所有主流格式标签与封面读写。 |
| **Windows 底层 API** | `windows = { version = "0.58", features = ["Win32_UI_Shell", "Win32_Graphics_Dwm"] }` | 微软官方 Rust 绑定，精准调用 `ITaskbarList3`、窗口穿透、Shell 句柄，安全零开销。 |
| **简繁汉字转换** | `opencc-rs = "0.5"` | 纯 Rust 绑定，内置词库，轻量无冗余依赖。 |
| **异步并发下载** | `tokio = { version = "1", features = ["full"] }` + `reqwest` | 已内置于项目，配合 `tokio::fs` 实现流式边下边存与进度实时反馈。 |
| **轻量 MCP HTTP 服务** | `axum = "0.7"` 或 `tiny_http` | 编译后体积仅增加几百 KB，内存占用 < 2MB，轻松支撑 JSON-RPC 2.0 与 SSE 长连接。 |
| **音频频谱与 EQ** | Web Audio API 原生拓扑节点 (`BiquadFilterNode`) | 无需引入复杂重型 C++ 动态库，直接利用底层浏览器硬件加速，零 CPU 额外损耗。 |

---

## 6. 质量保障、性能红线与验收标准

在补齐上述所有功能的过程中，必须严格遵守以下**性能红线**与**质量准则**：

### 6.1 性能红线指标
1. **安装程序体积**：编译后的最终 NSIS 安装包必须控制在 **< 15 MB**（相较原版 225MB 仍有 93% 以上缩减）；
2. **常驻内存占用**：在加载 10,000 首本地歌曲且开启桌面歌词的情况下，常驻内存必须 **< 90 MB**；
3. **启动耗时**：冷启动至首屏呈现时间必须 **< 600 ms**；
4. **CPU 占用率**：后台常驻播放且桌面歌词逐字滚动时，CPU 占用率必须 **< 2.5%**；
5. **音源解锁质量**：全网主流歌曲（含 VIP 歌曲）解锁成功率保持在 **≥ 98%**，严禁出现 45 秒试听截断与假音源。

### 6.2 测试与验收标准
* **多窗口稳定性**：桌面歌词在双屏、4K 高分屏缩放（100%、125%、150%、200%）下无模糊与位置偏移，穿透锁定后点击底层应用零卡顿；
* **开机自启稳健性**：新版本安装或便携版目录变更后，自动寻址机制能智能识别最新路径，自启记录正常写入；
* **异常降级与断网容错**：在完全离线环境下，本地音乐、已缓存歌曲、SQLite 历史记录可秒级正常浏览播放，不发生未捕获异常。

---

## 7. 版本发布与 Git 同步规范

1. **分支管理**：
   - 生产主分支：`main`
   - 功能开发分支：`feature/phase1-multilingual-desktoplyric`、`feature/phase2-local-library` 等；
2. **提交信息规范**：
   - 采用标准 Angular Commit 规范：`feat:`、`fix:`、`docs:`、`perf:`、`refactor:`；
3. **远端同步铁律**：
   - 每个阶段开发与测试验证完成后，必须执行：
     ```bash
     git add .
     git commit -m "feat: [阶段名称] 达成说明"
     git push origin main
     ```
   - 保持 Gitee 远端仓库（`https://gitee.com/zeng_sc/splayer-tauri.git`）永远处于最新可交付状态。

---

## 8. 专项缺陷排查与体验加固记录 (Bug & Enhancement Tracker)

### 8.1 窗口最大化后点击无法还原缩小 (P0 阻塞级缺陷)
* **关联 Issue**：[Gitee Issue #IKE0X9](https://gitee.com/zeng_sc/splayer-tauri/issues/IKE0X9)
* **问题表现**：用户点击自定义标题栏「最大化」后，窗口铺满屏幕，但再次点击「最大化/还原」按钮无法缩小，无任何点击响应。
* **根因定位**：
  * 位于 `src-tauri/src/lib.rs:124` 的 `window_toggle_maximize` 指令：
    ```rust
    if let Ok(is_max) = window.is_maximized() {
        if is_max {
            let _ = window.unminimize(); // ❌ 笔误将 unmaximize 误写为 unminimize
        } else {
            let _ = window.maximize();
        }
    }
    ```
  * 当 `is_max == true` 时误调 `window.unminimize()`，因窗口未处于最小化状态，操作被操作系统直接忽略。
* **修复方案**：
  * 将 `let _ = window.unminimize();` 修正为 `let _ = window.unmaximize();`。
* **验收标准**：
  * 单击最大化窗口全屏展开，再次单击顺畅还原为居中矩形窗口。

### 8.2 部分 VIP 歌曲全网解灰与音源健壮性保障 (P0 核心体验)
* **关联 Issue**：[Gitee Issue #IKE79J](https://gitee.com/zeng_sc/splayer-tauri/issues/IKE79J) (前序追踪: [#IKE0XB](https://gitee.com/zeng_sc/splayer-tauri/issues/IKE0XB))
* **典型案例**：曲肖冰《天亮以前说再见》（Song ID: 1336789644，网易云 VIP 专享，时长 252 秒）。
* **问题表现**：客户端提示 VIP 专享受限或无版权，换源轮询后无法获取可播放音频流直接跳歌。
* **根因排查**：
  1. **NCM 镜像通道不稳定与 Mixed Content 风险**：
     - 镜像源（如 `api.byfuns.top`）偶发 504 Gateway Timeout，且其返回直链为 `http://m701.music.126.net/...`（非 HTTPS）；
     - 在 Tauri 2 生产环境 WebView2（`https://tauri.localhost`）下，未经过本地反代直接注入 `<audio>` 标签会被浏览器 Mixed Content 策略拦截。
  2. **第三方公共 Meting 端点缺失鉴权**：
     - 公共端点（如 `api.injahow.cn`、`api.baka.plus`）无 VIP Cookie，仅返回 480KB 试听截断片段，被 `verify_audio_url` 严格质检正确拦截。
  3. **酷我/波点源版权语音拦截**：
     - 针对部分高热度版权歌曲返回拦截语音（`588957081.mp3`），触发黑名单过滤后候选链耗尽。
  4. **Bilibili DASH 候选流反代适配**：
     - B 站搜索结果中虽命中无损音频流，但上游 `.m4s` 裸流若未通过本地反代转换 MIME / Header 或超时设置过紧，会导致前端解码失败。
* **技术改进路线**：
  1. **直链安全转换与流代理**：对 NCM 镜像返回的 `http://` 纯直链统一自动重写为 `https://`，或接入本地流式反代管道 `proxy::get_proxy_url`。
  2. **并发探针超时放宽**：单点竞速探测超时由 2000ms 放宽至 3500ms，提升高延迟网络下的首包成功率。
  3. **增强降级兜底链路**：完善 B 站 DASH 音轨在本地代理中的 Range 分片响应与快进快退 Seek 支持；增加酷狗/咪咕直连兜底。
* **验收标准**：
  * 无需登录 VIP 账号即可顺畅播放《天亮以前说再见》完整 4 分 12 秒高保真音频，支持拖拽时间轴 Seek。

### 8.3 全局快捷键系统接入缺失 (P0 核心控制能力)
* **关联 Issue**：[Gitee Issue #IKE79K](https://gitee.com/zeng_sc/splayer-tauri/issues/IKE79K)
* **问题表现**：在设置中开启并配置全局快捷键后，窗口在失去焦点、最小化或后台常驻时按键完全无响应。
* **根因定位**：
  1. `src-tauri/Cargo.toml` 尚未引入官方 `tauri-plugin-global-shortcut` 插件依赖，Rust 运行时未挂载并监听 OS 全局按键；
  2. 前端 `src/bridge/index.ts` 中的 `window.api.hotkey`（`getAll`、`onTrigger`、`set` 等）均为静态返回对象的空桩 Mock，事件未打通。
* **技术改进路线**：
  1. 在 `Cargo.toml` 中引入 `tauri-plugin-global-shortcut = "2.0"` 并在 `lib.rs` 中初始化；
  2. 暴露 `hotkey_register`、`hotkey_unregister` 等 Tauri 指令，并将底层触发事件通过 `app.emit("hotkey:trigger", id)` 广播给前端；
  3. 在 `src/bridge/index.ts` 中打通 `onTrigger` 监听并分发给快捷键管理器。
* **验收标准**：
  * 窗口处于最小化或后台播放时，按全局快捷键可即时控制播放/暂停、上一首、下一首、调节音量及呼出桌面歌词。

### 8.4 底部悬浮 Dock 栏颜色与页面色差重构 (P1 视觉一致性)
* **关联 Issue**：[Gitee Issue #IKE79L](https://gitee.com/zeng_sc/splayer-tauri/issues/IKE79L)
* **问题表现**：浮动模式（`floating` 布局）下的底部 Dock 胶囊播放栏与页面主体容器、卡片底色存在色调断层和突兀感，缺乏视觉一体化。
* **根因排查**：
  1. `MainLayout.vue` 中的 Dock 样式硬编码引用了 `glass-panel`，附带 `/80` 复合半透明及 `backdrop-saturate-150` 饱和度滤镜，在悬浮经过不同内容时背景折射失真；
  2. `src/styles/global.css` 中针对 `footer` 单独覆盖了 `0.7` 透明度，与页面其他面板脱节；
  3. 缺乏语义化的全局 CSS 变量（如 `--s-dock-bg`、`--s-dock-border`），无法与纯色、封面自适应主题实现柔和的全局着色联动。
* **技术改进路线**：
  1. 在 `:root` 与全局样式表中规范统一抽象 `--s-dock-bg`、`--s-dock-border`、`--s-dock-shadow` 等变量；
  2. 重构 `playerBarInnerClass`，解耦局部硬编码滤镜，改用受控于全局主题的语义类或 CSS 变量；
  3. 确保在浅色、深色、背景图及专辑封面自适应模式下，Dock 栏皆与页面背景保持平滑自然的色彩过渡。
### 8.5 macOS 原生系统级深度整合 (P0 体验与人机规范)
* **问题表现**：macOS 下窗口丢失原生大圆角产生生硬黑边、缩小至托盘时 Dock 图标未能隐去、托盘图标为彩色图标与 macOS 菜单栏不匹配、歌曲列表封面无法显示。
* **技术改进路线**：
  1. **原生无边框圆角修复**：窗口启用透明通道，在 `MainLayout.vue` 中注入 `rounded-xl` 与 `overflow-hidden`，消除黑边；
  2. **列表封面图片直通**：在 `SImg.vue` 补齐协议清洗与 `convertFileSrc` 转换，添加懒加载与异步解码；
  3. **Dock 智能隐藏与呼出**：在 Rust 端使用 `objc2-app-kit`，隐藏至托盘时切换为 `ActivationPolicy::Accessory` 并隐藏 Dock 栏，唤醒时切回 `ActivationPolicy::Regular`；
  4. **单色模板托盘图标**：遵循 Apple HIG 规范制作高精度单色图标，调用 `set_icon_as_template(true)` 实现系统深浅色菜单栏自适应反色。
* **验收标准**：
  * macOS 下窗口视效与系统原生应用完全一致，缩入托盘完全隐藏 Dock，单色图标完美融入菜单栏。

### 8.6 WebKit 运行时极致内存治理与自适应零渲染托盘休眠 (P0 核心性能攻坚)
* **问题表现**：macOS 活动监视器中常驻两个 `tauri://localhost` 进程（主进程 122MB + 桌面歌词 17.2MB），缩入托盘后渲染树与已解码图片位图长期驻留内存。
* **技术改进路线**：
  1. **按需动态窗口创建**：从 `tauri.conf.json` 中剔除 `desktop-lyric` 静态窗口，重构为按需动态唤起（`window_toggle_desktop_lyric`），常驻状态直接消除 17.2 MB 的第 2 个 WebContent 进程；
  2. **组件异步解耦与路由级代码分割**：将 `SettingsDialog`、`FullPlayer`、`MusicCommentsDialog`、`UpdateDialog` 等重型弹窗转为 `defineAsyncComponent` + `v-if` 条件挂载，主包 JS 直降 80.8%（625 kB -> 120 kB）；
  3. **自适应两级托盘休眠机制**：
     - 阶段 1（0 秒）：缩入托盘立即停止所有全局 RAF 循环与音频频谱 FFT 计算；
     - 阶段 2（15 秒）：驻留超 15 秒自动卸载视效 DOM 树与所有的 `<img>` 标签，WebKit 回收数十兆未压缩 RGBA 解码位图，音频流与切歌调度在后台不受任何影响持续运行；唤醒时毫秒级无缝恢复；
  4. **封面缩略图规格收敛**：列表封面默认规格由 `300x300` 优化为 `180x180`，立省 64%~72% 未压缩位图缓存。
* **验收标准**：
  * 常驻 WebKit 进程由 2 个精简为 1 个，托盘深度休眠下内存大幅降低，唤起恢复 0 感知。

---

*（本文档由架构团队深入比对 SPlayer-Next 原版工程与 SPlayer-Tauri 源码后联合输出，即日起作为后续迭代开发与验收的标准依据。）*