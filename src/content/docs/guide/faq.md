---
title: FAQ
description: Frequently asked questions about Rplayer.
---

### What is Rplayer?

Rplayer is an open-source, cross-platform music player built with **Rust** and **Rune** under the **AGPL-3.0** license, evolving from SPlayer-Tauri with UI inspiration from SPlayer-Next (@imsyy).

### Is Rplayer an Electron app?

No. Desktop builds use Rune's GPU-native rendering with no Electron or Chromium bundled. The Web target compiles directly to standalone WebAssembly.

### How do I receive Beta prerelease updates?

Go to **Settings → About** and toggle on **Receive Beta Updates**. When enabled, Rplayer checks both stable releases and prereleases on GitHub Releases using SemVer ordering. When disabled, prerelease builds are skipped — though users currently on a beta version will still be notified about newer stable releases.

### Will Rplayer overwrite SPlayer.app or its data?

No. On macOS, Rplayer installs to `/Applications/Rplayer.app` and leaves `/Applications/SPlayer.app` untouched. Preferences and credentials are stored separately in Rplayer's data directory, and legacy account import is strictly read-only.

### Does Rplayer support Subsonic, Navidrome, or Jellyfin?

Not yet. Streaming server support and online audio file downloads are unavailable in the current release. Exporting active lyrics to `.lrc` is supported.
