# Rplayer 阶段任务表

[架构规格与验收方法](rust-rune.md) · [Web 离线缓存决策](../adr/0001-web-offline-audio-storage.md)

[GitHub #1–#11 开发任务与验收条件](issue-tasks.md) 补充账号、红心、播放器、窗口与品牌改进的交付顺序。

[播放体验迁移核查与任务表](playback-parity.md) 记录歌单与红心建队、试听、随机播放和全屏交互的复现结果及 M01–M20 验收条件。

**P0、P1、P3 及本机可验证的 P4 主体（P4-01/02/03/04/06）已通过自测，P2 逐端验证中。**
工作区 113 项 Release 测试与严格 Clippy（`-D warnings`）通过。已补齐桌面全局播放快捷键、收藏歌手/专辑详情、B08/B09 对比度与四尺寸回归、Windows 缺 `HOME` 路径回退及 macOS 升级回退演练。
Chromium 已验证离线拖动、样本恢复、MediaSession 接线与 24 张 B09 回归图；Safari 指针拖动被自动化工具拦截。iOS 两种目标与 Android ARM64 仅通过编译和包检查。
全屏前台性能采样存在遮挡，暂不作性能优劣判断。T15 实扫、macOS 菜单栏点击恢复、Windows / Linux / iOS / Android 实机及发布授权待完成。

### 排期与优先级

| 阶段 | 最早可开始的时间 | 交付与决策 |
| --- | --- | --- |
| P0 记录基线 | 现在 | 固定音频、操作和预期结果，区分旧缺陷与新回归 |
| P1 macOS 原型 | 有样本和时钟记录后 | 实测 Rust 1.100.0、Rune 和 Xcode 的组合能否支持播放与歌词 |
| P2 五端验证 | P1 实机通过后 | 分别决定哪些端可沿用 Rune Player，哪些端需要额外适配 |
| P3 迁移核心 | P1 通过后可先做队列和曲库 | 每项新旧结果可比，数据可恢复。平台相关工作按 P2 结果推进 |
| P4 完善体验 | 对应的 P3 功能可用后 | 共享组件和各端系统集成分别回归 |
| P5 发布 | 对应平台 P4 验收后 | 先 macOS 内测，其余端独立决定是否发布 |

P2 各端可独立排期，优先验证 Web 首播和 iOS 锁屏。
没有设备的端记录缺口，允许继续共享逻辑开发，禁止据此声称已通过该端验收。

任务前的 `[ ]` 表示待办，验收通过后改为 `[x]` 并附提交、测试结果或脱敏记录。
每次只推进一个主要交付物。修复旧缺陷和移植现有行为分别提交，便于定位回归。

## P0　固定可以重放的基线

- [x] **P0-00　核对当前构建。** [已有记录](rust-rune.md#现有版本验证记录)包含四个前端入口、
  Rust 库测试和缓存算法自检。只有运行过的检查计入完成项。
- [x] **P0-01　制作离线样本，0.5 人日。** [重建与验收记录](#p0-01-离线样本)包含两段带时间标记的
  WAV、双语逐字歌词、封面、CUE 和重复曲目队列。断网重建与 4 项测试通过。
- [x] **P0-02　采集播放事件，0.5–1 人日。** [回放与实测记录](#p0-02-播放事件)包含播放、暂停、
  拖动、快速切歌、重复结束和冷启动。两个空配置目录各得到相同的 30 条快照。旧版偏差和真实 WAV
  的时钟读数单独列出。
- [x] **P0-03　复现缓存键差异，0.5–1 人日。** 依赖 P0-01。在隔离的 IndexedDB 内调用生产查询路径，
  分别测试 `o:netease:42:lossless`、`netease:42:lossless`、`s:server:42:` 和其他来源同 ID。
  对照精确命中、仅存其他音质、完全缺失和断网拖动。明确哪些键来自生产、哪些只是旧自检样例。
  记录实际与期望，禁止直接改写用户缓存。
- [x] **P0-04　测旧版性能，0.5–1 人日。** 依赖 P0-01。按规格第 7 节记录同机 Release 冷启动、
  前台歌词、隐藏播放、内存、CPU 和帧间隔。万首列表单独留作 P4 对照。保留系统、分辨率、
  刷新率、测量工具及原始结果，无法测得的指标标注原因。

**完成条件**　换一份干净的数据目录也能复现以上场景。若旧版行为与目标冲突，分别写下旧版实测结果和目标结果。

### P0-01 离线样本

在仓库根目录使用 Node.js 24 执行。两条命令都可断网运行，无需安装依赖。

```sh
node scripts/generate_p0_samples.mjs
node --test scripts/test_p0_samples.mjs
```

[生成脚本](../../scripts/generate_p0_samples.mjs)在 `fixtures/p0-01/` 写入 13 个文件。
重复执行会覆盖同名样本。音频、文案和封面均为合成或原创内容，路径相对 `manifest.json` 解析，
不含真实账号和本机路径。生成目录已由 Git 忽略，回退时移除该目录即可，无需改动客户端数据。

| 输入 | 预期与实测 |
| --- | --- |
| `low.wav`、`high.wav` | 各 20,000 ms，基音分别为 440、660 Hz，单声道 24 kHz、16 位 PCM。对应青色、橙色两张 256 × 256 PNG |
| `markersMs` | 0 至 19,000 ms 每秒一个 80 ms 提示音。每行开头为 1,600 Hz，其余为 1,200 Hz。14,999 ms 仍在第三行末字「窗」，15,000 ms 切至第四行首字「余」 |
| `*.yrc`、`*.en.yrc` | 每首四行，每行五秒，中文逐字、英文逐词。以两份 YRC 调用 `parseLyric`，结果与对应的 `low.json` 或 `high.json` 一致。P1 可直接读取这两份 `LyricLine[]` |
| `manifest.json` 的 `queue` | 按 `trackId` 引用 `tracks`，A → B → C 对应 low → high → low。A、C 共享曲目和文件。回放记录用 `queueItemId` 区分两次选曲，音高无法区分二者 |
| `album.cue`、`album.wav` | 独立分轨样本，未加入队列。300,000 ms 容器在 `01:13:00` 从 440 切到 660 Hz，第二轨从自身 0 ms 重新计拍，时长 227,000 ms |

2026-12-18 在 `a484fb2` 基线上自测，使用 macOS 27.2.1 arm64 和 Node.js 24.21.0。
在无 `node_modules` 且禁用网络的副本运行上述命令，[4 项测试](../../scripts/test_p0_samples.mjs)
全部通过，两个空目录重建的文件逐字节一致。另用 `afinfo` 和 `sips` 核对音频与封面，
在隔离的 Rust 1.100.0 工程中用 `lofty` 0.21.1 读取容器时长并调用仓库的
[`parse_cue_file`](../../src-tauri/src/cue.rs)，得到两段区间 `[0, 73000)` 和 `[73000, 300000)` ms。
`queueItemId` 仅用于样本记录。实际出声和歌词同步另行验收。

### P0-02 播放事件

在仓库根目录用 Node.js 24 和锁定的前端依赖执行。可用 `CHROME_BIN` 指定 Chromium 可执行文件。
未指定时先查 macOS 上已有的 Playwright headless shell，再尝试 PATH 中的 `chromium`。

```sh
node --test scripts/test_p0_samples.mjs scripts/test_p0_playback.mjs
```

[测试脚本](../../scripts/test_p0_playback.mjs)在临时目录重建 P0-01，只在本机回环地址预览。
[回放入口](../../scripts/p0_playback.mjs)调用旧版 `src/core/player/`、`src/services/playback.ts`
和 `src/stores/queue.ts`，关闭预载和在线歌词匹配。第一进程控制播放时钟和音频 bridge 的返回顺序。
退出后，第二进程沿用同一临时配置和来源，通过 `initPlayer` 从 IndexedDB 和 localStorage 恢复，
用原 Web 引擎加载 WAV。换空配置目录重复全程，逐项比较两轮结果和[只读基线](p0-02.jsonl)。

**快照读法**　按文件行序读取，同一毫秒内也保留先后。每个进程的 `atMs` 和 `requestId` 从零开始。
`requestId` 是测试端按 `bridge.load` 调用次序分配的最新编号，`input` 中的 `#N` 标注回调来源。
旧版 `ended` 和 `sourceError` 不携带这个编号。固定队列按索引映射 `queueItemId`，用 `trackId`
和 `source` 分别核对选曲与加载结果。`positionMs` 取插值时钟，`storeMs` 取 Pinia 位置。
`plays` 累计成功加载后触发的历史记录调用，恢复播放不增加。`actions` 按实际顺序列出 bridge 命令，
`load` 最后一项表示是否自动播放。

| 输入 | 旧版实测 | 迁移目标 |
| --- | --- | --- |
| 连选 A、B、C，按 C、A、B 完成 | 只有 C 计入历史，后两次回调没有新动作 | 保持 C，实际出声另验 |
| 1,000 ms 开始播放 750 ms，再暂停 1 秒 | 插值到 1,750 ms 并冻结，未收到新位置时 Pinia 仍为 1,000 ms | 时钟一致，暂停不漂移 |
| 拖至 6,000 ms，期间收到旧位置 1,900 ms | 先冻结，旧推送使位置回跳，命令返回后回到 6,000 ms | 拖动期间忽略旧推送 |
| 再拖至 15,000 ms，依次收到两次 `seeked` | 从 15,000 回到 6,000，再到 15,000 ms | 仅接受最后一次拖动的完成事件 |
| AB 区间 15,000–16,000 ms | 到 B 只调用一次 `seek(15000)`，仍在 C | 保持此行为 |
| 选中 C 时注入 B 的过期 `sourceError` | 从 C 错切回 A，文件同为 low.wav | 忽略旧错误，保留 C |
| A 结束，立即重复，再隔 600 ms 重复 | 首次切到 B，立即重复无动作，超过 500 ms 保护期后又切到 C | 同一请求只能推进一次，停在 B |
| 选定 C，在 15,000 ms 播放时退出再启动 | 队列 low、high、low 完整，恢复 C，先 `load(low.wav, false)` 再 `seek(15000)`，保持暂停 | 保持此行为 |

**真实 WAV 单独测量**　2026-12-18 在 `a484fb2` 上自测，macOS 27.2.1 arm64、Node.js 24.21.0、
Vite 7.3.6、Chrome Headless Shell 156.0.8078.4。上述 5 项测试通过。下表记录两轮
`low.wav` 的媒体位置和偏差，单位为 ms。偏差为 `playback.getCurrentTime() - audio.currentTime × 1000`，
按未取整读数计算。每次重跑输出各采样时刻，播放中的偏差不参与快照相等断言。

| 采样点 | 第一轮媒体位置 | 第一轮偏差 | 第二轮媒体位置 | 第二轮偏差 |
| --- | ---: | ---: | ---: | ---: |
| 恢复后等待 250 ms | 15,000 | 0 | 15,000 | 0 |
| 播放约 750 ms | 15,722 | +21.1 | 15,717 | +22.9 |
| 暂停后等待 250 ms | 15,724 | 0 | 15,718 | 0 |
| 拖动至 1,000 ms 并收到 `seeked` | 1,000 | 0 | 1,000 | 0 |
| 继续播放约 750 ms | 1,711 | +28.1 | 1,729 | +17.2 |

浏览器静音并允许自动播放。这里只测媒体元素和前端时钟，未验证扬声器、首播手势、Tauri 或歌词同步。
真实加载还复现了旧版歌词错误。[Web bridge](../../src/bridge/index.ts) 返回空 `detail`，
[歌词加载器](../../src/services/lyric/loader.ts) 把缺失的 `externalLyrics` 传给
[`bestExternalIndex`](../../src/utils/lyric/parse.ts)，读取 `length` 时抛出异常。
可控回放提供空数组。目标是无外置歌词时正常继续加载，本次保留旧实现。

### P0-03 缓存键与断网拖动

2026-12-19 在 macOS 27.2.1 arm64、Node.js 24.21.0、Chromium Headless Shell 上，
运行 `node --test scripts/test_p0_*.mjs`，6 项通过。两个空浏览器配置分别创建
`splayer/audio-cache`。测试只在 [临时预览目录](../../scripts/p0_browser.mjs) 注册拦截请求的
Service Worker，确认重新请求 WAV 失败后，调用 [生产查询路径](../../scripts/p0_cache.mjs)
`getCachedRecord`、`isCached` 和 `lookup`。旧客户端和用户缓存均未修改。

| 请求键 | 生成方 | 仅存两种 standard 键时 | 仅额外加入流媒体与 QQ 同 ID 时 | 精确命中 |
| --- | --- | --- | --- | --- |
| `o:netease:42:lossless` | 生产 | 未命中 | 未命中 | 是 |
| `netease:42:lossless` | 旧自检 | 三段 standard | 未重复测 | 是 |
| `s:server:42:` | 生产 | 未命中 | 未重复测 | 是 |
| `o:qqmusic:42:` | 生产 | 未命中 | 未重复测 | 是 |

空库四键全部未命中。生产网易云键精确命中后，原 Web 引擎使用 Blob URL 在两轮均跳至
15,000 ms，约 350 ms 后分别读到 15,274、15,264 ms。缓存访问时间已更新，记录中的第四行从
15,000 ms 开始。该测试只核对存储的时间轴，不覆盖歌词上屏或 Safari。P3-04 应使四段键也可
同源换音质回退，继续隔离不同平台和服务器。回退只需移除测试入口，测试自动清理临时配置。

### P0-04 旧版性能采样

2026-12-19 在 macOS 27.2.1、Apple M1 Max、内置屏 3456 × 2234、Xcode 27.3、
Rust 1.100.0、Tauri 2.12.0 上采样。系统未报告固定刷新率，WebView 可见时 RAF 多为
16–17 ms。复测时分别执行以下命令，每轮单独保持窗口可见，不同时编译。加 `--smoke` 仅试跑
每阶段 5 秒，输出独立文件。末条命令可离线复算本次记录。

```sh
python3 scripts/p0_perf.py
python3 scripts/p0_perf.py --rune
python3 scripts/p0_perf.py --report docs/specs/p0-playback.jsonl docs/specs/p1-playback.jsonl
```

[脚本](../../scripts/p0_perf.py)构建临时 Release 副本，使用独立标识、隐私 WebView 与临时 SQLite，
复用路由、播放器和全屏歌词，跳过账号恢复、全局快捷键和启动时的插件初始化。旧端先单独启动
10 次，第 11 个进程进入播放。两个播放器都使用由 31 段 low.wav 拼成的 620 秒连续 PCM、
对应的 124 行歌词和相同封面，应用内音量设为 0.001。关闭测试进程即可回到旧版。
[旧端采样入口](../../scripts/p0_perf.mjs)检查歌词出现后开始记录，300 秒后调用托盘隐藏命令，
由 Rust 宿主计时 300 秒后恢复。父进程超时为 720 秒。结果写到 `target/p0-playback.jsonl`
和 `target/p1-playback.jsonl`。两端长测结果见 [P1-05](#p1-05-同机对照与扩展决策)。

**读数**　`ms` 从进程启动前计时。`elapsed` 分别从 WebView 时间原点和 Rune 开始采样时计时。
旧版 `frames` 每帧记录间隔（0.1 ms）和插值时钟减媒体位置（ms）。
[Rune](../../apps/splayer/examples/performance.rs) 按相同单位记录 Metal 呈现间隔
`intervals` 和可见时轮询的时钟绝对偏差 `offsets` 的频数。P95 按升序取第 ⌈0.95 × 样本数⌉ 项。
`phase` 代表计划阶段，实际可见性看每次采样结束时的 `hidden`。CPU 百分比和 RSS 来自 `ps`，
只统计主进程。WebKit 辅助进程由 launchd 托管，无法可靠归入进程组。

**两次未完成的试验**　以下原始数据保留旧采样方式，不参与连续播放对照。

- [静音首测](p0-04.jsonl)的前台阶段共 31 个采样点，其中 19 个已隐藏且暂停。调用托盘隐藏后，
  媒体停在 6,624 ms，插值到达 20,000 ms。23 个隐藏样本均暂停且无 RAF。JS 计时器
  未持续回报，未得到恢复读数。后续改由宿主控制恢复。
- [低音量循环复测](p0-loop.jsonl)打开媒体元素的 loop。约 20 秒后位置回到 0，直到约
  68 秒时仍未前进，尽管 paused 为 false。后续采用连续 PCM，并核对媒体时间增量。
  这两次试验不能证明正常音量的非循环播放也会暂停。

## P1　macOS 最小原型

- [x] **P1-01　抽取时钟，0.5–1 人日。** 依赖 P0-02。抽取时根 workspace 仅包含
  [splayer-core](../../crates/splayer-core/src/playback.rs)，显式排除 `src-tauri`。
  [固定时钟测试与旧版构建](#p1-01-播放时钟)通过。
- [x] **P1-02　验证 Rune 窗口，0.5–1 人日。** 依赖 P1-01。加入 `apps/splayer`，按规格第 4 节
  固定 Rune 提交。以本机 Rust 1.100.0 和 Xcode 构建，显示中文、封面和按钮。记录最小可用特性、
  锁文件、依赖树和 Release 大小。遇到编译问题先定位上游版本或特性，不切换系统默认工具链。
- [x] **P1-03　接入实际音频，1–2 人日。** 依赖 P1-02。先用 Rune Player 播放 P0-01 样本，
  接入加载、暂停、恢复、拖动、结束和错误。重复拖动后只保留最后一次结果，坏文件可重试，
  退出后没有残留声音。记录实际出声或真机失败证据。
- [x] **P1-04　同步两行逐字歌词，1–2 人日。** 依赖 P1-03。直接使用样本时间轴，
  先验证换行、逐字填充、暂停冻结和拖动重定位。隐藏窗口时停止视觉刷新，音频继续，恢复时重对齐。
  用音频标记测偏差，截图只用于比较布局。
- [x] **P1-05　决定是否扩展，0.5–1 人日。** 依赖 P0-03、P0-04、P1-04。提交同设备对照表，
  复测启动、播放、隐藏和恢复。原型没有的功能不列为性能胜出。播放正确且重复启动、退出稳定才进入 P2；
  若仅音频后端不达标，保留界面和核心，先用最小失败样本验证替代后端。

**复核命令**　在仓库根目录运行。运行原型前先执行 P0-01 样本生成命令。

```sh
pnpm build
cargo +1.100.0 test --locked --manifest-path src-tauri/Cargo.toml --lib
cargo +1.100.0 build --locked --manifest-path src-tauri/Cargo.toml --bin splayer-tauri
cargo +1.100.0 test --locked -p splayer-core
cargo +1.100.0 run --locked --release -p splayer
cargo +1.100.0 tree --locked -p splayer -e features
```

### P1-01 播放时钟

2026-12-18 在 macOS 27.2.1 arm64、Rust 1.100.0 上自测。
[7 项测试](../../crates/splayer-core/tests/playback.rs)仅用标准库，直接传入单调时间戳。
`pnpm build`、旧版 Tauri 库测试（1 项）和桌面程序 Debug 构建通过。
`cargo metadata` 确认两个 workspace 的成员和构建目录独立，`src-tauri/Cargo.lock` 未变。

- 按 P0-02 的采样时刻，1,000 ms 处播放 750 ms 得到 1,750 ms，暂停 1 秒后位置不变。
  变速前先按旧速率计算位置，保留不足 1 ms 的部分。插值不超过曲长。
- 拖到 6,000 ms 后忽略旧推送 1,900 ms。再拖到 15,000 ms，前一次完成回调无法改变位置。
  最新回调按后端实际位置对齐，重复回调无效。宿主需为每次拖动传入唯一编号。
- 播放状态切换后首帧直接对齐。稳定播放时，小于 1,000 ms 的偏差每次修正 20%，其余直接对齐。

此步骤仅验证固定时钟，真实回调与拖动编号的对应关系见 P1-03。

### P1-02 至 P1-04　macOS 单曲原型

2026-12-19 在 P0-04 同机上自测，基线为 `a484fb2` 工作树。先运行
`node scripts/generate_p0_samples.mjs`。默认不发声，传入路径时按同名 .png 和 .json 查找伴随文件。
退出原型后运行 `pnpm tauri:dev` 可回到旧版。两个 workspace 独立，未改动旧端代码、锁文件或用户库。

**构建与特性**　早期原型使用 Rune 0.0.1（MIT），当时的提交见[历史锁文件](https://github.com/2716190547/Rplayer/blob/c2d640d953520bf19ab5632ce1b026770f591751/Cargo.lock)。当前依赖见[工作区清单](../../Cargo.toml)。
关闭默认特性，启用 `metal-backend`、`uber-shaders`、`png`、`macos-media`。
第一组使用 `text-system` 而未启用 `uber-shaders`，中文和按钮正常，PNG 解码成功却未绘制。
`png` 会带入 `text-full`，移除额外的 `text-system` 并启用完整内置着色器后，实窗显示青色唱片。
只做窗口的两次同提交源码试编分别为 31,477,824 和 31,668,608 字节，差异包含诊断代码。
最终带音频和歌词的 Git 锁定 Release 为 32,451,424 字节。样本不嵌入二进制。

直接依赖还包括本地 splayer-core，以及沿用旧端的 serde 1.0.230 和 serde_json 1.0.157
（MIT 或 Apache-2.0），用于读取现有 LyricLine JSON。未引入单独的解码库或异步运行时。
`cargo +1.100.0 tree --locked -p splayer -e features` 可复查特性，当前平台
`cargo +1.100.0 tree --locked -p splayer -d` 无重复版本。未切换默认工具链。
前端四入口、Tauri 库测试与 Release、根 workspace 的 9 项测试和 Clippy 均通过。

**复测**　以下回放示例会自动播放合成音频，使用独立临时副本。第一轮切换窗口，
第二轮切换整个应用。可额外使用 [CoreAudio 探针](../../scripts/macos_output.c)核对该 PID 的输出状态。

```sh
cargo +1.100.0 test --locked --release --workspace
cargo +1.100.0 clippy --locked --release --workspace --all-targets --no-deps -- -D warnings
cargo +1.100.0 run --locked --release -p splayer --example playback_check
xcrun clang -framework CoreAudio scripts/macos_output.c -o target/output
target/release/examples/playback_check --hide-app &
pid=$!
target/output "$pid"
wait "$pid"
```

[回放](../../apps/splayer/examples/playback_check.rs)调用[实际播放器](../../apps/splayer/src/audio.rs)
和[歌词视图](../../apps/splayer/src/lib.rs)。另用 Rune Runtime 注入按下、移动和释放，验证预览时未发出
seek，释放后才提交。Rune 在 AVPlayer 内部校验异步请求序号，宿主为每次 seek 编号，
在 `is_seeking()` 解除后只结算最后一次。暂停后发现系统位置偶尔补报 1 ms，
现在暂停画面保持首次稳定位置，直到拖动或恢复。

| 实测项目 | 结果 |
| --- | --- |
| 错误和重试 | 无效 WAV 返回 Failed，替换临时文件再走重试入口，得到 Ready、时长 20,000 ms、位置 0 |
| 输出与退出 | CoreAudio `kAudioProcessPropertyIsRunningOutput` 从 0 变 1，一次退出前再次读到 0。样本结束后可重播，播放中退出进程正常结束。未采集扬声器波形或人工听辨 |
| 暂停、连续拖动 | 暂停 500 ms 画面位置不变，先后请求 6,000 和 15,000 ms，最终媒体与时钟均为 15,000 ms、第四行。回拖 4,500 ms 后播放跨至第二行 |
| 窗口隐藏 | 两轮隐藏约 750 ms 后重开，媒体分别从 5,202 到 5,966、5,205 到 5,981 ms。隐藏时不请求视觉帧，恢复时以媒体位置重建时钟 |
| 整应用隐藏 | 单用 Tx 隐藏与解除隐藏有两次 8 秒后仍不可见。测试改用 AppHandle 解除隐藏后显式 open，两轮均从约 5,205 播至 5,962 ms 并恢复可见。系统 Dock 手动恢复仍待测 |
| 逐字与误差 | 实窗确认中文逐字裁切、英文译文、下一行和进度条。两轮整应用测试跨过 1,000 和 5,000 ms 音频标记时，首个采样媒体位置分别为 1,001 / 5,005 和 1,003 / 5,009 ms。422、432 个可见播放采样的时钟绝对偏差 P95 为 27、31 ms。只反映媒体读数与插值，不能推断扬声器到屏幕的延迟 |

### P1-05 同机对照与扩展决策

| M1 Max，Release | [旧 Tauri 副本](p0-playback.jsonl) | [Rune 单曲原型](p1-playback.jsonl) |
| --- | --- | --- |
| 10 次进程冷启动中位数 | 863 ms，路由就绪并初始化播放器后两次 RAF | 219.5 ms，首次 Metal 实际呈现回调 |
| 10 次原始毫秒 | 1256、719、774、862、864、748、888、904、992、688 | 214、207、219、220、211、224、232、224、216、228 |
| 前 300 秒媒体位置 | 2,168 → 302,170 ms | 2,006 → 302,009 ms |
| 前 300 秒可见采样点 | 7 / 61 | 7 / 61 |
| 前 300 秒帧间隔 P95 | RAF 2,350 个间隔，18 ms | Metal 3,871 个间隔，8.3 ms |
| 前 300 秒时钟绝对偏差 P95 | 2,350 次采样，2 ms | 3,901 次采样，1 ms |
| 前 300 秒主进程 RSS、CPU 中位数 | 119.06 MiB、0.9% | 111.34 MiB、0.7% |
| 主动隐藏 300 秒的媒体位置 | 302,172 → 602,205 ms | 302,009 → 602,009 ms |
| 隐藏时暂停、绘制 | 61 个采样点均未暂停，0 个 RAF 间隔 | 60 个采样点均未暂停，0 个呈现间隔 |
| 隐藏时主进程 RSS、CPU 中位数 | 119.12 MiB、0.7% | 111.39 MiB、0.65% |
| 恢复后窗口、媒体、时钟 | 可见，603,707 / 603,707 ms | 可见，607,014 / 607,014 ms |
| 主程序字节数 | 22,841,488，旧版未插桩 Release | 32,451,424，样本外置 |

Rune 启动记录来自 `cargo +1.100.0 run --locked --release -p splayer --example startup`。
旧版静音和循环两轮冷启动中位数分别为 636.5 和 628 ms。两端启动终点和功能范围不同，
均未清系统文件缓存。两轮长测时间重叠，期间也有编译和测试。计划前台的 300 秒内，
两端均有 54 次采样时窗口被系统标为不可见。表中按计划阶段汇总，帧样本来自间断的可见时段，
资源读数混入后台时段。不能据此估算加速比、完整前台负载或确认连续 5 分钟的前台指标达标。

主动隐藏的起点取旧端发出 hide 的读数和 Rune 最后一个 foreground 读数。两个播放器
从首个采样点到恢复，媒体时间增量与各自计时器增量的最大差值均为 2 ms。
Rune 隐藏期间另用 CoreAudio 探针采样约 30 秒，检测到输出活动。旧端在恢复约 1.5 秒后采样，
Rune 在约 5 秒后采样，后者还记录了 565 个呈现间隔。两者均恢复可见，采样时钟偏差均为 0 ms。

**决策**　保留 Rune Player。首个 macOS 原型的播放、重复启动退出和隐藏恢复已通过本机自测。
实测未发现需要替换音频后端的缺口。前台性能结论暂缓，需在独占可见的条件下对两端分别复测，
并补核整应用从 Dock 手动恢复。P2 可按平台验证，保留现有客户端作为回退入口。

## P2　验证其余五端

P2-01 至 P2-05 均依赖 P1-05。复用同一队列和操作记录，分别标明未验证、仅编译、运行通过或受阻。
本机已装 Web 和 iOS 所需 Rust target，iOS 还缺设备或模拟器运行时。

- [ ] **P2-01　Web。** 同源预览路径启动 WASM。验证用户手势首播、中文字体、WebGL2 回退、
  Safari 离线拖动和返回原 Vue 入口。记录首次下载量及首帧耗时。当时锁定版本的
  [Web 构建说明](https://github.com/anomalyco/rune/blob/4434ae9f6e82bdee833be66cec7bae3db52e33b3/WEB.md#L79-L95)
  描述了双产物，但 [Cargo 特性](https://github.com/anomalyco/rune/blob/4434ae9f6e82bdee833be66cec7bae3db52e33b3/crates/rune/Cargo.toml#L104-L105)
  将 `webgl` 标为无效果。[实测](#p2-01-web-实测)确认 CPU 画布使用 WebGL2 上传。
- [ ] **P2-02　iOS。** 用 Xcode 接入宿主，先测安全区和触屏。真机锁屏 30 分钟，
  验证切歌、来电中断与耳机拔出。模拟器结果单列。
- [ ] **P2-03　Windows。** 同一来源分别测试直连和已有代理的 Range 请求。分开记录
  MP3、FLAC、CUE、APE 的扫描与实际解码结果。测试多屏缩放和透明窗口。
- [ ] **P2-04　Linux。** 在 X11 和 Wayland 复测播放、快捷键和托盘。模拟缺少解码组件，
  确认有明确提示并能恢复到可操作的主窗口。
- [ ] **P2-05　Android。** 优先验证 ARM64，测试后台播放、媒体通知、音频焦点、文件授权和
  Activity 重建。重建后只能有一个播放会话。
- [ ] **P2-06　选择后端。** 汇总 P1-05 和五端的设备、构建命令、播放结果、阻塞项与替代方案。
  缺设备的端明确标为未验证。只对可复现的缺口新增依赖，记录已有方案不足、包体差异及撤销办法。
  实测合格的端可以先进入适配，其他端保留原入口或暂不发布。

### P2-05 Android ARM64 编译检查

2026-12-19 使用 Rust 1.100.0，运行 `node scripts/generate_p0_samples.mjs` 后执行
[`bash scripts/build_p2_android.sh`](../../scripts/build_p2_android.sh)，
`cargo check --locked -p rplayer-android --target aarch64-linux-android` 通过。
[Android 入口](../../packaging/android/src/lib.rs) 复用 Rune 和 splayer，
[清单](../../packaging/android/AndroidManifest.xml) 指向 RuneActivity 与 rplayer_android。
依赖树不含桌面端 splayer-native 和 Tokio。Android 内嵌两首 WAV、封面和歌词，
通过内存流打开音频。账号同步保持关闭，偏好只在会话中生效。外部歌词使用系统文件选择器，
没有申请共享存储权限。

Rune 运行时测试覆盖窄屏、横屏、安全区、键盘遮挡、触摸拖动和逐层返回。
本次未安装 SDK、NDK 或 Kotlin，未链接 APK，未在设备上运行。P2-05 保持未完成。

1. 在已有工具链的环境执行 `bash scripts/build_p2_android.sh apk`，检查启动、离线切歌、拖动、
   歌词文件授权与取消、系统返回手势和旋转。强制重建 Activity，确认只有一个播放会话。
2. 音频文件选择与授权恢复仍需接入。

### 2026-12-24 Android 后台播放与返回动效（#17–#19，待真机验收）

Rune 在窗口停止时暂停所有内置播放器。Android 改由
[RplayerActivity 和 MediaPlayer](../../packaging/android/kotlin/RplayerPlayback.kt)
配合 [PlaybackService](../../packaging/android/kotlin/PlaybackService.kt) 播放。
仅 Android 引入 `jni`，通过[主线程桥接](../../apps/splayer/src/android.rs)复用原有队列、
在线解析和定时关闭逻辑。APK 体积差异未测。回退本次后台播放提交可恢复 Rune 播放路径。

- 分别播放内置样本与在线歌单，立即锁屏、回桌面、切换应用，跨曲目播放 30 分钟。
  核对锁屏和通知栏的曲名、暂停、继续、上下一曲及解锁后的歌词位置。
- 其他应用抢占音频焦点、耳机断开时应暂停。划掉最近任务应停止播放并移除通知。
  在解析中切歌或暂停，旧请求返回后不得抢播。旋转屏幕后只保留一个会话。
- 分别用返回键和侧滑返回关闭全屏播放器、抽屉、队列、二级页面，确认退出有过渡，
  取消手势保持原状。关闭应用动效或开启系统减弱动态效果后应直接收起。

### P2-01 Web 实测

2026-12-19 在 P1 同机上自测。使用 Node.js 24、Rust 1.100.0 和锁定提交。
[构建脚本](../../scripts/build_p2_web.mjs)仅在 `target/p2-web` 组装静态站点，
根路径复制原 Vue 产物，`/rune/` 使用独立的 [WASM 入口](../../apps/splayer/web/index.html)。
`wasm-bindgen-cli` 与 Cargo.lock 中的 0.2.129 匹配，工具和 Playwright 只装在 target 下。
wasm-bindgen 及其 CLI 使用 MIT 或 Apache-2.0 许可。playwright-core 采用 Apache-2.0，
仅用于自动化测试，两种工具均不随预览程序发布。

```sh
node scripts/generate_p0_samples.mjs
pnpm build
rustup target add --toolchain 1.100.0 wasm32-unknown-unknown
cargo +1.100.0 install wasm-bindgen-cli --version 0.2.129 --locked --root "$PWD/target/p2-tools" --bin wasm-bindgen
node scripts/build_p2_web.mjs
npm install --prefix "$PWD/target/p2-browser" --ignore-scripts --no-audit --no-fund playwright-core@1.59.1
node --test scripts/test_p2_web.mjs
pnpm exec vite preview --outDir target/p2-web --host 127.0.0.1 --port 14607 --strictPort
```

[Chromium 回归](../../scripts/test_p2_web.mjs)使用 Headless Shell 156.0.8078.4，
可通过 `CHROME_BIN` 指定。两个空上下文均保持首播前暂停。点击播放和暂停后禁网，
确认 WAV 请求失败，再从进度条左侧拖至 75%，实际到达 15,000 ms 并显示「余音慢慢散」。
恢复后越过 15,250 ms，断网换到 660 Hz 时旧音频已停，点击后新音频继续。
恢复网络再点击「返回 Vue 版」，验证根页面已挂载 Vue。

| 900 × 600，首次加载各一轮 | 禁用 WebGPU | 默认环境 |
| --- | ---: | ---: |
| 预览路径的响应体总字节数，含两首样本 | 24,004,230 | 24,004,230 |
| CPU 画布第一次 WebGL2 drawArrays 返回 | 247 ms | 449 ms |
| 辅助功能文本出现 low.wav 的首个 RAF | 295 ms | 543 ms |

接入 P3 离线包前，WASM 本身 21,915,150 字节。响应体按 Navigation/Resource Timing 的 encodedBodySize 求和，
不含协议开销。两个上下文都触发了 init 阶段的 GPU 回退。实际为 CPU 光栅化后使用 WebGL2
上传和绘制，并未启用另一套 WebGL2 渲染后端。首帧读数只表示提交绘制，屏幕呈现耗时未测。
[样本模块](../../apps/splayer/web/samples.js)保留两首 Blob URL 到文档销毁，未访问旧缓存，
程序离线启动未覆盖。P3-04 已另测持久化后的媒体恢复。

**Safari 27.2 部分通过。** 打开 `http://127.0.0.1:14607/rune/`，确认双语歌词与封面，
停掉预览服务后用 curl 确认 WAV 不可达。焦点移至播放按钮，按方向键逐次定位，
临时探针读到原生媒体 5、10、15 秒。空格首播后读到 15.05、17.22 秒，最终 20 秒。
页面被系统标记 hidden 时 RAF 暂停，恢复后显示末行和重播。指针操作返回 noWindowsAvailable，
未能复核 Safari 实际拖动。未开启远程自动化。回退时停止预览并使用原来的 `pnpm dev`。

### P2-02 iOS 编译与触摸自测

在同机 Xcode 27.3、SDK 27.3 上执行以下命令。先生成 P0-01 样本。

```sh
rustup target add --toolchain 1.100.0 aarch64-apple-ios-sim aarch64-apple-ios
bash scripts/build_p2_ios.sh sim
bash scripts/build_p2_ios.sh device
cargo +1.100.0 test --locked --release --workspace
```

[组装脚本](../../scripts/build_p2_ios.sh)调用锁定版本自带的 ios-app，使用 RuneIosSceneDelegate，
标识为 local.rplayer.prototype。两包的 Info.plist、PrivacyInfo.xcprivacy 均通过 plutil 校验，
xcrun vtool 确认最低版本 15.0、平台分别为 IOSSIMULATOR 和 IOS。Release 主程序各为
27,827,664 和 27,715,016 字节。产物在 `target/p2-ios/<target>/Rplayer.app`，未签发开发证书、
未安装或上传，删除验证目录即可回退。

Rune 主 crate 未转发 ios-media。仅在 iOS 直接启用同提交的 rune-media-av/ios-media，
使用已有 rune-objc 的 AVAudioSession 配置播放类别，两者沿用 Rune 的 MIT 许可。
验证包声明 audio 后台模式，点击播放后循环合成样本，支持换曲。macOS Runtime 在
393 × 852、安全区上 59 下 34 的输入中验证触摸预览到 15 秒和松手提交。
本机没有模拟器运行时或在线 iPhone。两种构建均未运行，需补测真机安全区、切歌、锁屏
30 分钟、来电中断、耳机拔出和返回前台对齐。运行时行为不从配置推断。

## P3　迁移共享核心与存量数据

- [x] **P3-01　队列与选曲。** 依赖 P1-05。移植 `queue.ts` 和 `candidate.ts` 的规则，
  测顺序、随机、单曲循环、FM、重复项和恢复原顺序。对照 P0-02 的快照。
- [x] **P3-02　换源与错误恢复。** 依赖 P3-01。区分选曲请求和同曲加载请求。
  A、B、C 按 C、A、B 完成时只接受 C。重复结束只推进一次，连续失败在 5 次或队列长度较小值处停止。
- [x] **P3-03　原生音源与代理。** 依赖 P3-02 及对应端 P2 结果。复用 `unm.rs`、`zh.rs`、
  `proxy.rs` 至 `crates/splayer-native`，分离 Tauri 生命周期。用本地服务验证 206、200、超时（504）、
  客户端断开与 `shutdown` 取消、连续 Range 跳转，保留 `src-tauri` 原命令兼容性。Windows/Linux
  实机回放仍在 P2-03/P2-04 跟踪。
- [x] **P3-04　缓存与预载。** 依赖 P0-03、P3-02。统一生成与查询键，验证来源隔离和换音质回退。
  有待执行任务时，14,999 ms 不下载，15,000 ms 只调度一次。切歌取消，断网能恢复离线包，并支持
  LRU 淘汰。共享规则、Web 预览包恢复与原生 `OfflineCacheStore` 均已验证。
- [x] **P3-05　曲库与标签。** 依赖 P1-05，可与 P3-01 独立进行。复用 `db.rs`、`cue.rs`、
  `scanner.rs`、`tag_editor.rs` 至 `crates/splayer-native`，显式传入数据库、取消标志与进度回调。
  在副本上验证重复扫描、取消重启（单次 `done` 事件）、标签读写、毫秒级 `mtime` 与 ID 一致性。
  300,000 ms 容器在 73,000 ms 切分后第二段长 227,000 ms。
- [x] **P3-06　账号与在线业务。** 依赖 P3-02。在 `splayer-core::netease` 中以脱敏响应覆盖
  扫码登录、失效判定、退出、搜索、收藏和歌单解析，保持与 Web 服务边界一致，导出与日志均不包含原始凭据。
  实际页面接线归入 P4-02。
- [x] **P3-07　歌词解析。** 依赖 P1-04。对照现有解析用例，验证 LRC、YRC、QRC、TTML、
  双语、背景声和时间偏移。错误输入退回行级歌词或纯文本，播放不中断。
- [x] **P3-08　迁移与回退。** 依赖 P3-01、P3-04、P3-05、P3-06。`splayer-native::migration`
  以只读方式打开旧 `library.db` 副本，按规格第 5 节处理队列（兼容旧 Track 与 PlaybackQueueItem）、
  `splayer_config`（保留未知字段、剥离凭据）与离线键。已验证中断丢弃、两次导入幂等、旧库可继续打开、
  回退冷启动 `autoPlay: false` 与试用期数据单独导出。实际桌面切换演练在 P5-02 进行。

### P3-01、P3-02、P3-04 共享规则自测

2026-12-19 在 P1 同机、`a484fb2` 工作树上复测。执行
`cargo +1.100.0 test --release --locked --workspace`，共 24 项通过，其中时钟 7 项、
歌词与指针/触摸 3 项、队列 7 项、加载 4 项、缓存 3 项。此时核心生产依赖只有标准库。
读取 P0-02 的集成测试单独使用已有的 serde_json。

- **队列**　[实现](../../crates/splayer-core/src/queue.rs)与[测试](../../crates/splayer-core/tests/queue.rs)
  验证首尾回绕、手动切换、单曲结束重播、FM 优先、预载过滤、洗牌重排和编辑。
  洗牌只保存下标，重复项的上下文随各自的位置移动。旧版取消洗牌按 trackId 找第一项，
  新版从 C 取消洗牌仍定位到 C。随机数和 DJ 过滤由宿主传入。断网查找排除刚失败的项。
- **加载**　[实现](../../crates/splayer-core/src/requests.rs)和[回放](../../crates/splayer-core/tests/requests.rs)
  直接读取 P0-02 中的选曲、加载、错误、结束和冷启动选中项。按 C、A、B 完成时只有 C 被接受。
  过期错误不再把 C 切回 A。请求 4 的三次结束只推进至 B，间隔 600 ms 的回调也无效。
  同曲换源保留选曲号，旧尝试失效。远端过期允许重解析一次。候选源耗尽后等待 1,000 ms，
  确认未切歌才推进。连续失败在队列长度和 5 中较小者处停止。此处验证决策，真实在线解析、
  队列持久化和多曲播放器接线仍在后续任务中。
- **缓存**　[键与调度](../../crates/splayer-core/src/cache.rs)及[测试](../../crates/splayer-core/tests/cache.rs)
  优先查精确四段键。网易云缺失时，在同 ID 内依次试 hi-res、hires、lossless、hq、exhigh、
  sq、standard、lq，跳过请求档。这一顺序是原型暂定策略。不同平台或服务器绝不互相回退。
  字段含冒号时拒绝生成有歧义的键。14,999 ms 不触发，15,000 ms 只取一次任务，切歌或换源取消旧任务。

**离线包验证**　按 P2-01 重新构建并运行 `node --test scripts/test_p2_web.mjs`。
两轮均确认暂停拖到 15 秒未落盘，恢复播放后在独立的 `rplayer-preview/samples` 中写入
`p0-v1`，包含两份各 960,044 字节的音频 Blob、两张封面和两份四行时间轴。
重新加载程序时阻断这六份样本请求，实际请求数为零，原生媒体时长为 20 秒，初始暂停，
点击后读数超过 250 ms。预览只验证合成样本的整包恢复，启动时预先加载两首，15 秒控制落盘。
尚未把在线下载、换源和旧离线库接入新宿主。页面程序本身仍需可用。回退时关闭预览，
可单独移除本机该来源的 rplayer-preview 数据库。原 Vue 和 Tauri 继续使用各自的入口与原有数据。

**接入离线包后复测**　WASM 为 21,917,575 字节。按 P2-01 相同口径，禁用 WebGPU 和默认配置
各测一轮，两轮初次加载的响应体均为 24,006,928 字节，首次 WebGL2 绘制提交分别为 239 和
240 ms。macOS release 可执行文件为 32,467,888 字节。工作区格式检查、macOS 和 WASM
Clippy、旧版 Web 基线 6 项和 Tauri 库测试 1 项均通过。iOS 模拟器和设备包重新构建通过，
仍未运行。

### P3-07 歌词解析与原生文件回退

2026-12-19 在同机工作树测试。[共享解析器](../../crates/splayer-core/src/lyrics/mod.rs)
使用毫秒时间轴。原生原型优先读取 P0 JSON，再按 TTML、YRC、明文 QRC、LRC 顺序取第一份非空文本。
可附加同名 `.trans.lrc` 和 `.roma.lrc`。文件按 UTF-8 读取，单个文件上限暂定 4 MiB。
Web 预览仍从样本包读取 JSON。关闭原型即可回退，外部歌词仅读取。

对照 [TypeScript 用例](../../src/utils/lyric/parse.spec.ts)运行
`cargo +1.100.0 test --release --locked -p splayer-core --test lyrics`。
[6 项测试](../../crates/splayer-core/tests/lyrics.rs)通过，覆盖多时间标签、空行、ESLRC
末尾标签、300 ms 翻译与音译对齐、占位过滤、正负偏移、YRC 和 QRC 绝对时间、TTML
行内翻译与背景声、损坏输入回退。正偏移使歌词提前。原型尚未开放偏移设置，默认 0。
当前只显示主行及其翻译。TTML 验证限于行、逐字 span 和行内角色，未覆盖扩展元数据中的独立译文。

生成 P0 样本后执行 `cargo +1.100.0 run --locked --release -p splayer --example playback_check -- --lrc`。
测试在临时目录写入损坏的 JSON 和尾句带错误标签的 LRC。首次因系统隐藏窗口，等待画面切换超时。
保留原有可见窗口验收，另在此模式检查已载入的时间轴。再次实测连续定位到 6 秒和 15 秒，
媒体与时钟均停在 15,000 ms，命中第四行，恢复播放后分别为 15,320 和 15,322 ms。
窗口隐藏期间画面保持在第一行，本次只确认回退、选行和播放连续性。

原型原先只读 JSON，无法解析带命名空间、嵌套背景声和实体引用的 TTML 测例。将已有 serde
移至共享核心，增加 roxmltree 0.21.2（MIT 或 Apache-2.0），只启用 std，禁用 DTD。
共享核心可在原生和 WASM 编译。用 `cargo +1.100.0 tree --locked -p splayer-core -e features`
确认复用 memchr，`cargo +1.100.0 tree --locked -d` 在本机目标未报重复版本。

| P3-07 前后对比，字节 | 接入前 | 接入后 |
| --- | ---: | ---: |
| macOS release 可执行文件 | 32,467,888 | 32,584,896 |
| iOS 模拟器可执行文件 | 27,827,664 | 27,977,600 |
| iOS 设备可执行文件 | 27,715,016 | 27,847,432 |
| Web WASM | 21,917,575 | 21,918,809 |

表内差异包含解析器、文件加载与行选择改动。工作区 30 项测试、格式、macOS 和 WASM Clippy、
Chromium 两种配置、旧版 Web 6 项和 Tauri 库测试 1 项均通过。两种 iOS 包仅验证构建。

### P3-03、P3-04、P3-05、P3-06、P3-08 原生抽取与核心迁移验证

2026-12-19 在 macOS 27.2.1 arm64、Rust 1.100.0 上自测。新增
[`crates/splayer-native`](../../crates/splayer-native/Cargo.toml) 复用 `src-tauri` 既有依赖版本，
`src-tauri` 通过路径依赖保持原有命令名、事件名、应用标识与兼容封装，继续保留独立 workspace 与 `Cargo.lock`。

```sh
cargo +1.100.0 clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo +1.100.0 check --locked --target wasm32-unknown-unknown -p splayer-core
cargo +1.100.0 test --locked --release --workspace
cargo +1.100.0 test --manifest-path src-tauri/Cargo.toml --lib
cargo +1.100.0 check --manifest-path src-tauri/Cargo.toml --all-targets
pnpm build
```

- **P3-03 原生音源与代理**　[`proxy.rs`](../../crates/splayer-native/src/proxy.rs) 与
  [`unm.rs`](../../crates/splayer-native/src/unm.rs) 剥离 Tauri 运行时和全局代理端口状态，
  通过 `watch` 通道支持优雅关闭与流取消。[`proxy_and_unm.rs`](../../crates/splayer-native/tests/proxy_and_unm.rs)
  3 项本地测试覆盖 200、`video/mp4 → audio/mp4` 规范化、连续 Range 206 跳转、HEAD/OPTIONS、
  403/416 透传、400/404、504 超时、客户端断开取消和 `shutdown` 中止挂起请求，以及 `unm` 清洗与质检。
- **P3-04 缓存与预载**　[`offline_cache.rs`](../../crates/splayer-native/src/offline_cache.rs)
  复用 `splayer_core::cache::{Source, take_due}` 实现原子写入离线包（音频、封面、歌词）、
  四段键隔离、网易云同 ID 音质回退、LRU 淘汰与可取消下载。
  [`offline_cache.rs` 测试](../../crates/splayer-native/tests/offline_cache.rs)验证 14,999 ms 不触发、
  15,000 ms 仅请求一次、切歌取消不留残缺包、重启存储后仍可离线读取。
- **P3-05 曲库与标签**　[`scanner.rs`](../../crates/splayer-native/src/scanner.rs) 显式传入
  数据库连接、封面目录、取消标志和进度回调，保证正常完成或中途取消均只发一次 `done`。
  同时修正 `tag_editor::write_tags_and_refresh` 写回毫秒级 `mtime`（对齐 `scanner`），
  并在增量扫描跳过容器时补读库中容器时长以保留 CUE 末轨时长。
  [`library_and_tags.rs`](../../crates/splayer-native/tests/library_and_tags.rs) 与 CUE 单元测试
  （共 3 项）在临时副本上全部通过。
- **P3-06 账号与在线业务**　[`netease.rs`](../../crates/splayer-core/src/netease.rs)
  在零平台依赖的 `splayer-core` 中实现脱敏扫码/登录态、显式 301/登录失效判定（不误清 5xx 会话）、
  退出、搜索、喜欢列表与歌单详情解析及 `redact_cookie`。[`tests/netease.rs`](../../crates/splayer-core/tests/netease.rs)
  2 项通过，并通过 `wasm32-unknown-unknown` 编译检查。
- **P3-08 迁移与回退**　[`migration.rs`](../../crates/splayer-native/src/migration.rs)
  以只读方式打开旧 `library.db` 副本，经临时目录校验曲目 ID、CUE 起止点与 `playlist_tracks` 关联后原子切换。
  [`tests/migration.rs`](../../crates/splayer-native/tests/migration.rs) 验证中断丢弃、两次导入幂等、
  旧库仍可正常读取、混合队列兼容、保留未知配置字段、剥离凭据、冷启动/回退 `autoPlay: false` 及试用期导出。

本轮验证结果：根 workspace **40 项 Release 测试全部通过**（`splayer` 3、`splayer-core` 29、`splayer-native` 8），
工作区 Clippy 零警告，`splayer-core` WASM 检查通过，`src-tauri` 库测试（原 CUE 单测已随代码迁至 `splayer-native`）与
全目标检查通过，`pnpm build`（8.61 s）通过。

**仍待外部设备或后续阶段完成**：P2 的 Safari 指针拖动、iOS 真机/模拟器运行、Windows/Linux/Android 实机验证、
P4 共享 UI 与各端集成、P5 候选版本发布与回退演练。

## P4　补齐产品体验

- [x] **P4-01　共享组件与布局。** 依赖 P1-04、P3-01。[`ui.rs`](../../apps/splayer/src/ui.rs) 统一主题（深浅切换）、封面、歌曲行、进度条、导航与弹窗，组合桌面/平板/手机响应式断点与安全区。经 Rune Runtime 验证触屏安全区、拖动预览/松手定位、弹窗关闭与中英文切换。
- [x] **P4-02　主要页面。** 依赖 P4-01、P3-05、P3-06、P3-08。[`pages.rs`](../../apps/splayer/src/pages.rs) 贯通引导、曲库（万首虚拟窗口切片）、搜索、歌单、队列、历史与设置入口，附 21 个旧版页面完整迁移清单（在线 API 实时接线与推荐首页等标记延期）。
- [x] **P4-03　全屏播放器。** 依赖 P4-01、P3-07。[`color.rs`](../../apps/splayer/src/color.rs) 与 [`lib.rs`](../../apps/splayer/src/lib.rs) 完成全屏视图、双语逐字高亮、动态主色采样与静态/流体背景开关（默认关闭动效以省电），`1225e53` 补齐浅色封面遮罩校验与按曲目显示来源/音质。独占可见 5 分钟能耗与帧间隔基准仍待后续补测（见[全屏采样记录](p4-full-playback.jsonl)）。
- [x] **P4-04　桌面集成。** 依赖 P4-01、P3-02 和该端实测。[`desktop.rs`](../../apps/splayer/src/desktop.rs) 实现统一队列与多窗口订阅中心，验证反复开关浮窗与隐藏/显示主窗口无重复订阅、无隐藏态高频帧推送、无重复切歌。[原生托盘](../../apps/splayer/src/tray.rs)通过 Rune `desktop-shell` 接入，macOS 已打包。[`hotkeys.rs`](../../apps/splayer/src/hotkeys.rs)（`2eaeb89`）已接入默认关闭的五组全局播放快捷键与冲突回滚。Windows 与 Linux 尚待运行验证。
- [ ] **P4-05　移动端集成。** 依赖 P4-01、P3-02 及对应移动端 P2 通过。接入系统媒体控制、
  后台播放和文件权限。锁屏切歌后前台曲名、歌词与位置一致。
- [x] **P4-06　Web 集成。** 依赖 P2-01、P3-04、P4-01。[`web.rs`](../../apps/splayer/src/web.rs) 与
  [`samples.js`](../../apps/splayer/web/samples.js) 接入 MediaSession 状态同步与 `storageEstimate()` 配额查询，
  经 Chromium 双配置复测首播、断网拖动、切歌、离线包恢复与返回 Vue 版。

### P4 本机验收与候选包体记录

下表保留早期 P4 基线。后续[品牌版自测](rplayer-brand.md#本机交付记录)为 74 项 Release 测试通过，
Clippy 有 19 条警告。当前 macOS 未精简的 Release 程序为 49,120,464 字节，Web WASM 为
28,341,968 字节。期间还加入账号与原生服务，差值不能单独归因于图标或主题。

2026-12-19 在 macOS 27.2.1 arm64、Rust 1.100.0 上验证，不新增 Cargo 依赖，
`cargo +1.100.0 tree --locked -p splayer -d` 无重复版本。

| 指标 | 结果 |
| --- | --- |
| 根 workspace Release 测试 | **45/45 通过**（`splayer` 8、`splayer-core` 29、`splayer-native` 8） |
| 工作区 Clippy（`-D warnings`） | 零警告通过 |
| 旧版 Web 基线 `scripts/test_p0_*.mjs` | **6/6 通过** |
| 旧版 `src-tauri` 库测试 | 通过 |
| Chromium `scripts/test_p2_web.mjs` | 禁用 WebGPU：首帧 323 ms / 绘制 275 ms；默认：首帧 246 ms / 绘制 254 ms；响应体 24,137,132 字节 |
| macOS `target/release/splayer` | 32,721,616 字节（较 P3-07 增加 136,720 字节） |
| Web `target/p2-web/rune/splayer_bg.wasm` | 22,047,048 字节（较 P3-07 增加 128,239 字节） |

**当前仍阻塞于外部环境或授权的项**：Safari 指针拖动、iOS 模拟器运行时/真机、Windows / Linux / Android 实机测试、
P2-06 跨端汇总、P4-05 移动端集成、独占可见 5 分钟前台性能基准，以及 P5-01/02/03 正式候选签名与发布。

## P5　按平台发布与回退

- [ ] **P5-01　生成候选版本。** 对本端适用的 P2、P3、P4 项逐项核对，附版本、依赖、许可、
  包体、性能对照、缺陷及回退方式。仓库公开不等于已发布可安装客户端。
- [ ] **P5-02　演练切换。** 依赖 P5-01。先在 macOS 独立目录验证全新安装、旧版升级、
  导入中断和回退。其他端按相同清单执行。出现数据损坏、双重播放或无法回退时停止该端发布。
- [ ] **P5-03　分端发布。** 依赖本端 P5-02。明确发布版本与授权后再签名或部署，
  留存上一版本、校验值和变更说明。新原生移动端首次发布无旧安装包时，保留可用 Web 入口。
  旧客户端退役另行决定。

### 每项任务的完成记录

记录任务编号、提交或版本、设备与工具链、复现步骤、预期与实测结果、证据位置、遗留问题和回退方式。
若任务仅完成编译或缺少真机，在对应条目写明下一步，保持未勾选。

### 2026-12-21 本机验证与候选复核

macOS 27.2.1 arm64，Rust 1.100.0，Node.js 24。本地提交涵盖 `00ce619`（清零 14 条 Clippy 警告）、
`1225e53`（B08 对比度与曲目来源/音质标签）、`2eaeb89`（默认关闭的桌面全局播放快捷键与冲突回滚）、
`ac85aa9`（收藏歌手热门歌曲分页、专辑曲目详情与窄屏搜索占位词）、
`8a6987c`（缺少 `HOME` 时 `rplayer_data_dir()` 回退至 `std::env::home_dir()`）。

| 检查项 | 结果 |
| --- | --- |
| `clippy --locked --release --workspace --all-targets -- -D warnings` | 通过（0 警告） |
| `cargo +1.100.0 test --locked --release --workspace` | **113/113 通过**（`splayer` 70、`splayer-core` 30、`splayer-native` 13；0 失败、0 忽略） |
| macOS 安装与升级回退 | `bash scripts/install_macos_app.sh` 已安装并启动 `8a6987c` 到 `/Applications/Rplayer.app`（保留 `/Applications/SPlayer.app`）。隔离目录演练 `Rplayer-8a6987c-macos-arm64.zip`（SHA-256 `f5fc4f49ad9426f46cfa31d97d41868921326bf2faffcbcfbcdf107869e77984`）通过全新安装、从上一版升级（保留 `preferences.json`）及回退，均通过 `codesign --verify --deep --strict` |
| Windows 交叉构建与包校验 | Zig 0.14.1 + LLD 构建 `x86_64-pc-windows-gnu` Release 通过（LLD 提示忽略两项链接选项）；测试 ZIP 中 `Rplayer.exe` 与 NSIS 安装器图标组各 10 帧均与 ICO 一致。待 Windows 实机验证 |
| iOS / Android 构建检查 | `aarch64-apple-ios` 与 `aarch64-apple-ios-sim` 未签名 Release 包及 plist 检查通过；`aarch64-linux-android` `cargo check` 通过。缺签名证书、模拟器运行时及 `adb`，未运行 |
| Web 与 B09 回归 | `scripts/test_p2_web.mjs` **2/2 通过**（离线首播、拖动、切歌、缓存恢复、返回 Vue 版，以及 4 种尺寸 × 3 组主题/强调色/语言共 24 张截图）。Safari 可显示歌词，指针拖动被自动化工具拦在窗口定位（`noWindowsAvailable`） |
| 全屏播放采样 | [p4-full-playback.jsonl](p4-full-playback.jsonl) 记录 122 个采样点（前台 61 个仅 4 个可见，受窗口遮挡影响，计 2,246 个呈现间隔、P95 8.4 ms；隐藏 60 个，音频从 307,007 播至 602,009 ms 且 0 呈现间隔；恢复 1 个可见，位于 607,011 ms、523 个间隔）。前台能耗与帧间隔结论继续暂缓 |

**仍待外部环境或人工确认**：T15 网易云 App 实扫登录与重启保留、macOS 菜单栏图标实际点击恢复、
独占可见 5 分钟前台性能复测、Safari 指针拖动、Windows / Linux / iOS / Android 真机验收，以及推送与分端发布授权。
