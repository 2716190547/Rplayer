---
title: Lyrics Engine
description: Supported word-by-word lyric formats, sidecar matching order, timing offset, and LRC export.
---

## Supported Formats & Priority

When playing a local audio file, Rplayer searches for a sidecar lyric file with the same stem in this exact order:

1. `.json` — P0 word-level timeline format
2. `.ttml` — Apple Music–style timed text XML
3. `.yrc` — word-by-word lyric format
4. `.qrc` — plain-text word-by-word lyric format
5. `.lrc` — classic line-timed lyrics

Text lyric files can optionally pair with sibling `.trans.lrc` (translation) and `.roma.lrc` (romanization) files. All files must be UTF-8 encoded and at most **4 MiB** each.

## Controls

- **Timing offset**: Adjust from `-10.0s` to `+10.0s` in **Settings → Lyric** (positive values advance lyrics; tap the middle readout to reset to `0.0s`).
- **Translation toggle**: Show or hide translations below the main lyric line in the fullscreen player.
- **Player-bar lyrics**: Replace the artist subtitle with the active lyric line during playback.
- **Import & Export**: Load a temporary UTF-8 lyric file for the current track, or export the active lyrics to `.lrc` (with optional translated lines at matching timestamps).
