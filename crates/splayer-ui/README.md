# Rplayer 设计系统

共享样式与交互放在 [splayer-ui](src/ui.rs)。页面负责数据、文案和动作。新增界面先用 Rune 的 `row()`、`col()`、`children()` 和现有组件组合，重复出现且需要一起调整的部分再提取。

## 组件选择

| 需求 | 入口 | 用法 |
| --- | --- | --- |
| 播放、保存、打开网页 | `pill_btn` | 主操作用 `primary_pill()`，并列的次操作用 `secondary_pill()`，设置行里的轻量操作用 `tinted_pill()`。需要系统能力时直接传接收 `&mut Tx` 的回调。 |
| 只有图标的动作 | `icon_btn` | 提供本地化动作名称。图标来自 [icons.rs](src/icons.rs)，品牌标识使用 [Mark](src/brand.rs)。 |
| 一组互斥选项 | `segmented_tabs` | 每个选项传稳定的键、业务值和显示文字。当前值由页面持有。Rune 用 `focus_group` 和 `focus_selected` 处理焦点。 |
| 侧栏、抽屉和设置分类 | `nav_row` | 每个导航区使用独立的选中背景标识。图标、名称和计数是同级子项，名称用 `grow(1.0).truncate()`。 |
| 页面标题与操作 | `section_header` | 标题和副标题组成一组，尾部控件空间不足时整体换行。 |
| 设置项 | `setting_card`、`setting_row`、`switch_btn` | 行内说明可换行，操作控件可落到下一行。开关使用 `checked` 表达状态。 |
| 歌曲列表 | `song_list`、`song_row` | 行可用宽度为卡片宽度减去 `SONG_LIST_INSET`。表头和行共用 `song_album_width`，虚拟列表和行共用 `song_row_height`。 |
| 空态与弹窗 | `empty_state`、`modal_card`、`modal_shell` | 简单提示用现成卡片，包含输入或多个动作时向外壳传入内容。 |

## 宽度和交互

尺寸按 Rune 逻辑点计算。外壳根据扣除安全区的窗口宽度选择 `LayoutClass`。页面根据实际内容宽度布局，已扣除侧栏和页面边距。

- [页面](../../apps/splayer/src/views_pages.rs)里的喜欢、收藏、下载和流媒体在内容宽度小于 520 时将分段控件放到标题下一行。整行模式用 `w_full()` 和等权重 `grow(1.0)`，点击区域随选项一起伸展。行内模式按文字宽度排列。搜索的五个分类保留横向滚动。
- [设置](../../apps/splayer/src/settings.rs)在内容宽度达到 700 时使用左侧导航。窄窗优先用 `PopupMenu::picker`，关闭菜单时保留当前分类。没有原生菜单的宿主用 `flex_wrap()` 显示全部入口。三种布局共用 [SettingsTab::ALL](../splayer-state/src/pages.rs) 和双语标签。
- [侧栏](../../apps/splayer/src/views_shell.rs)的桌面行高为 32，抽屉行高为 40。页尾设置入口固定，中间区域独立滚动。歌单快捷入口最多 24 个，更多歌单从“查看全部歌单”进入收藏页。
- 歌曲行宽小于 460 时行高为 56，其他情况下为 52。行宽达到 560 时显示专辑列。长列表复用 `virtual_songs`，排序后仍从当前显示顺序读取曲目和行键。

## 颜色、文字和动效

[Palette](src/ui.rs) 随主题和强调色解析。页面底色用 `bg`，侧栏用 `panel`，卡片用 `surface`，分段底色和次按钮用 `surface_alt`。强调色实底上的内容用 `accent_ink`，浅色和深色表面上的强调文字用 `accent_fg`。对比度和封面取色规则在 [color.rs](src/color.rs)。

常规文字用 `label`，时长、序号和歌单数量用 `tabular_label`。按压反馈复用 `apply_press_feel`，同组选择变化用 Rune 的 `matched` 和 `motion::SNAP`。品牌文件与标识使用范围见[品牌规范](../../docs/specs/rplayer-brand.md)。
