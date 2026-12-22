//! 页面状态、旧版 21 页映射清单、万首曲库虚拟窗口与交互数据模型。

use splayer_core::netease::{OnlineAlbum, OnlineTrack, PlaylistSummary, SessionState};
use std::{collections::HashSet, path::PathBuf, sync::Arc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageId {
    #[default]
    Home,
    Player,
    Library,
    Artists,
    Albums,
    Folders,
    Stats,
    Liked,
    Favorites,
    Daily,
    Cloud,
    Download,
    Streaming,
    History,
    Playlists,
    Collection,
    OnlineDetail,
    Search,
    Queue,
    Settings,
    Onboarding,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LayoutMode {
    #[default]
    Default,
    SidebarFull,
    Floating,
}

impl LayoutMode {
    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Default, true) => "默认",
            (Self::Default, false) => "Default",
            (Self::SidebarFull, true) => "通高侧栏",
            (Self::SidebarFull, false) => "Full Sidebar",
            (Self::Floating, true) => "悬浮 Dock",
            (Self::Floating, false) => "Floating",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoverLayout {
    #[default]
    Centered,
    Fullscreen,
}

impl CoverLayout {
    pub fn toggle(self) -> Self {
        match self {
            Self::Centered => Self::Fullscreen,
            Self::Fullscreen => Self::Centered,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortOrder {
    #[default]
    Default,
    Title,
    Artist,
    Duration,
}

impl SortOrder {
    pub fn next(self) -> Self {
        match self {
            Self::Default => Self::Title,
            Self::Title => Self::Artist,
            Self::Artist => Self::Duration,
            Self::Duration => Self::Default,
        }
    }

    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Default, true) => "默认排序",
            (Self::Default, false) => "Default",
            (Self::Title, true) => "按标题",
            (Self::Title, false) => "Title",
            (Self::Artist, true) => "按歌手",
            (Self::Artist, false) => "Artist",
            (Self::Duration, true) => "按时长",
            (Self::Duration, false) => "Duration",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Appearance,
    General,
    Player,
    Lyric,
    ExternalLyric,
    Hotkeys,
    Services,
    MediaSource,
    Download,
    LocalCache,
    Other,
    About,
}

impl SettingsTab {
    pub const ALL: [Self; 12] = [
        Self::General,
        Self::Appearance,
        Self::Player,
        Self::Lyric,
        Self::ExternalLyric,
        Self::Hotkeys,
        Self::Services,
        Self::MediaSource,
        Self::Download,
        Self::LocalCache,
        Self::Other,
        Self::About,
    ];

    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::General, true) => "常规",
            (Self::General, false) => "General",
            (Self::Appearance, true) => "外观",
            (Self::Appearance, false) => "Appearance",
            (Self::Player, true) => "播放",
            (Self::Player, false) => "Playback",
            (Self::Lyric, true) => "歌词",
            (Self::Lyric, false) => "Lyrics",
            (Self::ExternalLyric, true) => "外部歌词",
            (Self::ExternalLyric, false) => "Lyric Files",
            (Self::Hotkeys, true) => "快捷键",
            (Self::Hotkeys, false) => "Hotkeys",
            (Self::Services, true) => "服务集成",
            (Self::Services, false) => "Services",
            (Self::MediaSource, true) => "媒体源",
            (Self::MediaSource, false) => "Streaming",
            (Self::Download, true) => "下载",
            (Self::Download, false) => "Downloads",
            (Self::LocalCache, true) => "本地缓存",
            (Self::LocalCache, false) => "Local Cache",
            (Self::Other, true) => "其他",
            (Self::Other, false) => "Other",
            (Self::About, true) => "关于",
            (Self::About, false) => "About",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SearchTab {
    #[default]
    All,
    Songs,
    Albums,
    Artists,
    Playlists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LikedTab {
    #[default]
    Local,
    Online,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FavoriteTab {
    #[default]
    Playlists,
    Albums,
    Artists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DownloadTab {
    #[default]
    All,
    Active,
    Failed,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StreamingTab {
    #[default]
    Songs,
    Albums,
    Artists,
    Playlists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EqPreset {
    #[default]
    Flat,
    Pop,
    Rock,
    Classical,
    Electronic,
    Bass,
    Vocal,
}

impl EqPreset {
    pub const ALL: [Self; 7] = [
        Self::Flat,
        Self::Pop,
        Self::Rock,
        Self::Classical,
        Self::Electronic,
        Self::Bass,
        Self::Vocal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Flat => "平坦",
            Self::Pop => "流行",
            Self::Rock => "摇滚",
            Self::Classical => "古典",
            Self::Electronic => "电子",
            Self::Bass => "重低音",
            Self::Vocal => "人声",
        }
    }

    pub fn gains(self) -> [f32; 10] {
        match self {
            Self::Flat => [0.0; 10],
            Self::Pop => [-1.0, 2.0, 4.0, 4.0, 1.0, -1.0, -1.0, 1.0, 2.0, 3.0],
            Self::Rock => [4.0, 3.0, 1.0, -1.0, -2.0, 0.0, 2.0, 4.0, 4.0, 4.0],
            Self::Classical => [3.0, 2.0, 1.0, 0.0, -1.0, 0.0, 1.0, 2.0, 3.0, 4.0],
            Self::Electronic => [4.0, 3.0, 0.0, -2.0, -1.0, 1.0, 3.0, 4.0, 4.0, 3.0],
            Self::Bass => [6.0, 5.0, 4.0, 2.0, 0.0, -1.0, -1.0, 0.0, 0.0, 0.0],
            Self::Vocal => [-2.0, -1.0, 0.0, 2.0, 4.0, 4.0, 2.0, 0.0, -1.0, -2.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloseBehavior {
    #[default]
    Ask,
    Background,
    Quit,
}

impl CloseBehavior {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Background => "background",
            Self::Quit => "quit",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value {
            "background" => Self::Background,
            "quit" => Self::Quit,
            _ => Self::Ask,
        }
    }

    pub fn label(self, zh: bool) -> &'static str {
        match (self, zh) {
            (Self::Ask, true) => "每次询问",
            (Self::Ask, false) => "Ask every time",
            (Self::Background, true) => "保留后台",
            (Self::Background, false) => "Stay in tray",
            (Self::Quit, true) => "彻底退出",
            (Self::Quit, false) => "Quit app",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    Trial,
    Alert { title: String, body: String },
    CloseConfirm { from_quit: bool },
    ClearQueueConfirm,
    CreatePlaylist,
    AddToPlaylist { track_id: String },
    Equalizer,
    Speed,
    AbLoop,
    SleepTimer,
    Login,
    TrackInfo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigrationStatus {
    Migrated,
    Partial,
    Pending,
    LegacyPlaceholder,
    Deferred,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageParityEntry {
    pub legacy_page: &'static str,
    pub target: PageId,
    pub status: MigrationStatus,
    pub visible: bool,
    pub functional: bool,
    pub persisted: bool,
    pub device_verified: bool,
    pub note: &'static str,
}

/// 对应 `src/pages/` 下全部 21 个旧版页面的四维迁移状态清单
pub const LEGACY_PAGE_PARITY: &[PageParityEntry] = &[
    PageParityEntry {
        legacy_page: "src/pages/Onboarding.vue",
        target: PageId::Onboarding,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: true,
        note: "6 步首启向导已完成并保存完成状态",
    },
    PageParityEntry {
        legacy_page: "src/pages/Library.vue",
        target: PageId::Library,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: true,
        note: "虚拟列表支持万首曲库、排序与 SQLite 本地目录扫描",
    },
    PageParityEntry {
        legacy_page: "src/pages/LocalList.vue",
        target: PageId::Artists,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "拆分为歌手与专辑卡片网格页，待实机复验",
    },
    PageParityEntry {
        legacy_page: "src/pages/Folders.vue",
        target: PageId::Folders,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "已接通选目录、增量重扫、移除目录与 SQLite 恢复",
    },
    PageParityEntry {
        legacy_page: "src/pages/Search.vue",
        target: PageId::Search,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: false,
        device_verified: false,
        note: "本地与在线搜索已接入建队与分页加载，搜索历史持久化待补",
    },
    PageParityEntry {
        legacy_page: "src/pages/Collection.vue",
        target: PageId::Collection,
        status: MigrationStatus::Partial,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "全量顺序建队、随机、加歌单已接通；歌单内搜索与批量管理待补",
    },
    PageParityEntry {
        legacy_page: "src/pages/Favorites.vue",
        target: PageId::Favorites,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "歌单/专辑/歌手三标签收藏视图已接入账号缓存",
    },
    PageParityEntry {
        legacy_page: "src/pages/Liked.vue",
        target: PageId::Liked,
        status: MigrationStatus::Partial,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "本地/在线分段与播放全部/随机已接通；心动模式待补",
    },
    PageParityEntry {
        legacy_page: "src/pages/History.vue",
        target: PageId::History,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "起播后记录播放历史并接入列表播放与关闭开关",
    },
    PageParityEntry {
        legacy_page: "src/pages/Home.vue",
        target: PageId::Home,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: true,
        note: "问候头、Hero 精选、快捷入口与随机播放已接通",
    },
    PageParityEntry {
        legacy_page: "src/pages/Daily.vue",
        target: PageId::Daily,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "日推全量建队、随机播放与分页已接通",
    },
    PageParityEntry {
        legacy_page: "src/pages/Artist.vue",
        target: PageId::OnlineDetail,
        status: MigrationStatus::Partial,
        visible: true,
        functional: true,
        persisted: false,
        device_verified: false,
        note: "收藏歌手热门歌曲翻页与建队已接通；完整专辑目录待补",
    },
    PageParityEntry {
        legacy_page: "src/pages/Cloud.vue",
        target: PageId::Cloud,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "已移除 1000 首截断并补分页覆盖提示与播放全部/随机",
    },
    PageParityEntry {
        legacy_page: "src/pages/Download.vue",
        target: PageId::Download,
        status: MigrationStatus::Pending,
        visible: true,
        functional: false,
        persisted: false,
        device_verified: false,
        note: "仅标签与空态骨架；下载任务队列待补（设置仅支持保存歌词）",
    },
    PageParityEntry {
        legacy_page: "src/pages/Stats.vue",
        target: PageId::Stats,
        status: MigrationStatus::Migrated,
        visible: true,
        functional: true,
        persisted: true,
        device_verified: false,
        note: "已移除公式/固定权重假数据，改为真实播放记录聚合与空态",
    },
    PageParityEntry {
        legacy_page: "src/pages/AgreementUpdate.vue",
        target: PageId::Onboarding,
        status: MigrationStatus::Deferred,
        visible: false,
        functional: false,
        persisted: false,
        device_verified: false,
        note: "协议更新拦截至独立发布阶段接入（不纳入本轮播放验收）",
    },
    PageParityEntry {
        legacy_page: "src/pages/Streaming/Index.vue",
        target: PageId::Streaming,
        status: MigrationStatus::LegacyPlaceholder,
        visible: true,
        functional: false,
        persisted: false,
        device_verified: false,
        note: "旧版流媒体外壳占位（不纳入本轮播放验收）",
    },
    PageParityEntry {
        legacy_page: "src/pages/Streaming/Albums.vue",
        target: PageId::Streaming,
        status: MigrationStatus::LegacyPlaceholder,
        visible: true,
        functional: false,
        persisted: false,
        device_verified: false,
        note: "并入媒体源专辑 Tab（旧版占位）",
    },
    PageParityEntry {
        legacy_page: "src/pages/Streaming/Artists.vue",
        target: PageId::Streaming,
        status: MigrationStatus::LegacyPlaceholder,
        visible: true,
        functional: false,
        persisted: false,
        device_verified: false,
        note: "并入媒体源歌手 Tab（旧版占位）",
    },
    PageParityEntry {
        legacy_page: "src/pages/Streaming/Playlists.vue",
        target: PageId::Streaming,
        status: MigrationStatus::LegacyPlaceholder,
        visible: true,
        functional: false,
        persisted: false,
        device_verified: false,
        note: "并入媒体源歌单 Tab（旧版占位）",
    },
    PageParityEntry {
        legacy_page: "src/pages/Streaming/Songs.vue",
        target: PageId::Streaming,
        status: MigrationStatus::LegacyPlaceholder,
        visible: true,
        functional: false,
        persisted: false,
        device_verified: false,
        note: "并入媒体源歌曲 Tab（旧版占位）",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogRow {
    // 收藏时需要完整的歌手、专辑和音质信息，不能从展示用字符串反推。
    pub online_track: Option<Arc<OnlineTrack>>,
    pub id: String,
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub folder: String,
    pub format: String,
    pub duration_ms: u64,
    pub path: Option<PathBuf>,
    pub cover_url: Option<String>,
    pub accent: u32,
    pub play_count: u32,
    pub cloud: bool,
    pub fee: Option<i64>,
}

impl CatalogRow {
    pub fn same_recording(&self, other: &Self) -> bool {
        self.source == other.source && self.id == other.id && self.path == other.path
    }
}

const ACCENT_POOL: [u32; 8] = [
    0xd97757, 0x14b8a6, 0x6366f1, 0xf97316, 0xe11d48, 0x8b5cf6, 0x0ea5e9, 0x10b981,
];

pub fn accent_for_key(key: &str) -> u32 {
    let hash = key.bytes().fold(0u64, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(u64::from(b))
    });
    ACCENT_POOL[(hash as usize) % ACCENT_POOL.len()]
}

pub fn format_bytes_gb(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 0.1 {
        format!("{gb:.1} GB")
    } else {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        format!("{mb:.0} MB")
    }
}

pub fn catalog_row_from_online(track: impl Into<Arc<OnlineTrack>>) -> CatalogRow {
    let t = track.into();
    let artist = if t.artists.is_empty() {
        "未知歌手".to_string()
    } else {
        t.artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let album = t
        .album
        .as_ref()
        .map(|a| a.name.clone())
        .unwrap_or_else(|| "单曲".to_string());
    // 候选音质不代表最终拿到的音频。仅在成功解析后展示实际音质。
    let format = String::new();
    CatalogRow {
        id: t.id.clone(),
        source: if t.source.is_empty() {
            "netease".to_string()
        } else {
            t.source.clone()
        },
        title: t.title.clone(),
        artist,
        album,
        folder: if t.cloud == Some(true) {
            "网易云云盘".to_string()
        } else {
            "网易云在线".to_string()
        },
        format,
        duration_ms: t.duration,
        path: None,
        cover_url: t.cover.clone().or_else(|| t.cover_original.clone()),
        accent: accent_for_key(&t.id),
        play_count: 0,
        cloud: t.cloud.unwrap_or(false),
        fee: t.fee,
        online_track: Some(t),
    }
}

pub fn playlist_brief_from_summary(p: &PlaylistSummary) -> PlaylistBrief {
    PlaylistBrief {
        id: p.id.clone(),
        name: p.name.clone(),
        description: p.description.clone().unwrap_or_else(|| {
            if let Some(owner) = &p.owner {
                format!("由 {owner} 创建")
            } else {
                "网易云歌单".to_string()
            }
        }),
        track_count: p.track_count.unwrap_or(0) as usize,
        track_ids: Vec::new(),
        tracks: Vec::new(),
        is_online: true,
        cover_url: p.cover.clone(),
        subscribed: p.subscribed,
        owner: p.owner.clone(),
        tracks_loaded: false,
        accent: accent_for_key(&p.id),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubAlbumCard {
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
    pub accent: u32,
}

impl From<&OnlineAlbum> for SubAlbumCard {
    fn from(a: &OnlineAlbum) -> Self {
        Self {
            id: a.id.clone(),
            name: a.name.clone(),
            cover_url: a.cover.clone(),
            accent: accent_for_key(&a.id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubArtistCard {
    pub id: String,
    pub name: String,
    pub cover_url: Option<String>,
    pub album_count: u64,
    pub accent: u32,
}

pub fn filter_catalog<'a>(rows: &'a [CatalogRow], query: &str) -> Vec<&'a CatalogRow> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return rows.iter().collect();
    }
    rows.iter()
        .filter(|r| {
            r.title.to_lowercase().contains(&q)
                || r.artist.to_lowercase().contains(&q)
                || r.album.to_lowercase().contains(&q)
                || r.folder.to_lowercase().contains(&q)
        })
        .collect()
}

pub fn sample_catalog(count: usize) -> Vec<CatalogRow> {
    let palette = [
        0x38bdf8u32,
        0xf97316,
        0xa855f7,
        0x10b981,
        0xe11d48,
        0xd97757,
    ];
    let albums = ["基准采样集", "声场实验", "离线测试辑", "纯音参考碟"];
    let folders = [
        "fixtures/p0-01",
        "fixtures/synth",
        "Music/Lossless",
        "Music/Ambient",
    ];
    (0..count)
        .map(|i| CatalogRow {
            id: format!("t-{i:05}"),
            online_track: None,
            source: "local".to_string(),
            title: if i % 2 == 0 {
                format!("样本低音 #{:05}", i + 1)
            } else {
                format!("样本高音 #{:05}", i + 1)
            },
            artist: if i % 2 == 0 {
                "Rplayer 440Hz".to_string()
            } else {
                "Rplayer 660Hz".to_string()
            },
            album: albums[i % albums.len()].to_string(),
            folder: folders[i % folders.len()].to_string(),
            format: if i % 3 == 0 { "FLAC" } else { "WAV" }.to_string(),
            duration_ms: 20_000 + ((i % 7) as u64) * 15_000,
            path: None,
            cover_url: None,
            accent: palette[i % palette.len()],
            play_count: ((i * 7) % 18) as u32,
            cloud: false,
            fee: None,
        })
        .collect()
}

/// 构造启动时默认的真实离线样本曲目，优先从传入音频同目录发现 sibling WAV。
pub fn default_local_catalog(primary: &std::path::Path) -> Vec<CatalogRow> {
    let base_dir = primary.parent().map(PathBuf::from);
    let make =
        |id: &str, title: &str, artist: &str, album: &str, dur: u64, accent: u32, plays: u32| {
            let candidate = base_dir.as_ref().map(|d| d.join(format!("{id}.wav")));
            #[cfg(not(any(target_arch = "wasm32", target_os = "android")))]
            let path = candidate.filter(|p| p.is_file());
            // Web 和 Android 的样本使用逻辑名称，分别从 JS 和内嵌资源读取。
            #[cfg(any(target_arch = "wasm32", target_os = "android"))]
            let path = candidate;
            CatalogRow {
                id: id.to_string(),
                online_track: None,
                source: "local".to_string(),
                title: title.to_string(),
                artist: artist.to_string(),
                album: album.to_string(),
                folder: base_dir
                    .as_ref()
                    .and_then(|d| d.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "本地曲库".to_string()),
                format: "WAV".to_string(),
                duration_ms: dur,
                path,
                cover_url: None,
                accent,
                play_count: plays,
                cloud: false,
                fee: None,
            }
        };
    let mut rows = vec![
        make(
            "low",
            "晨曦低频测试 · 440Hz",
            "Rplayer 声学实验室",
            "P0 离线基准辑",
            20_000,
            0x14b8a6,
            6,
        ),
        make(
            "high",
            "暮光高频测试 · 660Hz",
            "Rplayer 声学实验室",
            "P0 离线基准辑",
            20_000,
            0xf97316,
            4,
        ),
    ];
    if let Some(dir) = &base_dir {
        let album_wav = dir.join("album.wav");
        if album_wav.is_file() {
            rows.push(CatalogRow {
                id: "album".to_string(),
                online_track: None,
                source: "local".to_string(),
                title: "完整整轨演示 · CUE 分轨".to_string(),
                artist: "Rplayer 声学实验室".to_string(),
                album: "整轨母带参考".to_string(),
                folder: dir
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "本地曲库".to_string()),
                format: "WAV".to_string(),
                duration_ms: 300_000,
                path: Some(album_wav),
                cover_url: None,
                accent: 0x8b5cf6,
                play_count: 2,
                cloud: false,
                fee: None,
            });
        }
    }
    rows
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistBrief {
    pub id: String,
    pub name: String,
    pub description: String,
    pub track_count: usize,
    pub track_ids: Vec<String>,
    pub tracks: Vec<CatalogRow>,
    pub is_online: bool,
    pub cover_url: Option<String>,
    pub subscribed: bool,
    pub owner: Option<String>,
    pub tracks_loaded: bool,
    pub accent: u32,
}

impl PlaylistBrief {
    /// 在线歌单可能尚未加载详情，本地歌单以当前曲目列表为准。
    pub fn song_count(&self) -> usize {
        if self.is_online {
            self.track_count
        } else {
            self.track_ids.len()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistSummary {
    pub name: String,
    pub track_count: usize,
    pub accent: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumSummary {
    pub name: String,
    pub artist: String,
    pub track_count: usize,
    pub accent: u32,
}

pub fn summarize_artists(rows: &[CatalogRow]) -> Vec<ArtistSummary> {
    let mut map: std::collections::BTreeMap<&str, (usize, u32)> = std::collections::BTreeMap::new();
    for r in rows {
        let entry = map.entry(r.artist.as_str()).or_insert((0, r.accent));
        entry.0 += 1;
    }
    map.into_iter()
        .map(|(name, (track_count, accent))| ArtistSummary {
            name: name.to_string(),
            track_count,
            accent,
        })
        .collect()
}

pub fn summarize_albums(rows: &[CatalogRow]) -> Vec<AlbumSummary> {
    let mut map: std::collections::BTreeMap<&str, (&str, usize, u32)> =
        std::collections::BTreeMap::new();
    for r in rows {
        let entry = map
            .entry(r.album.as_str())
            .or_insert((r.artist.as_str(), 0, r.accent));
        entry.1 += 1;
    }
    map.into_iter()
        .map(|(name, (artist, track_count, accent))| AlbumSummary {
            name: name.to_string(),
            artist: artist.to_string(),
            track_count,
            accent,
        })
        .collect()
}

pub fn summarize_folders(rows: &[CatalogRow]) -> Vec<(String, usize)> {
    let mut map: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for r in rows {
        *map.entry(r.folder.as_str()).or_insert(0) += 1;
    }
    map.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

pub struct PageState {
    pub page: PageId,
    pub back_stack: Vec<PageId>,
    pub forward_stack: Vec<PageId>,
    pub library: Vec<CatalogRow>,
    library_order: Vec<usize>,
    pub search_query: String,
    pub search_history: Vec<String>,
    pub search_tab: SearchTab,
    pub liked_ids: HashSet<String>,
    pub liked_tab: LikedTab,
    pub favorite_tab: FavoriteTab,
    pub download_tab: DownloadTab,
    pub streaming_tab: StreamingTab,
    pub daily_archive_index: usize,
    pub selected_folder: Option<String>,
    pub selected_playlist: Option<String>,
    pub selected_artist: Option<String>,
    pub selected_album: Option<String>,
    pub sort_order: SortOrder,
    pub settings_tab: SettingsTab,
    pub onboarding_step: usize,
    pub history: Vec<CatalogRow>,
    pub history_total: usize,
    pub playlists: Vec<PlaylistBrief>,
    pub session: SessionState,
    pub user_level: Option<u32>,
    pub online_liked_ids: Vec<String>,
    pub online_liked_tracks: Vec<CatalogRow>,
    pub daily_songs: Vec<CatalogRow>,
    pub daily_limit: usize,
    pub cloud_tracks: Vec<CatalogRow>,
    pub cloud_limit: usize,
    pub cloud_count: usize,
    pub cloud_size_bytes: u64,
    pub cloud_max_size_bytes: u64,
    pub sub_albums: Vec<SubAlbumCard>,
    pub sub_artists: Vec<SubArtistCard>,
    pub online_search_results: Vec<CatalogRow>,
    pub online_search_query: String,
    pub search_local_limit: usize,
    pub search_online_limit: usize,
    pub legacy_import_available: bool,
    pub is_syncing: bool,
    pub sync_status: String,
    pub sync_error: Option<String>,
    pub last_synced_at: Option<u64>,
    pub demo_loaded: bool,
    pub local_scan_dirs: Vec<String>,
    pub local_scanning: bool,
    pub local_scan_progress: String,
    pub stats_records: Vec<crate::local_state::PlayStatRecord>,
}

impl PageState {
    // 只在用户改变排序时重排索引，保留原始曲库顺序供首页和播放队列使用。
    pub fn cycle_library_sort(&mut self) {
        self.sort_order = self.sort_order.next();
        let rows = &self.library;
        self.library_order = (0..rows.len()).collect();
        match self.sort_order {
            SortOrder::Default => self.library_order.clear(),
            SortOrder::Title => self.library_order.sort_by_key(|&i| &rows[i].title),
            SortOrder::Artist => self
                .library_order
                .sort_by_key(|&i| (&rows[i].artist, &rows[i].title)),
            SortOrder::Duration => self
                .library_order
                .sort_by_key(|&i| std::cmp::Reverse(rows[i].duration_ms)),
        }
    }

    pub fn library_row(&self, index: usize) -> &CatalogRow {
        &self.library[self.library_order.get(index).copied().unwrap_or(index)]
    }

    pub fn replace_library(&mut self, rows: Vec<CatalogRow>, demo: bool) {
        self.library = rows;
        self.demo_loaded = demo;
        self.sort_order = SortOrder::Default;
        self.library_order.clear();
    }

    pub fn navigate(&mut self, next: PageId) {
        if self.page != next {
            let prev = self.page;
            self.back_stack.push(prev);
            if self.back_stack.len() > 32 {
                self.back_stack.remove(0);
            }
            self.forward_stack.clear();
            self.page = next;
        }
    }

    pub fn go_back(&mut self) -> bool {
        if let Some(prev) = self.back_stack.pop() {
            self.forward_stack.push(self.page);
            self.page = prev;
            true
        } else {
            false
        }
    }

    pub fn go_forward(&mut self) -> bool {
        if let Some(next) = self.forward_stack.pop() {
            self.back_stack.push(self.page);
            self.page = next;
            true
        } else {
            false
        }
    }

    /// 只使用当前账号云盘里唯一匹配的录音。不同专辑的繁简字标题可能不同，
    /// 此时额外要求别名、精确时长和码率一致，避免把现场版或翻唱当成原曲。
    pub fn cloud_recording(&self, row: &CatalogRow) -> Option<String> {
        let track = row.online_track.as_ref()?;
        if row.cloud
            || track.duration == 0
            || track.artists.is_empty()
            || track.artists.iter().any(|a| a.id.is_empty() || a.id == "0")
        {
            return None;
        }
        let mut matches =
            self.cloud_tracks
                .iter()
                .filter_map(|r| r.online_track.as_deref())
                .filter(|c| {
                    c.id != track.id
                        && c.duration == track.duration
                        && c.artists == track.artists
                        && (c.title == track.title
                            || (track.comment.as_ref().is_some_and(|v| !v.trim().is_empty())
                                && c.comment == track.comment
                                && track.quality.as_ref().zip(c.quality.as_ref()).is_some_and(
                                    |(a, b)| a.bit_rate > 0 && a.bit_rate == b.bit_rate,
                                )))
                });
        let found = matches.next()?;
        matches.next().is_none().then(|| found.id.clone())
    }

    pub fn is_liked(&self, row: &CatalogRow) -> bool {
        if row.online_track.is_some() {
            self.is_logged_in() && self.online_liked_ids.contains(&row.id)
        } else {
            self.liked_ids.contains(&row.id)
        }
    }

    pub fn local_liked_indices(&self) -> Vec<usize> {
        let mut seen = HashSet::new();
        self.library
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                row.online_track.is_none()
                    && self.liked_ids.contains(&row.id)
                    && seen.insert(&row.id)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub fn local_playlist_indices(&self, pl: &PlaylistBrief) -> Vec<usize> {
        let library: std::collections::HashMap<_, _> = self
            .library
            .iter()
            .enumerate()
            .map(|(i, row)| (&row.id, i))
            .collect();
        pl.track_ids
            .iter()
            .filter_map(|id| library.get(id).copied())
            .collect()
    }

    pub fn is_logged_in(&self) -> bool {
        matches!(self.session, SessionState::Active { .. })
    }

    pub fn user_profile(&self) -> Option<&splayer_core::netease::UserProfile> {
        match &self.session {
            SessionState::Active { profile } => Some(profile),
            _ => None,
        }
    }

    pub fn total_liked_count(&self) -> usize {
        self.liked_ids.len()
            + if self.is_logged_in() {
                self.online_liked_ids.len()
            } else {
                0
            }
    }

    pub fn replace_online_likes(&mut self, mut ids: Vec<String>, tracks: Vec<OnlineTrack>) {
        let mut seen_ids = HashSet::new();
        ids.retain(|id| seen_ids.insert(id.clone()));
        // 保留 tracks 自身的歌单顺序，避免旧缓存或 likelist 乱序 ID 重排曲目。
        let mut seen_tracks = HashSet::new();
        self.online_liked_tracks = tracks
            .into_iter()
            .filter(|track| seen_ids.contains(&track.id) && seen_tracks.insert(track.id.clone()))
            .map(catalog_row_from_online)
            .collect();
        let mut aligned: Vec<String> = self
            .online_liked_tracks
            .iter()
            .map(|row| row.id.clone())
            .collect();
        aligned.extend(ids.into_iter().filter(|id| !seen_tracks.contains(id)));
        self.online_liked_ids = aligned;
        self.sync_liked_playlist();
    }

    pub fn apply_online_like(&mut self, change: &splayer_core::netease::LikeChange) {
        change.apply(
            &mut self.online_liked_ids,
            &mut self.online_liked_tracks,
            |row| &row.id,
            catalog_row_from_online,
        );
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.is_online) {
            change.apply(
                &mut pl.track_ids,
                &mut pl.tracks,
                |row| &row.id,
                catalog_row_from_online,
            );
            pl.track_count = pl.track_ids.len();
        }
    }

    pub fn merge_playlists(&mut self, summaries: &[PlaylistSummary]) {
        // 首个在线歌单由红心列表回填，其他歌单只移动已加载的曲目，避免同步时整表复制。
        let (online, local): (Vec<_>, Vec<_>) = self.playlists.drain(..).partition(|p| p.is_online);
        let mut loaded: std::collections::HashMap<_, _> = online
            .into_iter()
            .skip(1)
            .filter(|p| p.tracks_loaded)
            .map(|p| (p.id, (p.track_ids, p.tracks)))
            .collect();
        for (idx, summary) in summaries.iter().enumerate() {
            let mut brief = playlist_brief_from_summary(summary);
            if idx != 0
                && let Some((ids, tracks)) = loaded.remove(&brief.id)
            {
                brief.track_ids = ids;
                brief.tracks = tracks;
                brief.tracks_loaded = true;
            }
            self.playlists.push(brief);
        }
        self.playlists.extend(local);
    }

    pub fn sync_liked_playlist(&mut self) {
        // 与账号同步保持一致，网易云返回的首个在线歌单是「我喜欢的音乐」。
        if let Some(pl) = self.playlists.iter_mut().find(|p| p.is_online) {
            pl.track_count = self.online_liked_ids.len();
            pl.track_ids.clone_from(&self.online_liked_ids);
            pl.tracks.clone_from(&self.online_liked_tracks);
            pl.tracks_loaded = pl.tracks.len() == pl.track_ids.len();
        }
    }

    pub fn toggle_like(&mut self, id: &str) {
        if !self.liked_ids.remove(id) {
            self.liked_ids.insert(id.to_string());
        }
    }

    pub fn record_history(&mut self, row: CatalogRow) {
        self.history.retain(|r| !r.same_recording(&row));
        self.history.insert(0, row);
        if self.history.len() > 100 {
            self.history.truncate(100);
        }
    }
}

impl PageState {
    pub fn new(library: Vec<CatalogRow>) -> Self {
        Self {
            page: PageId::Home,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            library,
            library_order: Vec::new(),
            search_query: String::new(),
            search_history: vec![
                "440Hz".to_string(),
                "基准".to_string(),
                "Rplayer".to_string(),
            ],
            search_tab: SearchTab::All,
            liked_ids: HashSet::from(["low".to_string()]),
            liked_tab: LikedTab::Local,
            favorite_tab: FavoriteTab::Playlists,
            download_tab: DownloadTab::All,
            streaming_tab: StreamingTab::Songs,
            daily_archive_index: 0,
            selected_folder: None,
            selected_playlist: Some("local-samples".to_string()),
            selected_artist: None,
            selected_album: None,
            sort_order: SortOrder::Default,
            settings_tab: SettingsTab::Appearance,
            onboarding_step: 0,
            history: Vec::new(),
            history_total: 0,
            playlists: vec![
                PlaylistBrief {
                    id: "local-samples".to_string(),
                    name: "本地离线样本".to_string(),
                    description:
                        "包含 440Hz / 660Hz 合成参考音频与逐字歌词，用于离线体验与声学检验。"
                            .to_string(),
                    track_count: 2,
                    track_ids: vec!["low".to_string(), "high".to_string()],
                    tracks: Vec::new(),
                    is_online: false,
                    cover_url: None,
                    subscribed: false,
                    owner: Some("本地".to_string()),
                    tracks_loaded: true,
                    accent: 0xd97757,
                },
                PlaylistBrief {
                    id: "night-focus".to_string(),
                    name: "深夜专注 · 纯音基准".to_string(),
                    description: "安静平滑的低频与高动态参考曲目合集。".to_string(),
                    track_count: 2,
                    track_ids: vec!["low".to_string(), "high".to_string()],
                    tracks: Vec::new(),
                    is_online: false,
                    cover_url: None,
                    subscribed: false,
                    owner: Some("本地".to_string()),
                    tracks_loaded: true,
                    accent: 0x6366f1,
                },
                PlaylistBrief {
                    id: "reference-hi".to_string(),
                    name: "高频解析力试音".to_string(),
                    description: "检验输出设备高频延展与声场定位。".to_string(),
                    track_count: 1,
                    track_ids: vec!["high".to_string()],
                    tracks: Vec::new(),
                    is_online: false,
                    cover_url: None,
                    subscribed: false,
                    owner: Some("本地".to_string()),
                    tracks_loaded: true,
                    accent: 0x14b8a6,
                },
            ],
            session: SessionState::Anonymous,
            user_level: None,
            online_liked_ids: Vec::new(),
            online_liked_tracks: Vec::new(),
            daily_songs: Vec::new(),
            daily_limit: 50,
            cloud_tracks: Vec::new(),
            cloud_limit: 120,
            cloud_count: 0,
            cloud_size_bytes: 0,
            cloud_max_size_bytes: 0,
            sub_albums: Vec::new(),
            sub_artists: Vec::new(),
            online_search_results: Vec::new(),
            online_search_query: String::new(),
            search_local_limit: 50,
            search_online_limit: 50,
            legacy_import_available: false,
            is_syncing: false,
            sync_status: String::new(),
            sync_error: None,
            last_synced_at: None,
            demo_loaded: false,
            local_scan_dirs: Vec::new(),
            local_scanning: false,
            local_scan_progress: String::new(),
            stats_records: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_match_requires_a_unique_recording_even_with_a_shared_alias() {
        let original: OnlineTrack = serde_json::from_value(serde_json::json!({
            "source":"netease","id":"10","title":"雨後","comment":"After Rain",
            "artists":[{"id":"11","name":"甲"}],"duration":298293,
            "quality":{"codec":"flac","bitRate":919162,"bitsPerSample":16,"sampleRate":44100,"channels":2}
        })).unwrap();
        let mut cloud = original.clone();
        cloud.id = "20".into();
        cloud.cloud = Some(true);
        cloud.title = "雨后".into();
        let row = catalog_row_from_online(original);
        let mut pages = PageState::new(vec![]);
        pages
            .cloud_tracks
            .push(catalog_row_from_online(cloud.clone()));
        assert_eq!(pages.cloud_recording(&row).as_deref(), Some("20"));
        cloud.id = "21".into();
        pages
            .cloud_tracks
            .push(catalog_row_from_online(cloud.clone()));
        assert!(pages.cloud_recording(&row).is_none());
        cloud.artists[0].id = "12".into();
        pages.cloud_tracks = vec![catalog_row_from_online(cloud.clone())];
        assert!(pages.cloud_recording(&row).is_none());
        cloud.artists[0].id = "11".into();
        cloud.duration += 1000;
        pages.cloud_tracks = vec![catalog_row_from_online(cloud)];
        assert!(pages.cloud_recording(&row).is_none());
    }

    #[test]
    fn sorting_keeps_original_track_ids_and_resets_after_replacement() {
        let mut pages = PageState::new(sample_catalog(20));
        let first = pages.library[0].id.clone();
        pages.library[0].title = "zzzz".into();
        pages.library[1].title = "000".into();
        pages.cycle_library_sort();
        assert_eq!(pages.library_row(0).id, pages.library[1].id);
        assert_eq!(pages.library[0].id, first);
        pages.replace_library(sample_catalog(1), true);
        assert_eq!(pages.library_row(0).id, first);
        let catalog = sample_catalog(10_000);
        let hits = filter_catalog(&catalog, "09999");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "t-09998");
        assert_eq!(LEGACY_PAGE_PARITY.len(), 21);
    }
}
