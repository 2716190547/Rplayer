# SPlayer 的 Rust + Rune 全平台迁移规划

**状态**　2026-12-19 已接入 macOS 和 Web 原型、iOS 编译验证与部分共享播放规则。下文保留最初规划和基线，实际进度与阻塞项见[阶段任务表](rust-rune-tasks.md)。

**首个里程碑**　在本机 macOS 上，用现有 Rust 1.100.0 和 Xcode 跑通一首本地歌曲的播放、暂停、拖动和逐字歌词。随后让同一套界面和播放逻辑在 Windows、Linux、iOS、Android、Web 上运行相同样例。每个平台单独验收，原有 Tauri 和 Vue Web 客户端继续可用。

## 1. 要解决的问题

SPlayer 已有 Rust 曲库、标签和音源服务。播放决策、队列、缓存、歌词时间轴仍主要在 TypeScript 中，
音频通过 `HTMLAudioElement` 播放。若只迁移界面，原生端会丢失切歌竞态处理、弱网恢复和已有数据。
若一次移除旧版，又很难判断问题来自业务重写、音频后端还是平台生命周期。

目标是让同一套播放规则和 Rune 组件服务六个目标平台。不同设备保留适合自己的导航、系统控制和存储方式。
验收依据是用户操作和数据能否保持一致，代码共享率和性能提升均以实测为准。

### 用户场景

1. 听众打开应用后能恢复队列、当前曲目、位置和设置，冷启动保持暂停。
2. 快速切歌、拖动进度或换源后，只播放最后选择的曲目，歌词和进度跟随实际声音。
3. 本地用户能扫描、搜索、播放 CUE 分轨，已有歌曲 ID、收藏关联及标签不因迁移而变化。
4. 网络中断时可播放已缓存音频，封面和歌词可用，恢复网络后不会重复跳曲或重复下载。
5. 桌面用户能通过托盘、快捷键和歌词浮窗操作同一队列，隐藏窗口后音乐继续，视觉刷新停止。
6. 手机用户锁屏后可切歌，来电、耳机拔出或蓝牙切换后播放状态符合系统策略。
7. Web 用户可以在浏览器允许的交互后播放，保留旧站点同源离线数据。浏览器能力不足时能返回 Vue 版。

## 2. 仓库边界与保留清单

保留 `src/`、`windows/`、`shared/`、`src-tauri/`、`functions/`、`public/`、
对应构建配置、锁文件、测试和用户协议。用 [术语表](../../GLOSSARY.md) 中的 Track、Track Source 和
Offline Package 区分元数据、一次播放所需的资源及可持久化的离线内容。

| 当前实现 | 迁移方式 | 首项验证 |
| --- | --- | --- |
| `src-tauri/src/db.rs`、`cue.rs`、`tag_editor.rs` | 保留数据模型和读写逻辑。仅把无平台依赖的模型移入共享层，磁盘操作留在原生侧 | 同一曲库副本的 ID、时长、分轨边界和标签读回一致 |
| `scanner.rs`、`commands/library.rs` | 将 `AppHandle` 提供的数据库和进度通知改为传入参数，Tauri 继续转发事件 | 扫描可取消、可重启，完成事件只发一次 |
| `unm.rs`、`zh.rs`、`proxy.rs`、`commands/netease.rs` | 保留匹配、繁简转换及请求处理。把代理生命周期从 Tauri runtime 分离 | 用本地测试服务验证 Range、跳转、取消和超时，不依赖线上曲目 |
| `src/apis/`、`src/bridge/neteaseApi.ts`、`functions/` | 先保留现有响应结构与 Web 服务端边界，按登录、搜索、歌单顺序迁移 | 使用脱敏响应验证会话过期、失败重试和退出登录 |
| `src/core/player/`、`src/stores/queue.ts`、`src/services/playback.ts` | 先记录输入与输出，再用 Rust 重写队列、加载防重入和播放时钟 | 同一事件序列在两版中得到相同的当前曲目、位置与下一步动作 |
| `src/services/audioSource.ts`、`cacheScheduler.ts`、`nextTrackPreloader.ts`、`webAudioCache.ts` | 共享选源、缓存键和失效规则，分开实现网络、文件和浏览器存储 | 离线拖动、换音质、预载取消、缓存淘汰 |
| `src/components/player/`、`src/utils/lyric/`、`windows/` | 复用视觉资产及时间样例，在 Rune 中重建文本布局、逐字填充、背景和浮窗 | 中英日混排、双语换行、长音和跨窗口同步 |
| `src/settings/`、`src/i18n/locales/`、`shared/types/` | 沿用键名、翻译和数据契约，逐项验证缺省值 | 旧设置导入、未知字段兼容和中英文切换 |

旧版的 EQ、设备切换、部分多窗口同步与流媒体桥接包含占位实现，FFT 当前使用模拟数据。
这些功能分开记录为新增能力，不能用接口存在证明已经实现。用户协议仍由旧界面直接导入 `docs/agreement.md`。

## 3. 目标架构与依赖方向

根 Cargo workspace 已有两个成员，业务按模块组织，
仅在需要隔离平台依赖或出现第二个独立调用方时拆新 crate。

```text
Cargo.toml                     新 workspace，显式排除 src-tauri
crates/splayer-core/           Track、队列、时钟、歌词时间轴、缓存策略
apps/splayer/                  Rune 入口、共享组件、桌面与触屏布局
  src/platform/                原生与 Web 音频、存储、网络、窗口和系统控制
src-tauri/                     原有独立 workspace、Cargo.lock、应用标识保持不变
src/ + windows/ + functions/   现有客户端和 Web 服务，按平台逐步切换
```

- `splayer-core` 不引用 Rune、Tauri、DOM、SQLite 或系统 SDK。时间、设备和网络结果通过事件输入，
  测试可用固定时钟。原生宿主和 Web 宿主执行同一套决策。
- Tauri 通过路径依赖渐进使用已验证的共享模块。首次抽取原生数据库等代码供两个宿主使用时，
  再增加一个原生专用库，避免复制实现。保持旧命令名、事件和 camelCase 序列化兼容。
- Rune 共享歌曲行、封面、进度条、歌词、主题与弹窗。桌面使用侧栏和多窗口，手机使用底栏、手势和安全区，
  平板根据可用宽度切换。高频属性用 `Live<T>` 或局部绘制，避免每帧重建列表。
- 使用目标条件隔离原生文件、线程和系统依赖。浏览器继续通过 Web API 和 `functions/` 访问网络及存储。
  移动端的播放会话独立于界面视图，视图重建只重新订阅。

### 播放契约

| 边界 | 约定 |
| --- | --- |
| 输入 | 选曲、播放、暂停、拖动、上一首、下一首及系统媒体键进入同一处理入口。队列保留播放上下文和原始顺序 |
| 资源 | Track 只保留轻量元数据。Track Source 可以是本地文件、受授权的句柄、远端请求或缓存引用。临时 URL 与凭据不写入队列 |
| 状态 | `Idle → Loading → Ready / Playing ⇄ Paused`。结束只推进一次，失败先尝试同曲其他可用来源，耗尽后才按队列策略处理 |
| 异步 | 每次加载生成递增请求号，旧请求的完成、错误、结束事件无效。连续失败沿用现有上限 5 次或队列长度中较小者，延迟跳曲前再次核对请求号 |
| 时间 | 内部使用毫秒，媒体 API 边界转换秒。CUE 以分轨起点为零。拖动时冻结插值，完成后按后端位置重新对齐。暂停和后台恢复不累计错误时间 |
| 窗口 | 后端提供位置、采样时刻、速率、播放状态与曲目标识。每个可见窗口本地插值，隐藏时停止绘制并保留低频事件，销毁时解除订阅 |
| 缓存 | 保持现有缓存键及音质回退。待缓存曲目的位置达到 15 秒才触发调度，切歌取消未触发任务。预解析和实际下载分开，列表或音质变更使预载失效 |

## 4. 工具链与最小依赖策略

本机已安装 Rust `1.100.0-aarch64-apple-darwin`，默认 stable 为 1.100.1。使用
`cargo +1.100.0` 或仅对单条命令设置 `RUSTUP_TOOLCHAIN=1.100.0`。复用 Xcode 27.3
（27C47）及 macOS、iOS、Simulator 27.3 SDK，保持全局 rustup 和 Xcode 选择不变。
1.100.0 已安装 macOS ARM64、wasm32、iOS ARM64 真机与模拟器 target。
`simctl` 未列出已安装的模拟器运行时。

当前工作区统一使用[根清单](../../Cargo.toml)锁定的 [Rune 提交](https://github.com/anomalyco/rune/tree/6e57ad774e94b3409cd24ba138678b43e7e9ff5a)。
其 [开发工具链](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/rust-toolchain.toml)
指定 1.99.1。本项目使用 [rust-toolchain.toml](../../rust-toolchain.toml) 指定的 1.100.0。
升级时同步更新所有 Rune 依赖的 Git revision 和 [Cargo.lock](../../Cargo.lock)。

| 时点 | 优先复用 | 何时新增 |
| --- | --- | --- |
| 规划和基线 | 当前两个有效锁文件、Node 24、pnpm、Cargo、Xcode | 不引入新的包或工具链 |
| 核心抽取 | Rust 标准库、已有 serde、serde_json、原生侧 rusqlite、lofty、walkdir、reqwest、Tokio | 只启用用到的功能，Web 不继承整套原生依赖 |
| UI 原型 | 首个新增的直接框架依赖为 Rune，优先使用内置文本、动画、列表和媒体 API | 根据[功能开关](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/crates/rune/Cargo.toml)从最小可运行组合实测，不默认携带 PDF、拼写检查、录制或完整开发工具 |
| 音频 | 先验证 Rune Player 和已有平台接口，沿用现有代理处理需请求头的来源 | 仅当格式、输出设备或 PCM 获取实测不满足时，再单独选择解码、输出或 DSP 库 |
| 各端工具 | Apple 复用 Xcode，Android 复用现有 JDK 17，Web 复用现有页面和服务端函数 | 仅在目标构建时补 Rust target、SDK、NDK、运行时或匹配锁文件的 wasm-bindgen 工具 |

不预装 Rune CLI、第二套 UI 库、全套音频库、额外异步运行时或新的包管理器。每个新增依赖都记录
对应的失败样例、系统或已有库无法满足的原因、适用平台、许可证以及引入前后的包体差异。
用 `cargo +1.100.0 tree -e features` 和 `cargo +1.100.0 tree -d` 核对真实依赖树，
直接依赖数量不能代表最终大小。

## 5. 六端验证矩阵

先让六端运行同一段有使用许可的短音频、逐字歌词和两首队列，记录每端的构建、出声、拖动、切歌和恢复结果。
只编译通过的目标标记为“已编译”，实际运行通过才进入该平台试用。下表列出各端的验证目标。

| 平台 | 构建起点与复用项 | 主要验收项与失败处理 |
| --- | --- | --- |
| macOS | 本机 `aarch64-apple-darwin`、Xcode、Metal | 最先跑通主窗口和本地播放，再测托盘、全局快捷键、透明置顶、鼠标穿透及睡眠唤醒。跑不通时保留 Tauri |
| Windows | Windows 主机和 MSVC，使用现有音频代理 | MP3、FLAC、CUE、Range 跳转、多屏缩放。核对 [Windows 请求头限制](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/crates/rune-media-av/src/video/windows/headless.rs#L112-L117) 和 [本地格式白名单](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/crates/rune-media-av/src/video/windows/target.rs#L168-L193)，APE 扫描与可播放性分开验收 |
| Linux | Linux 主机，分别测试 Wayland 和 X11 | 检查 GStreamer 运行时与解码插件、托盘、快捷键和浮窗能力。缺少组件时显示原因，保留主窗口控制 |
| iOS | [UIKit 宿主](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/IOS.md)，先选 `aarch64-apple-ios` 真机或 `aarch64-apple-ios-sim` 模拟器 | 测安全区、手势、锁屏、音频中断、蓝牙和后台续播。真机验证音频会话、签名及[远程控制](https://developer.apple.com/documentation/mediaplayer/handling-external-player-events-notifications) |
| Android | [Kotlin 宿主](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/ANDROID.md)，首选 ARM64，核对 SDK、NDK、Kotlin 和 `aarch64-linux-android` | 验证[后台服务与媒体会话](https://developer.android.com/media/media3/session/background-playback)、通知、音频焦点、文件授权及 Activity 重建后不重复播放 |
| Web / PWA | [WASM 目标](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/WEB.md)，`wasm32-unknown-unknown`，同源独立预览路径 | 验证 WebGPU、CPU 渲染回退、中文字体、首屏下载量、首播手势、MediaSession、IndexedDB、Safari 离线拖动。初始化失败可回原 Vue 入口 |

### 数据迁移与回退

1. **先读副本。** 使用独立应用数据目录。备份 `library.db` 时关闭旧写入端或使用一致性快照，
   复制封面索引并核对曲目数、ID、CUE 起止点、路径与收藏关联。首轮不改变旧库 schema，不在原音乐文件上测试写标签。
2. **兼容队列和设置。** 读取 `splayer/queue` 的 `playList`、`originalPlayList`，同时支持旧 Track
   和带上下文的 PlaybackQueueItem。保留 `splayer_config` 未识别字段。WebView 数据与原生端隔离，
   由旧端提供带版本号的导出，新端校验后导入。会话凭据不放入导出文件，无法安全接管时重新登录。
3. **验证缓存。** 保留 [离线缓存 ADR](../adr/0001-web-offline-audio-storage.md) 的 Blob、歌词和封面组合。
   `audioSource.ts` 实际生成 `o:netease:<id>:<level>` 等四段键，`webAudioCache.ts` 的部分回退逻辑
   与 `scripts/test_web_cache.ts` 自检使用三段键。先用两类真实结构的脱敏样本验证精确命中、换音质查找、
   跨来源隔离和 LRU。旧 `splayer/audio-cache` 只读，按需复制到新存储，缺失时重新缓存。
4. **切换可逆。** 导入写入临时目录或单独的存储版本，记录版本和完成标志。重复执行不得重复插入。
   中断、空间不足或核对失败时丢弃未完成副本。每端独立切换，旧客户端和原数据保留到回退演练通过。
   试用期间新增队列与设置需另行导出，避免回退时误以为双端自动同步。

## 6. 交付顺序

按可验收的功能拆分。各阶段都保留旧端的构建路径，平台验证可独立进行。工作量先以首个原型计量，
其余阶段待媒体、Web 字体和手机后台验证后再估算。

| 阶段 | 工作与交付物 | 完成条件 |
| --- | --- | --- |
| P0　记录旧版行为 | 固定脱敏样本、脚本与基线结果，列出可用、占位、仅某平台可用的功能 | 可复现同一段播放、换源、拖动、离线与恢复流程，已有缺陷单列 |
| P1　首个原型 | 建两个 workspace 成员，先用固定时钟验证播放规则，再接入 Rune 单曲、进度条和两行逐字歌词 | macOS 实际出声，连续拖动后歌词与进度一致，暂停冻结，退出释放资源，旧端构建通过 |
| P2　跨端可行性 | 将 P1 原样例带到其余五端，优先排查浏览器播放限制和手机锁屏续播 | 六端均有记录，标注运行环境、失败路径和替代方案。未验证端保留旧入口或暂不发布 |
| P3　迁移核心 | 按队列与播放时钟、音源与缓存、曲库与 CUE、设置与会话顺序迁移，每项都带回归样例 | 通过下表全部共享行为用例。旧数据导入可重试，旧端回退演练通过 |
| P4　完善界面 | 曲库、搜索、歌单、全屏歌词、动态背景、设置。桌面接系统窗口，移动端接媒体控制，Web 接离线包 | 完成各端的主流程与无障碍、键盘或触屏验收，记录同设备性能差异 |
| P5　分端发布 | 先 macOS 内测，再按六端验收结果放量。对每个平台单独记录版本、签名或部署路径、回滚包和负责人 | 无数据损坏、重复播放或无法恢复的问题。切回旧端不依赖新版本服务，旧入口退役另作决定 |

具体工作在 [P0–P5 阶段任务表](rust-rune-tasks.md) 统一跟踪。先建立可重放的旧版样本，
再验证 macOS 原型和其他五端的关键能力。架构约定与验收指标以本文为准。

## 7. 验收与回归

主要验证入口是用户动作和媒体事件产生的**播放快照**。给定固定队列、模拟时钟和可控音源，
比较新旧实现的当前曲目、状态、位置、播放次数、错误与下一动作，避免依赖具体 UI 组件结构。

| 场景 | 可复现的验收条件 | 现有参考 |
| --- | --- | --- |
| 切歌与恢复 | A、B、C 连续选曲，按 C、A、B 顺序完成，只能听到 C。重复结束事件仅切一次，冷启动无声 | `sourceResolver.ts`、`events.ts`、`queue.spec.ts` |
| 时钟与循环 | 1,000 ms 处连续播放 750 ms 后位置为 1,750 ms，暂停不变，拖动后无回跳，AB 循环不触发换曲 | `playback.spec.ts`、`abLoop.spec.ts` |
| CUE 与曲库 | 300,000 ms 容器在 73,000 ms 处分轨，第二段为 227,000 ms。重复扫描无重复记录，取消后可重新扫描 | `src-tauri/src/cue.rs` 的 `test_parse_cue_sheet` |
| 网络与离线 | 覆盖 206、200、超时、断网和已过期资源。验证断网后跳至最近可用缓存，拖动后音频和歌词继续同步 | 缓存 ADR、实际 IndexedDB 脱敏样本 |
| 歌词与窗口 | 固定时间点对照快照、长行换行与末字高亮。桌面歌词与任务栏沿用主行选择，灵动岛沿用行末推进 | `parse.spec.ts`、`windows/desktop-lyric/utils.spec.ts`、`useNowPlayingSync.ts` |
| 生命周期 | 隐藏与恢复、窗口销毁、音频中断、输出设备变化、系统媒体键与触屏同时操作，无重复订阅或双重播放 | 平台真机录制与音频事件时间戳 |

**性能对照。** 在同一设备上用 Release 版本、同一曲库与歌词，分别测冷启动、万首曲库滚动、
播放页前台运行和隐藏播放。启动重复 10 次记录中位数，播放各持续 5 分钟，记录进程组总内存、CPU、
帧间隔 P95、歌词偏差及包体。Web 另测首次下载量和首帧时间，手机另测锁屏 30 分钟的连续播放和耗电。
建议先以 60 Hz 下帧间隔 P95 不超过 20 ms、稳定播放时歌词偏差 P95 不超过 50 ms 为试验目标，
基线测完再确定发布门槛。模拟时钟和无头截图不能代替音频及硬件测试。

### 现有版本验证记录

2026-12-18 在 Apple Silicon 上验证了清理后的旧版。以下结果可用于判断后续抽取是否破坏现有构建。

| 检查 | 本次结果 | 覆盖范围 |
| --- | --- | --- |
| pnpm 10.22.0、Node 24、`pnpm build` | 通过，Vite 提示部分分块超过 500 kB | 主页面与三个辅助窗口入口均生成 |
| `node scripts/test_web_cache.ts` | 通过 | 独立算法样例，真实缓存键差异见第 5 节 |
| 歌词语言和时钟 | 5 项语言测试通过，时钟插值、暂停、拖动冻结和上界抽查通过 | Node 环境，未运行整套 Vitest |
| Rust 1.100.0、Xcode 27.3 | `cargo check --locked` 和库测试通过，CUE 1 项通过 | 在无预存 schema 的隔离副本构建，macOS 生成的 4 个文件与原件逐字节一致 |

规划时未跑 Rune 程序、Windows 或 Linux 构建、移动真机、浏览器端到端测试和性能基准。后续采样与限制见[阶段任务表](rust-rune-tasks.md)。

## 8. 初始规划范围（2026-12-18）

本轮清理已失效的 Electron 构建入口、旧根 workspace 和重复说明，保留现有客户端、测试样例、
[历史规划](../history/NEXT_COMPATIBILITY_ROADMAP_PRD.md)和[交接记录](../history/交接文档.md)。
本轮不移动业务源码、不改数据库、不下载新平台 SDK、不安装 Rune，也不执行签名、部署或发布。
下载管理、插件生态、专业 DSP 和任务栏嵌入等扩展能力在基础播放验证完成后分别评估。
