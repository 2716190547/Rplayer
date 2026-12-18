# Web 端音频离线缓存与预加载方案选型

在 iOS Safari / PWA 弱网（如高铁无信号隧道）场景下，为实现平滑无缝且支持 Seek 的离线播放，选用 **IndexedDB Blob 存储 + Object URL 播放**，而非 Service Worker 拦截 CacheStorage。

## Context

iOS WebKit（Safari / PWA）在处理 `<audio>` 标签与 Service Worker 拦截媒体流时存在长期未修复的缺陷：WebKit 严格依赖 HTTP 206 Partial Content (Range 请求)，若 Service Worker 响应 200 或切片实现不规范，会导致音频无法拖动进度（Seek）、切片播放失败甚至无声中断。同时，Service Worker 在 iOS 锁屏及内存吃紧时易被系统挂起。

## Decision

1. **存储介质**：采用浏览器标准 **IndexedDB** 存储完整音频文件二进制（`Blob`），并同时固化对应的歌词文本与封面位图（`Offline Package`）。
2. **播放接入**：播放器加载离线音频时，由 `audioSource.ts` 命中缓存并调用 `URL.createObjectURL(blob)` 转换为本地对象地址，直接交付 HTML5 `<audio>` 播放。WebKit 对 Blob URL 内置切片支持，可完美原生 Seek。
3. **内存安全**：采用单曲作用域管理 Object URL，仅在切入下一首曲目后显式调用 `URL.revokeObjectURL()` 释放，杜绝内存泄漏。
4. **后台预读**：在曲目播放满 15 秒后触发静默预载（`nextTrackPreloader`），下载后续待播音频至 IndexedDB；若遇完全无网，则平滑降级至队列中最近已缓存曲目。

## Consequences

- **正面影响**：零 Service Worker 复杂度，彻底避开 iOS WebKit Range 请求与跨域代理拦截的深坑；离线环境下无论是音频还是歌词、封面均完整可用。
- **负面影响/约束**：IndexedDB 存储大二进制在较老浏览器上需注意事务读写性能；需通过 LRU 算法严格控制总量（默认 1.5GB），防止占用过多 iOS PWA 存储空间。
