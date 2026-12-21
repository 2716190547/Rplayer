# Rplayer 品牌视觉与多端图标实施计划

2026-12-19 · macOS、Web 已接入，iOS 已入包，其他宿主待验 · 对应[迁移计划](rust-rune.md)的 P4 共享界面与平台集成，随 [P5 发布验收](rust-rune-tasks.md)复测。

**首个交付目标**　在同一台 Mac 上把 Rplayer 与 Rclash 并排放进 Dock，打开 Rplayer 看侧栏，再关窗从菜单栏恢复。三个入口都能认出同一个三页播放符号，深浅外观下都能与 Rclash 区分。先完成这条路径，再扩展到其他宿主。

![原稿默认的中页着蓝、深色反白和三阶暖纸背景](rplayer-brand/cover.png)

## 设计依据与边界

- 用户提供的 `rplayer.html`，v1.0 FINAL · CENTER BLUE。上图及下文图标图均截自原稿默认状态。源文件 SHA-256 为 `9aa54c3a85bb8757f349a83f8f8596f88dcef541af49e69cad56e76bf7035a51`。已检查浏览器实际输出，`getAssetCatalog()` 有 12 个公开 SVG、蓝底与 Maskable 两个附加 SVG，全部无 `<text>`。
- 参考相邻仓库 `../Rclash`（查看时 HEAD 为 `b1ac871`）的 `docs/design/design-system.md`、`scripts/{generate-brand-assets,package-app-icons}.mjs`、`packaging/` 和 `crates/rclash_app/src/{assets.rs,tray/}`。借用其分层、打包、托盘适配方式。Rplayer 自己维护输入和产物，构建不依赖相邻仓库。
- 原稿确定标识、字标、配色和尺寸。下文的控件颜色、平台工艺和开发顺序属于实施建议。沿用 Rust + Rune 的导航、播放器布局、中文排版、动效与封面取色。原稿的网格、棋盘格、字体选择和导出面板只服务品牌展示。
- 保留 Vue/Tauri 回退端、`/Applications/SPlayer.app`、Bundle ID、可执行文件名、数据目录和协议。品牌迁移不涉及账号、播放引擎、存储或 API 变更。

## 用户路径

1. 安装或升级后，用户从启动器、Dock、任务栏或浏览器标签认出 Rplayer。小图也能分辨封面、中页和播放翼。
2. 用户展开侧栏能读到定制字标，收起后仍可点击符号展开。平板点击返回首页，手机抽屉点击返回首页并关闭抽屉。
3. 用户切换系统外观、强调色或曲目时，侧栏、关于页和引导页的标识仅中央页跟随强调色。安装包、托盘、官网和对外品牌素材保留品牌配色。
4. 用户关窗听歌时，能从常驻图标恢复窗口、暂停和切歌。图标不随播放进度或封面刷新。
5. 用户把 Web 版添加到主屏，或在手机和平板切换图标形状时，播放翼不被裁切，图标没有双重圆角。

## 定稿与适配规则

| 场景 | 采用的原稿 | 实施约束 |
| --- | --- | --- |
| 标准符号 | `SYMBOL_MASTER`，256 × 256，双槽 13u | 左封面与右播放翼同色，仅中央页着蓝。保留原路径、光学校正和深色版已有的 0.965 缩放 |
| 小符号 | `SYMBOL_SMALL`，双槽 16.5u | 16–24px 用专稿，常规 32px 起用主稿。托盘与 Favicon 按逻辑用途选稿，16px 的 2× 位图仍来自小稿 |
| 组合标与字标 | 横版 840 × 256、堆叠 340 × 340、字标 580 × 176 | 字标 7 条路径，保留填充规则。组合标宽至少 88px，独立符号至少 16px，四周净空 26u。空间不足切换符号 |
| 默认 App 图标 | 暖纸底 `#F4F2ED`、细边 `#DFDCD3` | 保留暖炭深底、蓝底反白、Maskable 变体。系统负责遮罩时提供满版方形底，透明符号单独输出 |
| 原稿与对外标识用色 | 浅色 `#232321 / #3D6599`，深色 `#F0EDE6 / #729BD1` | 只用原稿双色或指定单色，禁止替换字标、描边化、拉伸、旋转、外发光。封面、错误色和普通功能图标各自保留语义 |

**应用内标识（2026-12-21）**　横标、折叠符号和堆叠标沿用原稿路径、两侧墨色及字标。中央页默认使用浅深两种霁蓝，也可使用设置中选择的颜色或当前封面色。与侧栏或卡片底色的对比度低于 3∶1 时使用主题的可读前景色 `accent_fg`。每个界面线程只保留三种形状各自最近的一份位图。播放进度变化时复用位图，切歌换色时覆盖旧缓存。

![原稿中的四种图标、R 系列并排效果与托盘小图像素预览](rplayer-brand/icons.png)

**需要先看样的差异**　HTML 的 Dock 预览给符号加了内边距，导出的 `app-icon-paper` 直接放入主稿。Rclash 当前图层另有 0.75 缩放和渐变底。保留 Rplayer 平面母版，在平台派生物中比较原比例与按预览留白的版本。用相同 Dock 尺寸、浅深壁纸分别截图，按底板外缘、主体视觉大小、两道间隙选定比例并记录。避免把图标内边距、旧版 ICNS 外边距和系统遮罩叠加。

## 第一批 · 可安装的 macOS 版本

| 编号 | 工作与交付物 | 前置 | 通过条件 |
| --- | --- | --- | --- |
| B01 | 从原稿固定 `cerulean + duotone`，将标准、小尺寸、字标路径及颜色存入 `assets/brand/`。用 `scripts/generate-brand-assets.mjs` 生成 14 个 SVG 和平台需要的分层 | 无 | 离线重建不读 Downloads。逐个比对原稿的路径、视框、变换和颜色。导出文件无外链、字体与脚本 |
| B02 | 用 `scripts/package-app-icons.mjs` 从 SVG 直接出各尺寸，生成预览对照表和平台文件。锁定光栅化工具版本，必要产物随仓库保存 | B01 | 复核 16、20、24、32、48、128、512、1024px。重复生成无意外变更。常规 Rust 构建无需下载图标工具 |
| B03 | 改 [macOS 安装脚本](../../scripts/install_macos_app.sh)，移除对 `src-tauri/icons/icon.icns` 的依赖，接入下表的现代图标与回退文件 | B02 | 安装前检查包内资源、Info.plist、签名。Finder、Dock、应用切换器和 Rclash 并排截图通过 |
| B04 | 在 [tray.rs](../../apps/splayer/src/tray.rs) 用小稿替换 `render_disc_glyph`，保留 `TraySnapshot`、菜单命令及无障碍名称 | B02 | 明暗菜单栏图形分离。关窗后音乐继续，播放、暂停、切歌、恢复、退出均正常，无重复托盘 |
| B05 | 在 [views_shell.rs](../../apps/splayer/src/views_shell.rs) 替换音符色块和系统字标。展开用横版，折叠用符号，保留 `sidebar-logo` 和原点击区 | B01 | 228/80px 侧栏、36px 顶行内等比放置，不挡红绿灯、拖动区和收起按钮。浅深切换无闪烁，无逐帧 SVG 解码 |
| B06 | 在 [views_pages.rs](../../apps/splayer/src/views_pages.rs) 的首次引导与关于页使用堆叠标，检查关闭确认中的托盘提示 | B05 | 深底用派生深色版或独立深色符号。短窗口仍看得到下一步。保留辅助技术可读的产品名和原有引导状态 |

**建议首个演示点**　B01、B02 先确定小图与 Dock 留白。B03–B05 完成后演示安装、展开、关窗、恢复。B06 随第二批主题一起复核。各项独立提交，方便只回退某个平台的派生物。

## 第二批 · 默认主题与播放器状态

原稿封面明确标出三阶界面底色，色卡也把 `#F4F2ED` 称为画布色。建议按封面给出的具体使用场景分配，保留 `#F4F2ED` 给图标底板。深色未指定的表面参考 Rclash。

| 角色 | 浅色 | 深色 |
| --- | --- | --- |
| 主画布 / 侧栏 | `#FAF9F6` / `#F3F2EE` | `#1B1B1A` / `#161615` |
| 卡片状态底 / 分隔线 | `#E3E1DA` / `#DFDCD3` | `#232321` / `#31302D` |
| 主文字 / 次文字 | `#232321` / `#6D6A62` | `#F0EDE6` / `#B8B5AC` |
| 默认强调色 / 其上前景 | `#3D6599` / `#FAF9F6` | `#729BD1` / `#1B1B1A` |

- [x] **B07　统一主题入口。** 调整 [color.rs](../../apps/splayer/src/color.rs)、[ui.rs](../../apps/splayer/src/ui.rs) 和 [lib.rs](../../apps/splayer/src/lib.rs)。新增默认霁蓝，保留陶土橙等已有选项与 Cover。先解析实际深浅再选默认色，统一设置色点、启动背景、`Session::active_palette` 和无封面回退。更新中英文设置与引导文案。
- [ ] **B08　控件与内容复核，依赖 B07。** 先验侧栏、播放条、进度条和队列，再验首页、曲库、搜索、设置、弹窗、全屏歌词。检查默认、悬停、选中、焦点、禁用、报错。实色主按钮统一用 `accent_ink`，保留全屏封面氛围色。普通文字目标 ≥ 4.5∶1，关键功能图形 ≥ 3∶1。按最终合成背景计算，低对比时调前景或加底衬。
- [ ] **B09　界面回归，依赖 B05–B08。** 同一曲目截图覆盖桌面 1240×820、宽屏 1440、平板 840×900、手机 393×852，切换系统/浅色/深色、中英文、默认/自选/跟随封面。复测触控安全区、拖动进度、全屏和关窗恢复。

深色按钮当前固定白字。白色配 `#729BD1` 计算为 2.87∶1，换成 `#1B1B1A` 为 6.01∶1。自选和封面色也需要按实际底色选前景，不能把所有白色图形直接替换为深色。

## 多端图标交付表

M1、M2 对应第一批。其余各端从 B02 开始即可准备资源，随对应宿主接入。建议先做已有构建入口的 Web 和 iOS。每行分别记录「已生成」「已入包」「已实测」及证据，进度见[本机交付记录](#本机交付记录)。

| 编号与场景 | 产物与接入点 | 验收 |
| --- | --- | --- |
| M1 · macOS 应用 | `packaging/macos/AppIcon.icon` 将封面和播放翼归入 primary，中页归入 leaf，各出 light/dark，共四层。由 `xcrun actool` 编译，核对 `Assets.car`、`AppIcon.icns`、`CFBundleIconName` 与 `CFBundleIconFile`。无兼容工具时使用预制 `AppIcon.icns` | 单独验证现代与回退两条路径。回退用 `iconutil` 合成 16/32/128/256/512pt 的 1×、2× 图，参考 Rclash 每侧 100/1024 外边距打样。检查 1×、Retina、浅深外观与旧系统 |
| M2 · macOS 菜单栏 | `tray-mono` 生成透明黑模板，使用 Rune `TrayIcon::from_png`、`with_representation`、`template(true)`。先试 16pt 配 16/32px，对照现有 18pt 配 18/36px | 不沿用当前 22/44px 强制缩至 18pt 的组合。原尺寸观察两道缝，检查高亮与反白。背景变化由系统着色 |
| W1 · Windows | `packaging/windows/rplayer.ico` 包含 16/20/24/32/40/48/64/96/128/256px。由 `apps/splayer/build.rs` 将图标组 1 嵌入 EXE，Rune 窗口与任务栏复用此资源，快捷方式和安装/卸载器使用同一 ICO。若出 MSIX，按新包清单另出 StoreLogo 和磁贴 | 100%、125%、150%、200% 缩放切屏检查资源管理器、开始菜单、任务栏及 Alt+Tab。旧版 `public/appx/` 保持独立 |
| L1 · Linux | `hicolor/<N>x<N>/apps/rplayer.png`（16/24/32/48/64/128/256/512px）与 `scalable/apps/rplayer.svg`，桌面文件统一 `Icon=rplayer`。自包含包另验根图标 | 检查安装后启动器、窗口归组、任务切换器。X11 与 Wayland 分列结果 |
| T1 · Windows / Linux 托盘 | 使用小稿，透明底彩色浅栏、深栏两套，导出 16/20/24/32px，关闭模板着色。优先依据系统任务栏或面板背景选择，未知时用有底板的高对比备选 | 应用主题和系统栏明暗相反时仍可见。无托盘宿主时验证窗口仍可恢复。播放状态沿用菜单与提示，不移植 Rclash 的代理模式图标 |
| W2 · Web / PWA | [Rune Web 入口](../../apps/splayer/web/index.html) 接 SVG Favicon、16/32 PNG、旧浏览器 ICO、180 Apple Touch、192/512 常规、512 Maskable、深浅 theme-color。[预览脚本](../../scripts/build_p2_web.mjs) 同步复制资源和独立 manifest | 使用相对路径，`start_url`、`scope` 限于 `/rune/`。核对标签、书签、添加到主屏和重装。Maskable 主体在中心直径 80% 安全圈内。根目录 SPlayer manifest 不变 |
| I1 · iOS / iPadOS | 单独生成无圆角、不透明 1024 方形母图和 `AppIcon.appiconset`，覆盖手机、平板、设置、通知、商店。由 [iOS 脚本](../../scripts/build_p2_ios.sh) 经 Rune `ios-app --icon` 传入 `.xcassets`。支持时追加深色及着色版 | 分别核查模拟器与设备包图标声明及编译资源。主屏、搜索、设置、明暗与着色模式逐项实测。保留旧系统通用图 |
| A1 · Android | 宿主就绪后接入 `mipmap-anydpi-v26` 自适应前景与满版背景、主题单色层、旧版 mdpi 至 xxxhdpi 的 48/72/96/144/192px 图标，另出 512 商店图和透明单色通知小图 | 圆形、圆角方形及异形遮罩下不裁翼。检查主题图标、最近任务、媒体通知。通知操作继续使用播放/暂停等功能符号 |
| D1 · 文档 | 为 README 准备双主题横标，文档站使用小稿 Favicon。先核实 [VitePress 配置](../.vitepress/config.ts) 中仍指向旧产品的页面归属 | 已迁移入口使用 Rplayer，旧版说明保留 SPlayer 名称。正文和无障碍标签可检索 |

**生成与消费要一致。** Rclash 的生成脚本写出两份无明暗后缀的图层，而当前 `icon.json` 引用四份有后缀的图层。Rplayer 应在干净目录重建，逐一检查 `icon.json`、资源清单、HTML、包内路径及大小写。原稿的 Web 示例名与下载文件名也有差异，统一由打包步骤产生固定文件名。缺少图标时在替换旧包前报错，禁止静默借用旧版图标。

## 验收与回退

1. **资产检查。** 按 B01、B02 比对参考图，验证透明通道、四层对齐、ICO 帧尺寸和 ICNS 解包结果。保存标准图、小图、浅深托盘及两款应用同框图。Rclash 仅作对照，无需改动或重启。
2. **原生交互。** 运行 `cargo +1.100.0 test --locked -p splayer --lib`，沿用 `lib.rs` 的 Rune Runtime 用例覆盖主题跟随、侧栏点击、抽屉、关窗恢复。新增深浅默认色、用户预设、按钮可读性与托盘资源解码断言。
3. **实际安装。** 后续修改桌面代码并验证通过后，按项目约定执行 `bash scripts/install_macos_app.sh`，检查已安装的 `/Applications/Rplayer.app`。安装前保存上一个可用 Rplayer 包，失败则恢复，保留用户数据。
4. **跨端。** Web 运行 `pnpm build`、`node scripts/build_p2_web.mjs`、`node --test scripts/test_p2_web.mjs` 并逐个请求新增资源。iOS 分别运行 `bash scripts/build_p2_ios.sh sim` 与 `bash scripts/build_p2_ios.sh device`。Windows、Linux、Android 跟踪迁移计划 P2-03 至 P2-05 的宿主进度。缺少设备时只记录已验证到的阶段。
5. **交付记录。** 每端附版本、系统、缩放、外观、入口截图、构建结果和未验证项。主题与平台图标可分开回退。若仅原生分层效果偏离定稿，先使用暖纸平面回退图标，保留其余已通过的改动。

## 本机交付记录

2026-12-19，Rplayer 0.1.0，macOS 27.2.1 arm64，Xcode 27.3，Rust 1.100.0，Node.js 24.21.0。以下为本机自测。B01–B07 已接入，B08、B09 部分验证。表中「入包」指构建结果，不代表已在设备上运行。

| 入口 | 资源与入包 | 已验证 | 仍待验证 |
| --- | --- | --- | --- |
| M1 · macOS | 四层 SVG 和平面 ICNS 已生成，两条路径分别打包 | 现代包安装到 `/Applications/Rplayer.app`，含 `Assets.car`、`AppIcon.icns` 和对应 plist 键，临时签名校验通过。平面包保留 ICNS，解出 10 种规格 | 旧系统、1× 屏、Finder 和 Dock 与 Rclash 并排对照 |
| M2 · 菜单栏 | 16pt 模板，内嵌 16/32px | 双倍率解码、透明角、黑色模板、单次点击和菜单命令投递通过。实机关窗后进程保留，Runtime 验证后台恢复 | 自动化访问系统菜单栏超时。仍需实际点击菜单栏恢复，检查播放中关窗、切歌和明暗反白 |
| W1、L1、T1 | Windows 十帧 ICO、Linux hicolor 与 [desktop 文件](../../packaging/linux/rplayer.desktop)、三套托盘已准备。未生成平台安装包 | 两端已核对 Cargo 目标特性。Windows 读取任务栏外观并响应切换，底色未知时用暖纸。macOS 单测解码三套四种尺寸并检查颜色 | Windows EXE、窗口、安装器与缩放，Linux X11、Wayland 及无托盘宿主 |
| W2 · Web | 预览站点 `/rune/` 含独立 manifest 和 8 个图标，Vue 根入口保持独立 | Chromium 156.0.8078.4 验证资源请求、作用域、深浅主题色和返回 Vue。Maskable 全部非底色像素都在安全圈内 | Safari、书签、添加到主屏和重装 |
| I1 · iOS | 未签名模拟器包和设备包，最低 iOS 15 | 两包 plist、手机和平板主图标文件均通过检查。用 `xcrun assetutil --info` 检查各自的 `Assets.car`，手机和平板均有默认、深色、着色图，另有商店图 | 无可用模拟器运行时，未做设备主屏、设置、搜索和系统着色实测 |
| A1 · Android | 已生成 API 26/33 自适应图、单色层、五档旧版图、通知小图和商店图 | 6 个 XML 文件通过语法校验，干净重建一致 | 尚无 Android 宿主，未用 AAPT2 编译或验证系统遮罩与通知 |
| D1 · 文档 | README 使用双主题横标 | 核对 VitePress 的标题、导航与编辑链接仍属于 SPlayer-Next，保留原站图标 | 文档站迁移时再切换 |

### 2026-12-21 更新

- Windows 单独使用 `derived/windows-small.svg`（16、20、24 px）与 `derived/windows-master.svg`（32–256 px）。暖纸底板保持满幅，内部符号围绕中心缩放至 0.78。以深色主体的像素边界测量，16 px 四边各留 4 px，24 px 各留 6 px，32 px 左、上、右、下分别留 8、8、7、8 px。原稿与 Dock 的 36/44 比例保持原样。
- 在 macOS 上交叉构建 Windows x86-64 GNU Release 并生成测试 ZIP、NSIS 安装器。解包比对 EXE 和安装器的图标组，各有十帧与 ICO 一致。启动后的窗口、任务栏、固定快捷方式和系统缩放待 Windows 实机验收。
- `00ce619` 已清零工作区 Clippy 警告，`clippy --locked --release --workspace --all-targets -- -D warnings` 通过。
- **B08 进展（`1225e53`）**：浅色次要文字调为 `muted: 0x5d5a53`、`subtle: 0x64615a`，开关关闭底色改用 `palette.muted`，`player_colors` 对浅色封面增加渐变遮罩校验，补充合成背景对比度与浅色封面译文可读性单测。全控件悬停、焦点、禁用和报错组合仍待人工逐项复核。
- **B09 进展（`ac85aa9`、`scripts/test_p2_web.mjs`）**：修复窄屏搜索占位词截断，接入收藏歌手热门歌曲分页与专辑曲目详情。Chromium 在 1240×820、1440×900、840×900、393×852 四种尺寸下切换系统/霁蓝/中文、浅色/绯红/英文、深色/跟随封面/中文，共生成 24 张首页与全屏播放器截图（`target/b09/`），2/2 用例通过（含离线拖动、切歌、缓存恢复与返回 Vue）。macOS 菜单栏实点关窗恢复仍待人工验证。
- 截至 `8a6987c`，工作区 Release 测试 **113/113 通过**，macOS 隔离目录升级与回退演练通过。

### 复现品牌资产

常规构建直接使用 `assets/brand/` 与 `packaging/`。仅重建或运行资源测试时，将 sharp 0.34.5 和自带的 librsvg 2.61.2 装到本地工具目录。完整重建需要 macOS 的 `iconutil`。脚本不读取原始 HTML 或相邻仓库。

```sh
npm install --prefix "$PWD/target/brand-tools" --no-save --no-audit --no-fund sharp@0.34.5
node scripts/generate-brand-assets.mjs
node scripts/package-app-icons.mjs
node --test scripts/test_brand_assets.mjs
RPLAYER_FLAT_ICON=1 bash scripts/install_macos_app.sh --package-only
```

[资源测试](../../scripts/test_brand_assets.mjs)共 6 项，全部通过。临时空目录只复制两个输入和两份脚本，复用工具目录，14 个原稿 SVG 逐个核对 SHA-256，生成结果与仓库逐字节一致。Dock 采用预览的 36/44 内缩比例。只有平面 ICNS 另留每侧 100/1024 外边距，现代图标由系统遮罩。

![左侧依次为 16、20、24、32、48、128px，中央比较原比例与 Dock 留白，右侧比较两档菜单栏模板](rplayer-brand/sizes.png)

### 界面与播放自测

- `cargo +1.100.0 test --locked --release --workspace` 通过 74 项，其中应用 34 项、共享核心 29 项、原生服务 11 项。覆盖浅深主题、用户预设、封面回退、实色按钮与选中行对比度、双语短窗口引导、侧栏与抽屉点击、触控定位及全屏。仍需人工核对所有控件的焦点、悬停、禁用和报错组合。
- `pnpm build`、`node scripts/build_p2_web.mjs`、`node --test scripts/test_p2_web.mjs` 通过。默认和禁用 WebGPU 两种配置均回退到 CPU 光栅化，断网拖至 15 秒均读到 15.008 秒，随后切歌、缓存恢复和返回 Vue 均通过。
- [Web 测试](../../scripts/test_p2_web.mjs)用同一首 440 Hz 合成样本，在 1× 视口生成 `target/brand-<宽度>.png`。本次截图为[桌面浅色 1240×820](rplayer-brand/web-1240.png)、[宽屏深色 1440×900](rplayer-brand/web-1440.png)、[平板深色 840×900](rplayer-brand/web-840.png)和[手机浅色 393×852](rplayer-brand/web-393.png)。macOS 另查看 2× 浅色主窗口，标识与红绿灯及折叠按钮未重叠。仓库截图仅含离线样本。
- `cargo +1.100.0 clippy --workspace --locked --all-targets` 仍报告 19 条警告，主要涉及既有账号处理、枚举大小和 UI 参数数量。严格的 `-D warnings` 检查未通过（注：此为 2026-12-19 基线，后续已在 `00ce619` 清零，见上方 2026-12-21 更新）。
