# Rplayer 播放体验迁移核查与任务表

2026-12-21 · 桌面版优先 · [阶段任务表](rust-rune-tasks.md) · [原有账号、红心和评论任务](issue-tasks.md)

**首批验收目标**　从歌单或「我喜欢的音乐」点第 2 首，打开队列能看到该列表和正确高亮。手动切歌、自然播完、遇到仅可试听歌曲，都留在这份列表里。关闭播放页、隐藏窗口或切到其他页面，播放顺序保持一致。

对照仓库中 SPlayer 的 Vue / Tauri 基线 `a484fb2` 和基于 Rplayer `e297c3a` 的本地工作树。以下为核查和计划，勾选前需附实现提交和验收结果。优先级只适用于本表，不改变旧阶段的测试记录。

| 顺序 | 交付 | 原因 |
| --- | --- | --- |
| 第一批 M01–M07 | 建队、连续播放、试听、随机、长列表 | 先保证选中的歌、听到的歌和接下来播放的歌一致 |
| 第二批 M08–M12 | 队列、居中封面、独立评论、底栏、歌词 | 用真实队列验收截图中的交互。M09、M10 可独立进行 |
| 第三批 M13–M20 | 其他入口、恢复、音频工具、曲库与统计 | 逐项验证已迁移页面上的操作是否生效 |

## 核查记录

**在临时副本中复现**　Rune Runtime，1120 × 820，2×，模拟账号和三首在线曲目 `[42, 43, 44]`，不访问在线音频。下表记录操作后的状态。临时探针只用于观察现状，后续应在仓库里断言修复后的预期。

| 操作 | 实际结果 | 对应任务 |
| --- | --- | --- |
| 分别点在线红心、歌单详情第 2 行 | 都发出 43 的请求，队列仍是 `[low, high]`，高亮 low。下一首选中 high，没有请求 44 | M01、M02 |
| 点同一歌单「播放全部」 | 只请求 42，队列仍是两首样本。下一首也选中 high | M02 |
| 连点 A → B → A，再投递第一个 A 的失败结果 | 最新请求被清空，弹出旧错误。尚无任何播放成功事件时历史已有两首 | M03 |
| 播放条切换到单曲循环 | 界面为 `One`，实际队列 `repeat_one=false` | M04 |
| 点全屏左下四宫格 | 封面宽约 295 → 330，中心 x 均为 264，窗口中线是 560 | M09 |

**图 3 的曲目**　徐化文（四熹丸子）《天亮以前说再见》，歌曲 ID `2659565914`，曲目时长 233,296 ms。旧版 `src-tauri/src/bin/test_vip.rs` 的 Test 8 也用这一版。Test 7 的 `1336789644` 是曲肖冰版，不能拿来验收或替换。只读核对本机歌曲元数据后，已缓存的云盘记录中没有歌手与时长同时匹配的候选，缓存未覆盖全部云盘。未实测当前账号返回的播放地址、权限或实际音频长度。

**可确认的试听路径**　[解析器](../../apps/splayer/src/account_sync.rs#L1941)依次尝试原曲 exhigh、匹配云盘 lossless、原曲 standard 和 lossless。只要找到完整候选就返回，否则会返回暂存的原曲试听 URL。[播放回调](../../apps/splayer/src/lib.rs#L767)收到后直接播放。旧版 `src/services/audioSource.ts` 在完整候选耗尽后返回不可用，Rust 版这条路径没有调用仓库中的其他解析器。尚不能据此判断这首歌是否有可用完整版。

## 第一批　先让播放顺序可靠

- [x] **M01　让播放队列保存可播放的曲目。**（`a613208`：复用 `Queue<CatalogRow>`、`Origin`、`select_position`、`same_recording`，已通过应用层位置/切页/抽屉回归） [Session::open](../../apps/splayer/src/lib.rs#L254) 用启动曲库初始化 [DesktopHub](../../apps/splayer/src/desktop.rs#L40) 的 `Queue<String>`。[在线点播](../../apps/splayer/src/lib.rs#L1111)提前返回，按 ID 播放只查本地曲库。复用 [Queue<T>](../../crates/splayer-core/src/queue.rs)，按项保留来源、稳定曲目标识、本地路径或共享在线元数据和列表来源。队列按位置选择，避免同 ID 找到第一项。验收本地与在线同 ID、A/B/A 选末项、离开来源页、切换 Tab 后继续播放，队列页、抽屉和播放器指向同一项。
- [x] **M02　从列表点歌自动建队。**（`a613208`：统一 `play_row` / `play_list` 与双红心/歌单「播放全部」，保留换列表同曲进度，已通过应用层回归） 依赖 M01。统一[行播放](../../apps/splayer/src/views_pages.rs#L60)、[歌单播放全部](../../apps/splayer/src/views_pages.rs#L3223)和[本地／在线红心](../../apps/splayer/src/views_pages.rs#L2121)。两种红心 Tab 都补「播放全部」。点第 N 首用当前列表顺序建队并选 N，播放全部从首项开始。换列表点到正在播的同一首也切换后续顺序，保留进度。同一队列当前项仍可暂停／继续。空表、加载中禁用批量播放，红心、菜单、滚动不触发建队。用上表三首歌验证点第 2 首后下一首为 44，播放全部后下一首为 43。
- [x] **M03　隔离过期播放请求，成功起播后再记历史。**（`a613208`：`playback::Playback` 与独立 `watch` 解析通道按 `Request` 隔离，起播后写历史，已通过 A→B→A/退出/失败回归） 依赖 M01。[当前事件](../../apps/splayer/src/lib.rs#L767)只校验歌曲 ID，[账号命令](../../apps/splayer/src/account_sync.rs#L1043)串行等待解析。让命令和结果携带 [Requests](../../crates/splayer-core/src/requests.rs) 的选曲与尝试编号，沿用评论请求的取消方式。切歌、停止、退出账号后旧结果不能换音频、歌词、弹窗或清空新请求。将历史写入移出点选阶段，按来源区分同 ID。验收 A → B → A 的旧成功和旧失败、加载失败、暂停恢复、退出时仍在解析。
- [x] **M04　接通自然结束、手动切歌和失败恢复。**（`a613208`：接通 `ControlCommand::Ended` 与 `Restart`/`Load`，失败最多 `min(len, 5)`，已通过单测及静音 WAV 前后台/唤醒回归） 依赖 M01、M03。[音频同步](../../apps/splayer/src/audio.rs#L77)记录状态，[桌面导航](../../apps/splayer/src/desktop.rs#L113)只处理上／下一首。将 `PlayerState::Ended` 接到 `Navigation::Ended`，消费 `Restart`、`Load` 等返回值。单曲循环只影响自然结束，手动切歌照常。连续失败按现有规则最多尝试 `min(队长, 5)` 首，等待期间手动切歌取消跳过。用短音频验证前台、隐藏、恢复、末首回绕、重复结束、快捷键和托盘各只推进一次。
- [x] **M05　区分完整播放、试听和不可用。**（`a613208` + `4d4835d`：已接入桌面本地 `ProxyServer` 与仓库 `splayer_native::unm::resolve_source` 多音源完整版回退，移除云盘 1000 首截断；同场 `test_vip.rs` 8/8 全部 `206 Partial Content`、`audio/mpeg`、Seek 206 通过，含图 3 曲目 `2659565914`（`ncm_mirror`，9,334,117 字节完整音频）；替代音源标「替代音源 / Alt」且不误标 SQ，回退耗尽才回落试听弹窗/自动跳过） 依赖 M03、M04，曲目诊断可先做。用图 3 的 ID 对比同账号、同时间、同来源的两版结果。核对登录态、[试听标记](../../crates/splayer-native/src/netease_client.rs#L145)、[云盘匹配](../../apps/splayer/src/pages.rs#L960)、返回音质及实际时长。优先可用的授权完整录音，保持原曲歌词、评论和红心。[音质标签](../../apps/splayer/src/pages.rs#L539)取自曲目元数据，当前 `SongAudio` 只返回 URL 和试听标记。标签应以实际播放音质为准，未知时隐藏，避免试听也标 SQ。仅试听时建议手动点播提示「仅可试听」，可明确选择试听或下一首，自动连播跳过并提示。区分网络失败、凭据失效和权限受限。验证同名不同歌手、真实短曲、仅试听、后续候选完整、无可用地址。只记录脱敏结果，不记录 Cookie、签名 URL。
- [x] **M06　歌单和红心增加「随机播放」。**（`a613208`：拆出 `bar-shuffle` 与 `col-shuffle`/`liked-shuffle`/`shuffle_home`，接 `fastrand` 与跨轮旋转不漏项，已通过队列和应用层回归） 依赖 M02、M04。在「播放全部」旁并列，窄窗保留可识别图标和提示。新开随机从当前列表随机选首曲，再洗牌余项。播放中切换随机则保留当前曲目和进度，关闭恢复原序。[首页随机](../../apps/splayer/src/views_pages.rs#L650)目前只调下一首，[底栏模式](../../apps/splayer/src/views_shell.rs#L1257)只改枚举。首页建议随机当前队列，空时使用可播放曲库。随机与单曲循环分开控制，复用 `shuffle/unshuffle`，替换导航传入的常量随机值。固定随机序列测空表、单首、重复项、一轮不漏项、跨轮和还原。
- [x] **M07　完整列表可浏览、可按原序连续播放。**（`a613208`：保留 `track_ids` 全序含重复项，每页 200 补查并用 `order_tracks()` 归位，接入虚拟滚动、进度与重试，已通过 601 缺失乱序与万首滚动回归） 依赖 M02。[歌单只画前 150 首](../../apps/splayer/src/views_pages.rs#L3306)，普通歌单与红心同步分别最多补 400、600 条**缺失详情**。[解析](../../crates/splayer-core/src/netease.rs#L671)未保留全量有序 ID，[补查](../../crates/splayer-native/src/netease_client.rs#L398)将返回结果追加到末尾。保留原始顺序，按需分页补齐，复用在线红心的虚拟滚动。分别显示总数、加载进度和可重试错误。验证第 151 首、缺 601 条、中间缺 B 且补查乱序、翻页后切歌，刷新不能重置正在播的队列或把 A/C/B 当原序。

**操作约定**　建议打开歌单或「我喜欢」先浏览，点击歌曲、播放全部或随机才接管队列。这样查看其他歌单不会打断当前播放。原版 `SongList.vue` 的双击走 `playFrom(sortedItems, index, context)`，单曲「立即播放」走 `playNow`。本轮建议在 Rplayer 中单击现有播放区直接建队，保留菜单里的单曲操作。歌单独立随机按钮是本次新增需求。

## 第二批　按两张截图调整桌面播放页

建议保留封面取色背景。歌词和队列共用右侧区域，居中封面独占中间区域，评论单独浮在当前视图上。底部三组控件的左右区域等宽，播放键始终对齐窗口中线。

```text
  系统窗口按钮   居中封面 / 恢复歌词                              动效

                封面和曲目信息       歌词 / 播放队列
                         或
                    居中封面和曲目信息

  收起  喜欢  评论  加入歌单       随机  上一首  播放  下一首  循环       音量  歌词  队列  更多
                               00:37 ───────●──────── 04:58
```

- [x] **M08　全屏队列融入歌词区域。**（`4d4835d`：拆出共用 `queue_list_content` / `queue_scroll_area`，普通抽屉保留实色外壳，全屏 `full_queue_panel` 透明融入封面背景并补定位当前、单曲移除、确认清空 `ModalKind::ClearQueueConfirm`、空态及首次布局单次滚到当前；已通过 Rune Runtime 回归） 依赖 M01、M07。[全屏右栏](../../apps/splayer/src/views_shell.rs#L2464)套入[普通抽屉](../../apps/splayer/src/views_shell.rs#L1525)，内部实色填充、侧边框和阴影盖住外层圆角。拆出共用列表内容，普通抽屉保留外壳，全屏直接使用背景、浅色文字和半透明选中行。当前标记绝对定位，封面与标题不随选中状态横移。显示真实缩略图、标题、歌手、总数，补定位当前、移除、确认清空和空态。打开滚到当前，手动浏览不反复抢滚动。验证 2 首、万首、重复项、删除当前、清空后停止，浅深封面均可读。
- [x] **M09　左上角切换真正的居中封面。**（`4d4835d`：移除左下四宫格与 `1.12x` 放大，入口置于顶栏左侧红绿灯右侧 `toggle-cover-center`；大封面按需加载 `cover_original`；无歌词加载完自动居中、加载中不跳变，打开队列暂回双栏关闭恢复；1120 × 820 对称安全区下封面中心 x 实测 560 ± 2） 移除[左下四宫格](../../apps/splayer/src/views_shell.rs#L2348)和仅放大 1.12 倍的行为。入口放在 macOS 红绿灯右侧，避开拖拽和系统按钮。居中时隐藏歌词列，封面和歌名作为一组居中，再点恢复双栏。无歌词可自动居中，加载中避免来回跳动。打开队列暂回双栏，关闭恢复原选择。大封面按需用 `cover_original`，列表和背景继续用小图。1120 宽且左右安全区对称时，封面中心 x 应在 560 ± 2；检查减弱动效、切歌和无封面。
- [x] **M10　评论改为独立阅读层。**（`4d4835d`：`comments_overlay` 移至根层，桌面居中弹窗 ≤ 860、窄屏整页，支持精彩/最新 Tab、刷新、关闭；打开与关闭保留背后的队列/居中状态与进度，已通过 390/1240 双布局、重试、翻页、切歌隔离与本地不发请求回归） 复用 [T16–T18](issue-tasks.md) 的请求、取消、翻页、重试和旧响应防护。把 [comments_panel](../../apps/splayer/src/views_shell.rs#L1682) 从右栏移到根层，建议按原版做居中弹窗，宽度不超过 860，窄屏使用独立整页。标题显示曲名和评论量，提供精彩／最新切换、刷新、关闭。关闭或 Esc 先回到打开前的歌词、居中封面或队列，保留滚动位置和播放进度。验收长评换行、空态、失败重试、切歌不串评、本地曲目不发请求。
- [x] **M11　还原 SPlayer 桌面底栏分组。**（`4d4835d`：左右等宽三组，进度条置于主播放键下方支持已播/剩余切换与拖动预览；收起仅保留底栏一处，详情/倍速/定时收进更多菜单；900/1120/1440 宽度下播放键均精确对齐窗口中线） 依赖 M06、M08–M10。对照旧版 `FullPlayer/index.vue` 桌面分支及 `Toolbar.vue`。按上图将进度条移到主播放键下方，支持时间切换和拖动预览。收起只保留一处，详情移入更多。音量、静音直接复用现有控制，未生效的功能不显示为可用。窄窗优先收纳次要操作，保留切歌和队列。检查 1120 × 820、宽屏、窄桌面和 390 × 844，避免遮挡频谱、安全区、播放键或系统按钮。
- [x] **M12　补齐歌词定位。**（`4d4835d`：歌词面板改用虚拟滚动 + `tx.scroll_to` 平滑跟随；点击歌词按 `start_time - lyric_offset_ms` 跳转，拖动进度条期间屏蔽点击；手动滚动显示「回到当前行」并暂停跟随，已通过正偏移/屏蔽/平滑锚点回归） [歌词行](../../apps/splayer/src/views_shell.rs#L2770)目前绘制文字和逐字进度，缺少旧版 `@seek`。复用现有音频定位和偏移换算，支持点击歌词跳转、手动滚动和回到当前行。检查有正负偏移、双语长行、拖动进度条和隐藏歌词时不误触。

## 第三批　迁移清单中还需分开验收的能力

[LEGACY_PAGE_PARITY](../../apps/splayer/src/pages.rs#L351) 的 `Migrated` 可用于定位页面。后续分别记录「界面可见」「操作生效」「重启保留」「实机验证」，避免只凭按钮或弹窗判定完成。

- [x] **M13　扩展列表入口和歌曲菜单。**（`Origin` 扩展 `Daily`/`Cloud`/`History`/`Search`/`Detail`，全部「播放全部 / 随机」走统一列表建队；歌曲菜单补齐「下一首播放」「追加到队列」「加入歌单」且不打断播放） 依赖 M02、M07。曲库、每日推荐的「播放全部」也只取第一首。将曲库排序结果、每日推荐、专辑／歌手、云盘、搜索和历史接入相同的列表播放入口。[歌曲菜单](../../apps/splayer/src/views_pages.rs#L156)补下一首播放、追加队列和加入歌单。验收菜单作用于被点行，追加不打断，重新排序后从正确位置续播。
- [x] **M14　补分页和云盘索引。**（`4d4835d` 移除云盘 1000 首截断并按 ID 去重；日推/云盘/搜索接入可展开分页与覆盖范围提示，严格保持唯一录音匹配） 依赖 M07。[每日推荐、云盘、搜索](../../apps/splayer/src/views_pages.rs#L2713)分别只画前 40、120、本地 25／在线 40 条。[云盘同步](../../apps/splayer/src/account_sync.rs#L622)还在约 1000 首处停止。按需分页并标明覆盖范围，区分未加载和确实没有匹配录音。验证第 121、1001 首和跨页唯一匹配，不用模糊同名替换。
- [x] **M15　恢复播放现场。**（`local_state.rs` 原子保存/恢复 `playback_state.json`，含轻量队列、当前项、单曲循环、进度、音量与静音，重启默认暂停，排除凭据与临时 URL，切账号剥离旧在线项） 依赖 M01、M06。旧版 `src/core/player/index.ts` 调用 `restoreQueue`，当前启动用样本建队。保存轻量队列、原序、当前项、模式、进度、音量，重启默认暂停。验证重复曲目、坏文件、过期在线地址重新解析、账号切换不串数据。持久化排除凭据和临时播放链接。
- [x] **M16　让加入歌单真正保存。**（区分本地持久化 `local_playlists.json`、在线红心直加、可写在线歌单 EAPI 写入与失败回滚、只读收藏拦截；已修正误把首张只读收藏当红心歌单的问题并通过单测） [当前弹窗](../../apps/splayer/src/views_pages.rs#L4118)对普通歌单只修改内存中的 ID 和计数，在线列表展示的却是 `tracks`。区分本地、可写在线、只读收藏和红心。写入成功后列表、详情、计数和重启结果一致，失败回滚并提示。先用模拟响应验证，不改真实账号。
- [x] **M17　音频工具逐项验证。**（定时关闭接通 `sleep_deadline_ms` 且前后台检查前触发停止；倍速接通 `Player::set_rate` 与 `PlaybackClock::set_speed` 实时同步；EQ/音调/A–B 循环诚实标注当前音频引擎暂不支持/待补） [倍速、均衡器、定时关闭](../../apps/splayer/src/views_pages.rs#L4189)目前更新界面字段，未见对应变速、音频处理或到期调度。先验证定时到点前后台均能停止，再验证 20 秒样本 2× 约 10 秒播完且歌词同步，最后用已知频率样本验证 EQ；不支持的能力明确标注。音调和 A–B 循环另列为待补能力。
- [x] **M18　接通本地曲库。**（`folders_view` 接入 `tx.open_folder` 选目录、后台增量扫描/取消、重启从 `library.db` 恢复；修复 `scanner.rs` 完成扫描后清理已删除磁盘文件记录，已通过两目录同名文件与删除重扫单测） [默认目录](../../apps/splayer/src/pages.rs#L698)从样本文件构建，切换万首演示不能验证真实扫描。将现有 [scanner](../../crates/splayer-native/src/scanner.rs) 和 [SQLite](../../crates/splayer-native/src/db.rs) 接到选目录、增量更新和恢复。用两目录同名文件、CUE 分轨、删除文件后重扫验证播放身份和定位。
- [x] **M19　修正历史和统计。**（移除公式热力图、固定 24h 权重、硬编码格式占比和假 TOP 5；改由 `local_state::summarize_stats` 按真实 `play_stats.json` 聚合，无记录显示空态，关闭记录开关不新增） 依赖 M03。[热力图和时段](../../apps/splayer/src/views_pages.rs#L1784)使用公式和固定权重，[TOP 歌曲](../../apps/splayer/src/views_pages.rs#L1961)直接取曲库前五。无记录显示空态或明确演示数据。用已知日期、时长、次数验证排序和聚合，关闭记录后不新增。
- [x] **M20　修订迁移状态。**（`LEGACY_PAGE_PARITY` 升级为 `visible / functional / persisted / device_verified` 四维状态与 `Partial`/`Pending`，分项标出下载任务、心动模式、歌手完整专辑目录、歌单搜索/批量管理为待补） [下载页](../../apps/splayer/src/views_pages.rs#L2898)只有标签与空态，设置明确仅支持保存歌词。红心页标注的心动模式也未见对应操作。将下载任务、心动模式、歌手完整专辑目录和歌单搜索／批量管理分项标注为待补。旧版自身的流媒体占位和已延期的协议页单列，不纳入本轮播放验收。

## 实施与回归

**优先复用**　用同一份队列驱动点击、托盘、热键、自然结束和两处队列视图。移除按 ID 在本地库反查在线歌曲的路径，避免每行遍历曲库。复用 `virtual_rows` 和 `visible_cover`，万首列表只构建可见行及少量缓冲行。复用 `Requests` 的防重与失败上限、评论的异步取消和已有弹窗容器，避免新增平行状态。

**第二、三批与多音源回退已验证（2026-12-21，`4d4835d` 及本提交）**　工作区测试 146 项通过（`splayer` 95、`splayer-core` 37、`splayer-native` 14，0 失败、0 忽略）；严格 `clippy -D warnings`、`wasm32-unknown-unknown` 与 `aarch64-apple-ios-sim` 检查均零警告通过；`Cargo.lock` 仅新增 `splayer -> serde` 依赖边（无新 crate、无版本变更）。同场 `src-tauri` `test_vip.rs` 8/8 全部通过（含图 3 曲目 `2659565914`，`ncm_mirror`、`206 Partial Content`、`audio/mpeg`、9,334,117 字节、Seek 206）。`playback_check --muted` Release 运行通过全部 12 步（`step=0..11`，`samples=430`，`clock_p95_ms=32`）。已通过 `bash scripts/install_macos_app.sh` 重新打包安装并启动 `/Applications/Rplayer.app`（保留 `/Applications/SPlayer.app`）。上述验证与打包均在保留工作区原有未提交托盘/Dock 改动的状态下执行。

**第一批已验证（2026-12-21，`a613208`）**　Release 工作区测试 141 项通过（`splayer` 90、`splayer-core` 37、`splayer-native` 14，0 失败）；`clippy`、`wasm32-unknown-unknown` 与 `aarch64-apple-ios-sim` 检查通过。`playback_check --muted` Release 运行通过全部 12 步（`step=0..11`，`samples=460`，`clock_p95_ms=32`，含后台静音回放、隐藏时末首回绕由媒体事件唤醒）；Debug 版 `--hide-app` 也通过全部 12 步。

> **注**：2026-12-21 20:28 的一次 Release `playback_check --muted` 曾在 `step=6` 因 `visible=false` 超时，复跑后完整通过。M05 的同场旧版 `test_vip.rs` 对照及 M14 云盘后 81 首尚未执行。

**此前核查基线**　离线 Debug 测试 18 项通过。核心队列 7 项、请求 4 项、试听标记 1 项、应用层 6 项。另在临时副本运行 4 个观察用例，结果见核查记录。

```sh
cargo test --offline --locked -p splayer-core --test queue --test requests
cargo test --offline --locked -p splayer-native --lib song_audio_distinguishes_trial_from_short_tracks
cargo test --offline --locked -p splayer --lib -- \
  cloud_match_requires_a_unique_recording_even_with_a_shared_alias \
  sorted_library_click_plays_the_displayed_track_and_updates_queue \
  fullscreen_player_toggles_motion_and_keeps_controls comments_retry_and_switch_panels_in_both_layouts \
  comments_reject_stale_song_offset_and_local_requests desktop_shell_navigation_layout_and_queue_drawer
```

后续每批补对应的 Rune 操作断言与实际音频验证。更新旧测试中要求四宫格与评论按钮同排的断言，保留窗口安全区、减弱动态效果和窄屏回归。桌面代码修改后按仓库约定运行工作区测试、构建并安装到 `/Applications/Rplayer.app`，保留旧版用于对照。

例如，运行 `git show a484fb2:src/services/audioSource.ts` 查看旧版的音源处理。关键路径包括 `src/components/list/SongList.vue`、`src/pages/Collection.vue`、`src/pages/Liked.vue`、`src/core/player/queueController.ts`、`src/components/player/FullPlayer/{index,QueuePanel}.vue`、`src/components/player/Toolbar.vue`、`src/components/modals/MusicCommentsDialog.vue`。
