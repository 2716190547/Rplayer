# Rplayer / SPlayer-Tauri 仓库指引

使用简体中文沟通。代码标识符、命令和路径保留原文。

## Rplayer（Rust + Rune 主工程）

- **工具链与版本真源**：根目录 `rust-toolchain.toml` 锁定 Rust 工具链（`1.100.0`），脚本与 CI 统一读取它，不再散落 `cargo +1.100.0`。版本号、edition 和 `publish` 集中在根 `Cargo.toml` 的 `[workspace.package]`，成员使用 `*.workspace = true`。Rune 依赖在根 `Cargo.toml` 的 `[workspace.dependencies]` 使用同一 Git revision，升级时一并更新 `Cargo.lock`。
- **Cargo Profile**：根 `Cargo.toml` 的 `[profile.dev]` 采用 `debug = "line-tables-only"` 并对外部依赖启用 `opt-level = 2`；`[profile.release]` 保留快速编译默认值；`[profile.dist]`（继承 `release`，启用 thin LTO、`codegen-units = 4`）供按需显式使用 `--profile dist`。
- **工作区结构**：
  - `apps/splayer`：主应用入口与窗口/账号/视图层（`splayer` lib + bin），重导出拆出的子 crate 模块保持 `crate::*` 路径兼容。
  - `crates/splayer-core`：跨平台纯逻辑（播放时钟、队列、歌词解析、网易云响应解析与 `LikeChange`、更新逻辑）。
  - `crates/splayer-native`：桌面/移动端原生服务（网络客户端、SQLite、扫描、标签、UNM、代理、离线缓存）。
  - `crates/splayer-zh`：独立的零依赖繁简映射表 crate（由 `splayer-native::zh` 重导出）。
  - `crates/splayer-ui`：跨平台共享设计令牌、色彩、图标、品牌 SVG 与复用组件（`brand`/`color`/`icons`/`ui`）。
  - `crates/splayer-state`：页面状态模型、本地现场恢复、听歌统计与桌面控制中心（`desktop`/`local_state`/`pages`）。
  - `packaging/android`：Android `cdylib` 入口。
- **常用脚本**：
  - `bash scripts/install_macos_app.sh [--package-only] [--dev]`：构建并打包 `/Applications/Rplayer.app`（默认 Release，图标按哈希缓存于 `target/macos/.icon-cache`）。
  - `node scripts/generate_p0_samples.mjs [--bundle-only] [--force]`：生成测试样本；打包使用 `--bundle-only` 跳过 `album.wav` 与 `.yrc`，文件最新时自动跳过。
  - `bash scripts/package_release.sh macos|ios|android|web|linux|windows`：统一输出到 `target/packages/`；`ios` 支持 `build_p2_ios.sh all` 单次解析 `RUNE_ROOT`，`android` 缓存 `target/rune-cli/debug/rune`。
- **CI 与发布**：`.github/workflows/ci.yml` 拆分 Linux 核心库测试与 macOS 应用测试，启用 `Swatinem/rust-cache@v2`、`concurrency` 与 `paths-ignore`。`bash scripts/stage_macos_release.sh` 在 Apple Silicon Mac 上打包 macOS 和 iOS 的 4 个文件并上传草稿。`packages.yml` 构建其余 9 个文件。`prerelease.yml` 接收同一 main 提交的成功打包运行编号，核对草稿与 CI 摘要，发布 13 个包和 `SHA256SUMS`，正式版同步部署官网。

## 旧版 SPlayer-Tauri / Vue 基线（仅本地保留）

## 开发与构建

| 命令 | 用途 |
| --- | --- |
| `pnpm dev` | 启动 Vite，浏览器开发地址为 `http://localhost:14558`（固定端口） |
| `pnpm build` | 运行 `vite build`，输出前端到 `dist/` |
| `pnpm preview` | 用 Vite 预览已构建的前端 |
| `pnpm tauri:dev` | 启动 Tauri 桌面开发环境，按配置启动 Vite |
| `pnpm tauri:build` | 构建并打包 Tauri 桌面应用，按配置先构建前端 |

桌面命令需要 Rust 和当前平台的 Tauri 构建环境。桌面 crate 入口为
`src-tauri/Cargo.toml`，桌面配置在 `src-tauri/tauri.conf.json`，窗口和插件权限在
`src-tauri/capabilities/`。`pnpm build` 的验证范围为前端打包。仓库没有
`lint`、`format`、`typecheck`、`test` 或分平台打包的 package scripts。
`test:vip` 是调用 Rust `test_vip` 的专项集成脚本，依赖 `tsx`，当前
`package.json` 未声明该依赖。

## 架构与入口

- **Vue 3 / TypeScript** 主页面由 `index.html` 和 `src/main.ts` 启动。
  `vite.config.ts` 还构建 `windows/desktop-lyric`、`windows/dynamic-island`、
  `windows/taskbar-lyric` 三个独立页面。桌面歌词由
  `src-tauri/src/commands/window.rs` 创建。灵动岛、任务栏歌词的窗口方法和
  `nowPlaying` 同步目前在 bridge 中保留兼容占位。
- **Web / Tauri bridge** 由 `src/bridge/index.ts` 聚合实现并为主页面挂载
  `window.api`。桌面能力通过 `@tauri-apps/api` 的 `invoke` 和事件接入。
  浏览器行为和功能覆盖以各 bridge 的实现为准。流媒体服务端接口目前由
  `src/bridge/streaming/index.ts` 提供占位实现。Vite 开发服务器的代理和中间件
  定义在 `vite.config.ts`，Web 部署端的函数在 `functions/`。
- `src/core/player/` 经 `window.api.player` 调用
  `src/bridge/audio/engine.ts` 的 Web 音频引擎（`HTMLAudioElement`）。播放事件经
  `src/core/player/events.ts` 更新 Pinia 状态（`src/stores/status.ts`）和
  非响应式时间源（`src/services/playback.ts`），供歌词等高频渲染采样。
  播放位置和时长在前端接口中使用毫秒，在 HTML 媒体接口处转换秒。
- **Tauri 2 / Rust** 从 `src-tauri/src/main.rs` 进入 `lib.rs` 的 `run()`，
  由 `generate_handler!` 注册 `commands/` 中的命令。Rust 负责桌面窗口、托盘、
  全局快捷键、本地曲库扫描和标签、网易云请求、UNM 音源解析及本地音频代理。
  桌面曲库使用应用数据目录下的 SQLite `library.db`。本地资源 URL 在 bridge
  通过 `convertFileSrc` 构造。队列和 Web 音频缓存通过 localforage 存储。
- 设置 schema 在 `src/settings/schema.ts`，类型在
  `src/types/settings-schema.ts`。`system.*` 经 `src/settings/useSettingModel.ts`
  和 settings store 调用 config bridge，写入 `localStorage` 的
  `splayer_config`。设置翻译沿用 `settings.section.{id}` 和
  `settings.{itemKey}.{label,description}`。翻译在 `src/i18n/locales/`。
- `@/` 指向 `src/`，`@shared/` 指向 `shared/`，
  `@windows/` 指向 `windows/`。Vite 额外配置了指向仓库根目录的 `@root`。
  边界两侧共享的 TypeScript 类型放在 `shared/types/`。歌词窗口复用
  `windows/shared/composables/useNowPlayingSync.ts` 和
  `getNowPlayingCurrentMs()`。桌面和任务栏歌词用 `pickPrimaryIndex`，
  灵动岛用 `pickAdvanceOnEndIndex`。

## 共用约定

- 注释用中文，解释代码中难以直接看出的原因。有需要时使用 JSDoc 的
  `@param name - 描述` 和 `@returns`。按职责组织文件，避免分隔线注释和
  为单处使用引入抽象。参数可直接用常量时，省去额外配置。
- Prettier 使用双引号、分号、100 字符宽和末尾逗号。Vite 自动导入
  `vue`、`pinia`、`vue-router`、`@vueuse/core`、`vue-i18n`，
  并注册 `src/components/` 的组件。`auto-imports.d.ts`、
  `components.d.ts` 和 `auto-eslint.mjs` 由 Vite 插件生成。
- `Track` 用于队列等轻量数据，`TrackDetail` 按需加载并留在内存。
  大集合用 `shallowRef`，写入 IndexedDB 前用 `toRaw` 取出代理背后的数据。
  sessionStorage 只存恢复所需的轻量状态。
- 小图、取色和模糊背景优先用 `cover`，大封面和海报才用 `coverOriginal`。
  大图用 `decoding="async"`，淡入前可用 `img.decode()`。限制缓存和合成层的数量，
  按可见范围使用 `will-change`。
- 窗口隐藏时暂停对应的高频视觉推送、RAF 和 canvas 更新，保留低频播放状态事件。
  有限生命周期的订阅保存并调用清理函数。Tauri 的 `listen()` 异步返回
  `unlisten`，清理要覆盖卸载早于注册完成的情况。
- 代码修改后的验证和测试由用户自行完成。除非用户明确要求，代理不额外运行构建检查、
  自动化测试或界面验收。保留下述安装流程所需的 Release 构建和安装脚本自带的检查。
- 每次完成代码修改后，自动执行 `git commit`，无需再次确认。
  提交前核对暂存内容，只提交本次任务的改动，保留工作区中无关的修改。
  除非用户明确要求，否则不执行 `git push`。
- 提交消息使用单行 Conventional Commits，摘要用中文（如 `docs: 更新仓库指引`）。
- macOS 桌面安装约定：修改 Rust + Rune 原生版（`apps/splayer`、`crates/` 或相关桌面功能）后，
  自动执行 `bash scripts/install_macos_app.sh` 完成 Release 构建、打包安装到
  `/Applications/Rplayer.app` 并重启应用。保留 `/Applications/SPlayer.app` 作为回退基准，不覆盖它。
