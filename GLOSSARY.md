# SPlayer Domain Model

SPlayer 音乐播放器在 Web 与桌面跨端环境下的核心领域概念与专用术语。

## Language

**Track**:
音频库或播放队列中的单曲元数据实体，包含歌曲标识、标题、歌手、封面及源类型。
_Avoid_: Song, music item

**Track Source**:
歌曲播放时实际解析出的可播放音频地址流或本地文件句柄。
_Avoid_: Audio URL, play URL

**Audio Cache**:
存储在本地存储（桌面端为文件系统，Web 端为 IndexedDB）中的完整音频二进制实体（Blob），供离线或断网环境下即时回放。
_Avoid_: Buffer, stream cache

**Offline Package**:
离线环境下将音频二进制（Blob）、解析歌词及封面图像组合封装的完整回放数据集合。
_Avoid_: Cache entry, song archive

**Track Preloader**:
利用网络正常窗口期，在后台静默解析并下载队列中后续待播曲目音频及元数据的调度机制。
_Avoid_: Buffer ahead, prefetcher

**LRU Eviction**:
当音频缓存总量超出预设配额时，依据最近最少访问时间自动清理陈旧音频的淘汰策略。
_Avoid_: Clear cache, flush
