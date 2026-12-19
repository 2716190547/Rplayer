//! 负责派生键和决定何时启动任务。磁盘和 IndexedDB 的读写留在宿主。

pub enum Source<'a> {
    Netease {
        id: &'a str,
        quality: &'a str,
    },
    QqMusic(&'a str),
    Kugou(&'a str),
    Streaming {
        server: &'a str,
        original_id: &'a str,
    },
}

impl Source<'_> {
    /// 拒绝会破坏四段边界的标识，防止一个来源匹配到另一个服务器的记录。
    pub fn key(&self) -> Option<String> {
        let (kind, provider, id, quality) = match *self {
            Self::Netease { id, quality } => ("o", "netease", id, quality),
            Self::QqMusic(id) => ("o", "qqmusic", id, ""),
            Self::Kugou(id) => ("o", "kugou", id, ""),
            Self::Streaming {
                server,
                original_id,
            } => ("s", server, original_id, ""),
        };
        if provider.is_empty()
            || id.is_empty()
            || [provider, id, quality].iter().any(|s| s.contains(':'))
        {
            return None;
        }
        Some(format!("{kind}:{provider}:{id}:{quality}"))
    }

    /// 先精确匹配，之后只替换网易云的音质段。兼容旧自检里的音质名称，不查三段样例键。
    pub fn candidates(&self) -> Vec<String> {
        let Some(key) = self.key() else {
            return Vec::new();
        };
        let mut keys = vec![key];
        if let Self::Netease { id, quality } = *self {
            for level in [
                "hi-res", "hires", "lossless", "hq", "exhigh", "sq", "standard", "lq",
            ] {
                if level != quality {
                    keys.push(Self::Netease { id, quality: level }.key().unwrap());
                }
            }
        }
        keys
    }
}

/// 每个等待下载的任务只允许发出一次，切歌或换源时取消。
/// 活动项由宿主读取。跨会话任务用 Request，单曲会话内也可使用本地文件名。
pub fn take_due<T: PartialEq>(pending: &mut Option<T>, current: &T, position_ms: u64) -> Option<T> {
    if pending.as_ref() != Some(current) {
        *pending = None;
    }
    if position_ms < 15_000 {
        return None;
    }
    pending.take()
}
