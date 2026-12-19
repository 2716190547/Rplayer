//! 将 `splayer_core::cache` 的键隔离与 15 秒触发规则接到原生离线包存储与可取消下载。

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use splayer_core::cache::{Source, take_due};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::watch;

const MANIFEST_FILE: &str = "manifest.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OfflinePackageMeta {
    pub key: String,
    pub dir_name: String,
    pub mime: String,
    pub byte_size: u64,
    pub last_accessed_ms: u64,
    pub has_cover: bool,
    pub has_lyrics: bool,
}

#[derive(Debug, Clone)]
pub struct LoadedOfflinePackage {
    pub meta: OfflinePackageMeta,
    pub audio_path: PathBuf,
    pub cover_path: Option<PathBuf>,
    pub lyrics_path: Option<PathBuf>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    version: u32,
    entries: BTreeMap<String, OfflinePackageMeta>,
}

/// 原子写文件：先写同目录临时文件再 rename，避免中断留下损坏索引
pub fn write_file_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = target.parent().ok_or("invalid target path")?;
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    // 同一封面的缩略图和大图可能由不同线程同时回填。
    let tmp = target.with_extension(format!(
        "tmp-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
    file.write_all(bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    fs::rename(&tmp, target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

fn dir_name_for_key(key: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(key.as_bytes());
    hex::encode(hasher.finalize())[..24].to_string()
}

/// 原生离线包存储（音频 + 可选封面 + 可选歌词），按四段缓存键隔离
pub struct OfflineCacheStore {
    root: PathBuf,
    manifest: Manifest,
}

impl OfflineCacheStore {
    pub fn open(root: &Path) -> Result<Self, String> {
        fs::create_dir_all(root.join("pkg")).map_err(|e| e.to_string())?;
        fs::create_dir_all(root.join("tmp")).map_err(|e| e.to_string())?;
        let manifest_path = root.join(MANIFEST_FILE);
        let manifest = if manifest_path.exists() {
            let raw = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
            serde_json::from_str(&raw).map_err(|e| format!("manifest corrupted: {e}"))?
        } else {
            Manifest {
                version: 1,
                entries: BTreeMap::new(),
            }
        };
        Ok(Self {
            root: root.to_path_buf(),
            manifest,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn len(&self) -> usize {
        self.manifest.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.manifest.entries.is_empty()
    }

    pub fn total_bytes(&self) -> u64 {
        self.manifest.entries.values().map(|e| e.byte_size).sum()
    }

    fn persist_manifest(&self) -> Result<(), String> {
        let json = serde_json::to_vec_pretty(&self.manifest).map_err(|e| e.to_string())?;
        write_file_atomic(&self.root.join(MANIFEST_FILE), &json)
    }

    /// 按精确四段键优先、网易云同 ID 音质回退的规则查询离线包；跨来源与跨服务器绝不互查
    pub fn lookup(&mut self, source: &Source<'_>, now_ms: u64) -> Option<LoadedOfflinePackage> {
        let matched_key = source
            .candidates()
            .into_iter()
            .find(|cand| {
                self.manifest.entries.get(cand).is_some_and(|meta| {
                    self.root
                        .join("pkg")
                        .join(&meta.dir_name)
                        .join("audio.bin")
                        .exists()
                })
            })?;

        let entry = self.manifest.entries.get_mut(&matched_key)?;
        entry.last_accessed_ms = now_ms;
        let meta = entry.clone();
        let pkg_dir = self.root.join("pkg").join(&meta.dir_name);
        let audio_path = pkg_dir.join("audio.bin");
        let cover_path = meta
            .has_cover
            .then(|| pkg_dir.join("cover.bin"))
            .filter(|p| p.exists());
        let lyrics_path = meta
            .has_lyrics
            .then(|| pkg_dir.join("lyrics.json"))
            .filter(|p| p.exists());
        let _ = self.persist_manifest();

        Some(LoadedOfflinePackage {
            meta,
            audio_path,
            cover_path,
            lyrics_path,
        })
    }

    /// 保存完整离线包（音频、可选封面、可选歌词），通过临时目录原子替换避免半截写入
    pub fn save_package(
        &mut self,
        source: &Source<'_>,
        audio: &[u8],
        mime: &str,
        cover: Option<&[u8]>,
        lyrics_json: Option<&str>,
        now_ms: u64,
    ) -> Result<OfflinePackageMeta, String> {
        let key = source.key().ok_or("invalid or ambiguous cache key")?;
        let dir_name = dir_name_for_key(&key);
        let tmp_dir = self.root.join("tmp").join(format!("{dir_name}-{}", now_ms));
        let final_dir = self.root.join("pkg").join(&dir_name);

        let _ = fs::remove_dir_all(&tmp_dir);
        fs::create_dir_all(&tmp_dir).map_err(|e| e.to_string())?;

        let write_result = (|| -> Result<u64, String> {
            let mut total = audio.len() as u64;
            fs::write(tmp_dir.join("audio.bin"), audio).map_err(|e| e.to_string())?;
            if let Some(c) = cover {
                fs::write(tmp_dir.join("cover.bin"), c).map_err(|e| e.to_string())?;
                total += c.len() as u64;
            }
            if let Some(l) = lyrics_json {
                fs::write(tmp_dir.join("lyrics.json"), l.as_bytes()).map_err(|e| e.to_string())?;
                total += l.len() as u64;
            }
            Ok(total)
        })();

        let byte_size = match write_result {
            Ok(n) => n,
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp_dir);
                return Err(e);
            }
        };

        if final_dir.exists() {
            fs::remove_dir_all(&final_dir).map_err(|e| e.to_string())?;
        }
        fs::rename(&tmp_dir, &final_dir).map_err(|e| {
            let _ = fs::remove_dir_all(&tmp_dir);
            e.to_string()
        })?;

        let meta = OfflinePackageMeta {
            key: key.clone(),
            dir_name,
            mime: mime.to_string(),
            byte_size,
            last_accessed_ms: now_ms,
            has_cover: cover.is_some(),
            has_lyrics: lyrics_json.is_some(),
        };
        self.manifest.entries.insert(key, meta.clone());
        self.persist_manifest()?;
        Ok(meta)
    }

    /// 按最久未使用顺序淘汰，直到总字节数不超过 `max_bytes`
    pub fn evict_lru_over(&mut self, max_bytes: u64) -> Result<usize, String> {
        let mut total = self.total_bytes();
        if total <= max_bytes {
            return Ok(0);
        }
        let mut order: Vec<(u64, String, String, u64)> = self
            .manifest
            .entries
            .values()
            .map(|e| (e.last_accessed_ms, e.key.clone(), e.dir_name.clone(), e.byte_size))
            .collect();
        order.sort_by_key(|item| item.0);

        let mut removed = 0;
        for (_, key, dir_name, size) in order {
            if total <= max_bytes {
                break;
            }
            let _ = fs::remove_dir_all(self.root.join("pkg").join(&dir_name));
            self.manifest.entries.remove(&key);
            total = total.saturating_sub(size);
            removed += 1;
        }
        if removed > 0 {
            self.persist_manifest()?;
        }
        Ok(removed)
    }

    /// 复用 `splayer_core::cache::take_due`：14,999 ms 不下载，15,000 ms 仅触发一次，
    /// 下载途中收到取消信号立即丢弃临时数据。
    #[allow(clippy::too_many_arguments)]
    pub async fn download_if_due<T: PartialEq>(
        &mut self,
        pending: &mut Option<T>,
        current: &T,
        position_ms: u64,
        source: &Source<'_>,
        url: &str,
        cover: Option<&[u8]>,
        lyrics_json: Option<&str>,
        cancel: &mut watch::Receiver<bool>,
        now_ms: u64,
    ) -> Result<Option<OfflinePackageMeta>, String> {
        if take_due(pending, current, position_ms).is_none() {
            return Ok(None);
        }

        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .read_timeout(Duration::from_secs(20))
            .build()
            .map_err(|e| e.to_string())?;

        let send_res = tokio::select! {
            biased;
            _ = cancel.changed() => return Ok(None),
            res = client.get(url).send() => res,
        };
        let mut resp = send_res.map_err(|e| e.to_string())?;
        if !resp.status().is_success() {
            return Err(format!("unexpected status: {}", resp.status().as_u16()));
        }
        let mime = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("audio/mpeg")
            .to_string();

        let mut buf = Vec::new();
        loop {
            let chunk_res = tokio::select! {
                biased;
                _ = cancel.changed() => return Ok(None),
                res = resp.chunk() => res,
            };
            match chunk_res.map_err(|e| e.to_string())? {
                Some(chunk) => buf.extend_from_slice(&chunk),
                None => break,
            }
        }

        let meta = self.save_package(source, &buf, &mime, cover, lyrics_json, now_ms)?;
        Ok(Some(meta))
    }
}
