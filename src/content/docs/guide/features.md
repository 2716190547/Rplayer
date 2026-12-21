---
title: Features & Boundaries
description: What Rplayer implements today and what is still planned.
---

## Implemented Today

- **Playback**: Local audio & built-in offline samples, preview-then-seek progress bar, Repeat all / Repeat one / Shuffle, EQ modal, speed/pitch modal, and sleep timer modal.
- **Local Library (`splayer-native`)**: SQLite `library.db`, directory scanning (`walkdir`), CUE sheet parsing, tag editing (`lofty`), local audio proxy, offline cache, and OpenCC Simplified/Traditional mapping.
- **Lyrics Engine (`splayer-core`)**: `.json` (P0 timeline), `.ttml`, `.yrc`, plain `.qrc`, `.lrc`, paired `.trans.lrc` and `.roma.lrc`, timing offset (`-10s` to `+10s`), player-bar lyric line, temporary import, and `.lrc` export.
- **NetEase Cloud Music (Optional)**: Desktop QR login, Cookie login, read-only legacy SPlayer-Tauri credential migration (`0600`), deduplicated local/online Liked tabs, playlists, daily recommendations, cloud disk view, artist top-song pagination, album tracks, and hot/latest song comments (comments also available on native mobile).
- **Desktop & Adaptive UI**: 3-state theme (`System`, `Light`, `Dark`), 3 layout modes, Warm Paper × Calm Cerulean default palette + adaptive cover accents, fused Windows titlebar, macOS menu bar tray lightweight background mode, optional global playback hotkeys with conflict rollback, and linked fullscreen open/close motion.
- **About & Beta Channel**: Localized official website links, Releases/GitHub/License links, GitHub Releases checker, and opt-in **Receive Beta Updates** toggle (`include_beta_updates`).

## Not Yet Available

- Streaming servers (**Subsonic / Navidrome / Jellyfin**).
- Online audio downloads (only `.lrc` lyrics export is supported).
- Account sync on native mobile (currently focused on sample playback, anonymous search, and comments).
- Unattended binary replacement (awaits Ed25519 signing key configuration).
