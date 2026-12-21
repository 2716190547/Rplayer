---
title: 常见问题
description: 关于 Rplayer 的常见问题与解答。
---

### Rplayer 是什么？

Rplayer 是一款基于 **Rust + Rune** 构建的开源跨平台音乐播放器（**AGPL-3.0**），演进自 SPlayer-Tauri，界面与交互参考自 SPlayer-Next（@imsyy）。

### Rplayer 是 Electron 应用吗？

不是。桌面端使用 Rune GPU 原生后端直接绘制，不随应用分发 Electron 或 Chromium；Web 端编译为独立的 WebAssembly 静态站。

### 如何接收 Beta 测试版更新？

在「**设置 → 关于**」开启「**接收 Beta 测试版更新**」。开启后按 SemVer 规则同时比对正式版与预发布版；关闭时仅提醒更高的正式版（如果当前已在测试版，仍会提示升级到更高正式版）。

### 安装 Rplayer 会覆盖旧版 SPlayer.app 或其数据吗？

不会。macOS 安装到 `/Applications/Rplayer.app`，保留 `/Applications/SPlayer.app`；配置和凭据保存在独立的 Rplayer 数据目录，旧版账号迁移为只读操作。

### 目前支持 Subsonic / Navidrome / Jellyfin 吗？

暂不支持。流媒体服务器连接与在线音频下载在当前版本中不可用；支持将当前歌词导出为 `.lrc`。
