# Rplayer 开放 issue 任务表

2026-12-21 核对 [GitHub 开放问题](https://github.com/2716190547/Rplayer/issues?q=is%3Aissue%20is%3Aopen)及评论，基于 [main 的 ba92ad6](https://github.com/2716190547/Rplayer/tree/ba92ad61b3d0f2eca032b44418ed68391803f3d6)。
共 2 个 bug、9 个 enhancement。以下为建议顺序，沿用[阶段任务表](rust-rune-tasks.md)的勾选方式，完成后附测试或设备记录。
未指明目录的 Rust 文件位于 [apps/splayer/src](../../apps/splayer/src/)。

**四批 T01–T19 已开发。** T07、T09 待 Windows 实机验收，T12、T19 待 iOS 和 Android 真机验收，T15 待网易云音乐 App 实扫及登录态重启验证。

| 交付内容 | GitHub 来源 | 任务及先后关系 |
| --- | --- | --- |
| 红心列表与操作 | [#5](https://github.com/2716190547/Rplayer/issues/5) | T01 → T02，T03 可选 |
| 顶栏与主题 | [#8](https://github.com/2716190547/Rplayer/issues/8)、[#10](https://github.com/2716190547/Rplayer/issues/10)、[#9](https://github.com/2716190547/Rplayer/issues/9) | T04、T06 |
| 封面提示与开合动画 | [#4](https://github.com/2716190547/Rplayer/issues/4)、[#11](https://github.com/2716190547/Rplayer/issues/11) | T05、T11。两单共用 T05 |
| Windows 窗口 | [#2](https://github.com/2716190547/Rplayer/issues/2) | T04 后做 T07 |
| 安装包图标与应用内 Logo | [#3](https://github.com/2716190547/Rplayer/issues/3)、[#7](https://github.com/2716190547/Rplayer/issues/7) | T08 → T09，T10 独立 |
| 移动端悬浮导航 | [#6](https://github.com/2716190547/Rplayer/issues/6) | T12 |
| 扫码登录 | [#1](https://github.com/2716190547/Rplayer/issues/1) | T13 → T14 → T15 |
| 歌曲评论 | [#4](https://github.com/2716190547/Rplayer/issues/4) | T16 → T17 → T18，T19 依赖 T16 和 T18 |

## 第一批　修正红心状态

- [x] **T01　统一计数和列表来源。** 首页与侧栏按来源和曲目 ID 去重汇总。两种来源的同 ID 曲目分别计数。本地列表只展示曲库中命中本地红心的行，在线列表过滤重复和过期详情。副标题显示当前列表行数，在线详情不全时同时显示总数。已加载的在线详情可通过虚拟滚动全部浏览。
- [x] **T02　解耦喜欢操作与页面切换。** 播放条、托盘和全屏操作保留所选 Tab。首次登录选中在线，退出后返回本地。同步失败只撤销对应操作，保留后续点击。
- [x] **T03　可选，支持行尾红心独立点击。** 曲目播放区与红心是并列按钮。点红心只操作目标行，点播放区仍可播放。已单独提交。

## 第二批　顶栏、Windows 与品牌

- [x] **T04　一次清理两个重复入口。** 在 `views_shell.rs::top_header` 移除 `header-layout`、`toggle-fullscreen` 及对应显示条件。
  更新 `lib.rs` 中依赖旧按钮的测试。设置页三种布局即时生效，桌面封面、移动迷你条、首页和 `f` 仍可进入播放器，收起按钮和 `Esc` 可返回。
- [x] **T05　合并 #4 和 #11 的 Hover 工作。** 在 `bar-open-full` 加同圆角暗色遮罩、居中白色对角展开图标和轻微放大。优先用 Rune [El::help](https://github.com/anomalyco/rune/blob/4434ae9f6e82bdee833be66cec7bae3db52e33b3/crates/rune-el/src/el/help.rs) 为封面、播放条和全屏关键操作提供中英文提示，保留无障碍 label。
  检查明暗封面、移出复位、键盘焦点和触屏点击。遮罩不拦截点击，触屏轻点即可展开。
- [x] **T06　主题三态。** 在 `ui.rs`、`icons.rs`、`views_shell.rs` 按 `ThemeMode` 显示系统、太阳、月亮图标。按“跟随系统 → 浅色 → 深色 → 跟随系统”循环。
  设置页与顶栏双向同步，提示和 label 说明当前模式与下一步。系统变色时只有跟随模式响应，图标仍代表跟随系统。
- [ ] **T07　接入并验证 Windows 融合标题栏（已接入，待实机）。** 锁定的 [Rune Titlebar](https://github.com/anomalyco/rune/blob/6e57ad774e94b3409cd24ba138678b43e7e9ff5a/crates/rune-el/src/window/titlebar.rs) 默认提供 Windows 控制按钮。
  在 `main.rs` 启用，`lib.rs::view` 读取 `cx.chrome_insets()`，仅给普通、紧凑和沉浸顶栏预留控制区。先验证内置按钮，发现具体缺口再补适配。
  Windows 实测无重复标题栏，最小化、最大化与还原图标、关闭红色悬停、拖动、双击、贴靠、边缘缩放正常，搜索框和头像可点击。回归浅深色、窄窗和 macOS 红绿灯，保留 Linux 原有窗口策略。
- [x] **T08　调整 Windows 图标留白。** 从 `scripts/generate-brand-assets.mjs` 派生标准和小尺寸图稿，用 0.78 与现有 Dock 的 36/44 比较实际尺寸和视觉重心。
  在 `scripts/package-app-icons.mjs` 中单独指定 Windows 来源，重建 ICO。补充 `scripts/test_brand_assets.mjs` 对留白和居中的检查，原稿摘要、托盘及其他平台产物无意外变化。
- [ ] **T09　核实 Windows 实际使用的图标（已核对包内资源，待实机）。** [NSIS 脚本](../../packaging/windows/rplayer.nsi)明确引用安装器和快捷方式图标。分别从安装版快捷方式和 ZIP 内的 EXE 启动，核对窗口、任务栏及固定后重启的图标，缺失时补 EXE 资源或窗口设置。
  以 16、24、32 px 截图验收清晰度与留白。与 T07 合测时检查融合后仍显示图标的位置。
- [x] **T10　仅为应用内 Logo 着色。** 已按 #7 修订[应用内标识规则](rplayer-brand.md)，安装包、官网、原稿保留默认配色。
  `brand.rs` 仅替换中间主叶，保留两侧墨色和字标。缓存须有上限，避免每帧解析 SVG。更新固定蓝色断言，检查折叠、展开、设置和引导页的默认蓝、手选色、封面色、浅深色对比与连续切歌。

## 第三批　播放器与移动端

- [x] **T11　联动播放器开合动画。** 在 `lib.rs::view` 复用 `shell-content` 与 `fullscreen-overlay`。展开时底页略缩暗、播放器上滑覆盖，收起时反向恢复，完成后释放隐藏列表。
  用 Runtime 检查中间帧、结束帧、快速反向操作和移动竖屏，关闭 `motion_enabled` 或系统减弱动态效果时跳过大幅动效。播放位置连续，隐藏页不拦截点击。
- [ ] **T12　悬浮 Dock 与滚动安全区（已开发，待真机）。** 调整 `mobile_shell`、`mobile_tab_bar`、`mobile_player_bar` 和 `views_pages.rs::page_content`，统一两栏边距、圆角、明暗背景和阴影，选中项用滑动胶囊。
  底部安全区和键盘高度仅计入一次。若内容延伸至栏下，增加等量滚动留白。验证四个入口、抽屉、末行完整可点、横竖屏、键盘和系统返回，分别记录 iOS 与 Android 真机结果。

## 第四批　账号和评论

[account_sync.rs](../../apps/splayer/src/account_sync.rs) 在桌面端处理账号同步和独立扫码任务。桌面、iOS 和 Android 共用匿名搜索、在线曲目解析和只读评论请求，Web 保留离线模式。

- [x] **T13　验证扫码会话。** 复用 `splayer-core::netease::QrStatus` 和 [NeteaseClient](../../crates/splayer-native/src/netease_client.rs) 已有的取码与检查方法。
  使用隔离的扫码会话，覆盖仅响应头、仅响应体、两者都有、803 缺凭据和旧会话残留。仅当前扫码确认且凭据有效时允许提交，事件和日志不得包含原始 Cookie。
- [x] **T14　接入可取消的轮询。** 在 `account_sync.rs` 和 `lib.rs` 增加取码、刷新、取消、状态回传。避免在串行命令循环里等待整个扫码过程。
  模拟 801 等待、802 待确认、800 过期、803 成功及断网。刷新、切换方式、关闭、退出后旧请求不得写入账号。成功仅持久化并同步一次，保存失败明确提示。
- [ ] **T15　完成登录弹窗（已开发，待实扫）。** 在 `views_pages.rs::ModalKind::Login` 提供扫码、Cookie 和旧版导入。二维码可扫描，状态可读，过期可刷新，失败可重试。
  用网易云 App 实扫确认，同步用户资料与红心后重启验证登录态，回归两条旧路径。未接入服务的平台避免无限等待。
- [x] **T16　定义评论数据与分页。** 在 `crates/splayer-core/src/netease.rs` 建立热评、最新、作者、头像、正文、时间、点赞数、总数和翻页信息，在 `splayer-native` 接入只读请求。
  用脱敏样本核实接口、登录要求和翻页规则，覆盖空页、重复项、缺字段、末页及失败重试。
- [x] **T17　隔离评论请求。** 在 `account_sync.rs` 和 `lib.rs` 按歌曲、请求编号和页位置接收结果。打开时按需加载，追加失败保留已有内容，切歌后丢弃旧响应。加载评论期间可正常切歌，本地曲目不发请求。
- [x] **T18　接入宽屏和竖屏评论面板。** 在 `views_shell.rs::full_player` 提供歌词、评论、队列互斥切换，保留普通页面的 `queue_open` 抽屉行为。
  验证热评、最新、加载更多、空态、失败重试、本地提示、`q` 与返回操作。切面板不重置播放，切歌不串评论。#4 同时验收 T05。
- [ ] **T19　补齐移动端评论请求并实测（已接入，待真机）。** 先确认移动端能从当前在线曲目取得网易云歌曲 ID，再依据 T16 的接口要求，在 iOS、Android 接入评论读取及取消。分别验证真机在线曲目首屏、翻页、切歌和断网恢复。桌面缩窄窗口只能验证布局，移动联网另记结果。

## 验收记录

每项记录提交、平台、测试结果和未测范围。按改动选择验证命令。

- Rust 逻辑与 Rune Runtime 使用 `cargo +1.100.0 test --locked --release --workspace`，首次运行先执行 `node scripts/generate_p0_samples.mjs`。
- 品牌生成与资源校验使用 `node --test scripts/test_brand_assets.mjs`，按[品牌资源说明](rplayer-brand.md)准备工具依赖。
- 桌面代码构建验证通过后按仓库约定执行 `bash scripts/install_macos_app.sh`。Windows 窗口和图标、移动安全区、扫码与真实网络请求分别保留对应环境的脱敏验证记录。

### 2026-12-21　第一批 · [#5](https://github.com/2716190547/Rplayer/issues/5)

macOS 27.2.1 arm64，运行 `cargo +1.100.0 test --locked --release --workspace`，90 项通过，0 项失败，0 项忽略。

| 任务 | 本地提交 | Rust 与 Rune Runtime 验证 |
| --- | --- | --- |
| T01 | `1d9b68c` | 未登录、本地 1 首在线 0 首、同 ID 跨来源、重复和过期详情、新返回的空红心列表、切页总数。135 个在线 ID 只加载 121 首详情时，390 × 844 视口显示两项数字并可滚到第 121 首。 |
| T02 | `1d9b68c` | 在本地 Tab 操作在线歌曲，反向再测。播放条、托盘命令和全屏均保留 Tab。验证登录、退出、连续点击和失败回滚后歌单与播放状态一致。 |
| T03 | `17bfcb3` | 排序后点行尾红心保留当前曲目与队列，点播放区切到目标曲目。窄屏模拟触摸可取消本地红心。连续取消两首在线红心，第一首失败仅恢复第一首。 |

已执行 `bash scripts/install_macos_app.sh` 并重启 `/Applications/Rplayer.app`。签名、安装副本与进程检查通过，保留 `/Applications/SPlayer.app`。
在线操作使用离线样本和模拟同步结果，未用真实网易云账号写入红心。未在 Windows、Linux、移动真机或 Web 上实测。

### 2026-12-21　第二批 · 顶栏、Windows 与品牌

macOS arm64 自测。运行 `cargo +1.100.0 test --locked --release --workspace`，94 项通过，0 项失败，0 项忽略。品牌资源 6 项、Chromium 预览回归 1 项通过。改动文件通过 rustfmt、Prettier 检查。工作区 Clippy 仍有 14 条已有警告，涉及账号处理、字符串转换、条件嵌套和 UI 参数数量。

| 任务 | 本地提交 | 验证结果 |
| --- | --- | --- |
| T04 | `a87a4b3` | 顶栏移除布局和全屏按钮。设置页依次切到通高侧栏、悬浮 Dock、默认布局。Runtime 覆盖首页、播放条封面、迷你条、`f`、收起与 `Esc`。 |
| T05 | `a87a4b3` | 中英文提示与 label、鼠标移入移出、Tab 焦点和模拟轻触通过。Chromium 使用纯黑、纯白和离线样本封面，检查白色展开图标、圆角遮罩和复位。 |
| T06 | `a87a4b3` | 顶栏按系统、浅色、深色循环，设置页可反向切换。Runtime 切换系统深浅时核对生效外观和模式图标。 |
| T07 | `a87a4b3` | Rune 接管 Windows 标题栏，Linux 保留原窗口策略。Runtime 在 390、768、820、1240 px 下模拟右侧 138 px 和左侧 76 px 控制区。验证搜索输入、账号、队列、沉浸顶栏。390 px 菜单关闭按钮原有 22 px 重叠，调整抽屉起点后回归通过。 |
| T08 | `e5534ed` | 对比 Dock 的 36/44 与 Windows 的 0.78。小图 16、20、24 px 的主体四边分别留 4、5、6 px。十帧 ICO 及干净目录重建通过，原稿、托盘和其他平台图标无变化。 |
| T09 | `e5534ed`、`a87a4b3` | EXE 使用图标组 1，Rune 在窗口创建前指定该组。逐帧核对测试 ZIP 中 EXE 与 NSIS 安装器的图标，均与 ICO 一致。 |
| T10 | `a87a4b3` | 栅格测试核对标识比例、两侧和字标原色、主叶对比度及位图复用。Chromium 浅深外观检查手选绯红、侧栏收展、关于页，切到封面色后连续切歌检查蓝橙变化与引导页。 |

- 执行 `bash scripts/install_macos_app.sh` 重新安装并启动 `/Applications/Rplayer.app`，签名、安装副本及进程检查通过。保留 `/Applications/SPlayer.app`。
- Windows 的 `x86_64-pc-windows-msvc` 仅做 `cargo check --all-targets`，本机缺少 MSVC C 头文件，设置 `LIBSQLITE3_SYS_USE_PKG_CONFIG=1` 跳过内置 SQLite 的 C 编译。另用 Zig 0.14.1 与 LLD 在本机交叉构建 `x86_64-pc-windows-gnu` Release，包含内置 SQLite，LLD 提示忽略两项链接选项。测试用 ZIP 与 NSIS 安装器在 `target/batch2-package/target/packages/`，未发布。
- T07、T09 仍需在 Windows 实测标题栏、窗口按钮、拖动、双击、贴靠、缩放及快捷方式、任务栏固定和重启。未在 Linux 或移动真机上验收。Chromium 156 使用 CPU 光栅化回退，离线播放、拖动、切歌和返回 Vue 通过。

### 2026-12-21　第三批 · 播放器与移动端

本地提交 `4a2dbef`，macOS arm64 自测。`cargo +1.100.0 test --locked --release --workspace` 共 99 项通过，0 项失败，0 项忽略。改动的 Rust 文件通过 rustfmt 检查，工作区 Clippy 保留上一批的 14 条警告。

- **T11**　Rune Runtime 验证桌面开合中间帧、结束帧、竖屏连续反向操作、隐藏 Tab 不响应、底页列表释放和进度比例。应用关闭动效或系统开启减弱动态效果时跳过缩放和上滑。Chromium 156 浅深两种外观下，触屏从曲库展开播放器再按 `Esc` 收起，同一个音频元素的播放时间持续增加，无暂停或跳转。Web 离线播放回归通过。
- **T12**　两栏共用背景、阴影和圆角。列表只伸入迷你播放条顶部 24 px，修正横屏按行定位时末行被遮住约 25 px 的问题。Runtime 在 390 × 844、720 × 375 和弹出 320 px 键盘的 360 × 640 视口下，验证万首曲库定位末行、滚到底和触摸末行红心。四个入口、胶囊滑动、菜单与队列抽屉、系统返回通过。旋转后若可用高度小于 238 px，暂时隐藏 Dock，收起键盘后恢复所选项。Chromium 另检查浅深色横竖屏布局。
- **macOS**　执行 `bash scripts/install_macos_app.sh` 后，签名、安装副本与进程检查通过，已重启 `/Applications/Rplayer.app`，保留 `/Applications/SPlayer.app`。
- **iOS**　`bash scripts/build_p2_ios.sh device` 和 `sim` 均通过未签名 Release 构建和包检查。iPhone 离线，本机没有可用模拟器，未运行。
- **Android**　`bash scripts/build_p2_android.sh check` 通过 ARM64 编译检查。本机未找到 `adb`，未在设备上运行。两端仍需真机验证安全区、横竖屏、键盘、触摸和返回行为。

### 2026-12-21　第四批 · 扫码登录和歌曲评论

本地提交 `76fc4d4`，macOS arm64 自测。`cargo +1.100.0 test --locked --release --workspace` 共 107 项通过，0 项失败，0 项忽略。工作区 Clippy 保留此前 14 条警告。未推送或发布。

- **T13–T14**　真实匿名请求取码并收到 801。用模拟响应覆盖 800、801、802、803，核对响应头、响应体、两者同时下发、旧凭据和缺凭据。扫码使用独立客户端，账号资料核验成功才可提交。测试覆盖刷新、切换、关闭、过期回传、重复提交、保存失败、临时目录读回和 Unix 0600 权限。
- **T15**　顶栏账号弹窗保留 Cookie 和旧版导入。Rune Runtime 验证三种入口、二维码显示、失败重试和退出，macOS Core Image 将测试位图解码为预期登录地址。未使用真实账号授权，仍需实扫确认、资料与红心同步、重启恢复。旧版导入使用测试数据库。
- **T16–T18**　未登录请求公开歌曲 186016 的评论，首屏 15 条热评、20 条最新评论，第二页 offset 20，合并后 40 条最新评论。未保存原始响应。Runtime 在 1240 × 820 和 390 × 844 下验证按需读取、重试保留旧页、切歌与过期响应、空态、队列快捷键和返回。窄屏另验证匿名搜索选歌、长评论滚到底加载下一页、切回歌词和本地歌曲不请求评论。
- **T19**　原移动端只有本地样本，本次增加主动点击的匿名搜索入口，沿用在线歌曲 ID。macOS 匿名请求可返回搜索结果和可用音频地址。iOS `device`、`sim` 未签名 Release 构建及包检查通过。Android `bash scripts/build_p2_android.sh check` 使用 Clang 交叉编译 ring，通过 ARM64 检查，未构建 APK。iPhone 离线，本机无 iOS 模拟器及 adb。两端仍需真机验证在线播放、评论首屏、翻页、切歌、断网和恢复。
- **安装与其他平台**　执行 `bash scripts/install_macos_app.sh`，安装、签名和启动检查通过，保留 `/Applications/SPlayer.app`。Web 通过 wasm32 Release 编译检查。未在 Windows、Linux 上运行。

### 2026-12-21　后续收敛与复核

- `00ce619` 已清零上述批次记录中的 14 条 Clippy 警告，`clippy --locked --release --workspace --all-targets -- -D warnings` 通过。
- `8a6987c` 修复缺少 `HOME` 时 `rplayer_data_dir()` 无法定位桌面偏好与登录态的问题（回退至 `std::env::home_dir()`）。
- 最新复核通过 **113/113** 工作区 Release 测试，macOS `/Applications/Rplayer.app` 已安装重启并通过升级/回退演练；Windows GNU Release 与安装包图标组 10 帧复验通过。T07、T09、T12、T15、T19 的真机或实扫验收状态不变。
