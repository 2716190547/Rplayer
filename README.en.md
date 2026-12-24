<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/brand/lockup-horizontal-dark.svg">
  <img src="assets/brand/lockup-horizontal-color.svg" width="240" alt="Rplayer Logo" />
</picture>

# Rplayer

**Fast, native cross-platform music player built with Rust & Rune — targeting macOS, Windows, Linux, iOS, Android, and WebAssembly.**

[![Release](https://img.shields.io/github/v/release/2716190547/Rplayer?include_prereleases&label=Release&color=3D6599&style=flat-square)](https://github.com/2716190547/Rplayer/releases)
[![Rust](https://img.shields.io/badge/Rust-1.100.0-AD583B?logo=rust&logoColor=white&style=flat-square)](Cargo.toml)
[![UI](https://img.shields.io/badge/UI-Rune%20GPU%20Native-3D6599?style=flat-square)](https://github.com/anomalyco/rune)
[![Platforms](https://img.shields.io/badge/Platform-macOS%20%7C%20Windows%20%7C%20Linux%20%7C%20iOS%20%7C%20Android%20%7C%20Web-485260?style=flat-square)](#download-and-install)
[![License](https://img.shields.io/badge/License-AGPL--3.0-537566?style=flat-square)](LICENSE)

[简体中文](README.md) · **English** · [Official Website](https://2716190547.github.io/Rplayer/) · [Download](https://github.com/2716190547/Rplayer/releases) · [llms.txt](https://2716190547.github.io/Rplayer/llms.txt) · [GitHub Repo](https://github.com/2716190547/Rplayer)

</div>

---

## Why Rplayer?

**Rplayer** is an open-source, GPU-native **music player written in Rust** using the **Rune** UI framework. It replaces heavy Electron/Chromium desktop wrappers with a single native codebase aimed at desktop, mobile, and WebAssembly—combining a local SQLite music library, multi-format word-by-word lyrics (`.ttml`, `.yrc`, `.qrc`, `.lrc`), and optional NetEase Cloud Music integration.

- **Lightweight Native UI (No Electron)**: Built with **Rust 1.100.0** and **Rune**, keeping rendering smooth and letting macOS enter a lightweight tray background mode (stopping UI animations and freeing GPU surfaces while audio keeps playing).
- **Rich Word-by-Word Lyrics**: Supports `.json` (P0 timeline), `.ttml`, `.yrc`, plain-text `.qrc`, and `.lrc` with paired `.trans.lrc` translations and `.roma.lrc` romanizations, plus timing offset control and LRC export.
- **Local Library + Optional Cloud Sync**: Manages local folders with SQLite, CUE sheet parsing, and tag editing via `lofty`, alongside optional desktop NetEase Cloud Music sign-in (QR code, Cookie, or read-only SPlayer-Tauri migration) and song comments.
- **Warm Paper × Calm Cerulean Design**: Default three-state appearance (`System`, `Light`, `Dark`), three layout modes (`Default`, `Full Sidebar`, `Floating Dock`), adaptive cover-color extraction with contrast checks, and an opt-in Beta update channel.

> The `main` branch is structured around the Rust + Rune workspace. The legacy Vue 3 + TypeScript + Tauri 2 baseline source is preserved in Git history at commit `a484fb2`.

---

## Highlights & Feature Matrix

| Area | Capabilities |
| --- | --- |
| **Playback & Audio Controls** | Plays local audio files and built-in offline samples (`low.wav` / `high.wav`); Repeat all / Repeat one / Shuffle; Equalizer modal, playback speed/pitch modal, sleep timer modal; draggable progress bar with preview-then-seek. |
| **Lyrics Engine** | Parses `.json` (P0 timeline), `.ttml`, `.yrc`, plain-text `.qrc`, and `.lrc` (plus `.trans.lrc` and `.roma.lrc`, UTF-8, up to 4 MiB each); live timing offset (`-10s` to `+10s`); toggleable translation; player-bar lyric line; temporary external lyric import and LRC export. |
| **Local Music Library** | Native SQLite library (`rusqlite`), directory scanning (`walkdir`), CUE sheet parsing, audio metadata tag reading/editing (`lofty`), local audio proxy, offline cache, and OpenCC Simplified/Traditional conversion. |
| **NetEase Cloud Music (Optional)** | Desktop QR code login, Cookie login, and read-only one-click migration from legacy SPlayer-Tauri credentials (stored separately under Rplayer's data directory with `0600` permissions); deduplicated local vs. online Liked counts; playlists, daily recommendations, cloud disk view, artist top-song pagination, album tracks, and hot/latest song comments (comments also supported on native mobile). |
| **Cross-Platform Layouts & Brand** | Adaptive desktop and compact mobile shells (with floating dock & drawer); fused Windows titlebar; three layouts (*Default*, *Full Sidebar*, *Floating Dock*); three-state theme (*System*, *Light*, *Dark*); Cerulean default palette, user presets, and cover-extracted accents; linked fullscreen open/close animation respecting reduced motion. |
| **Updates & Official Website** | Built-in GitHub Releases update checker in **Settings → About** with an opt-in **Receive Beta Updates** switch (`include_beta_updates`), plus direct links to the bilingual official website, releases, and source code. Updates link safely to official GitHub Releases rather than auto-installing unsigned binaries. |
| **Desktop Integration** | macOS menu bar tray with lightweight background mode; configurable global playback hotkeys with conflict rollback on desktop; in-app keyboard shortcuts suspended while typing in text fields. |

---

## Architecture & Tech Stack

```mermaid
flowchart LR
    Local["Local Audio, CUE & Lyrics"] --> Native["splayer-native"]
    Cloud["NetEase EAPI & GitHub Releases"] --> Native
    subgraph Core["splayer-core (Host-Independent)"]
        Playback["Playback Clock & Queue"]
        Lyrics["TTML / YRC / QRC / LRC Parser"]
        Models["Sanitized Models & Cache Policy"]
        SemVer["SemVer & Beta Update Channel"]
    end
    Native --> App["apps/splayer (Rune UI)"]
    UI["splayer-ui"] --> App
    State["splayer-state"] --> App
    Core --> App
    App --> Targets["macOS · Windows · Linux · iOS · Android · Web (WASM)"]
```

| Layer | Technology | Role in Rplayer |
| --- | --- | --- |
| **Language & Toolchain** | **Rust `1.100.0`** | Single workspace targeting desktop, mobile, and WebAssembly (`Cargo.toml`). |
| **Cross-Platform UI** | **Rune** ([workspace pin](Cargo.toml)) | GPU-accelerated native rendering, media playback, tray, SVG/image caching, text editing, virtual lists, and `web-browser` WASM boot. |
| **[Design system](crates/splayer-ui/README.md)** | `splayer-ui` | Theme colors, brand assets, responsive layouts, navigation, settings controls and song rows. |
| **Shared Core (`splayer-core`)** | Pure Rust + `serde` + `roxmltree` | Host-independent playback clock, queue, `.ttml`/`.yrc`/`.qrc`/`.lrc` parsers, request sequence guards, cache policy, sanitized NetEase models, and SemVer update channel selection. |
| **Native Services (`splayer-native`)** | `rusqlite`, `lofty`, `walkdir`, `reqwest`, `tokio`, `sha2`, `aes` | SQLite library, scanner, CUE parsing, tag editor, local audio proxy, UNM source resolver, offline cache, legacy account migration, EAPI client, and GitHub Releases update check. |
| **Icons & Text Conversion** | **Lucide** (ISC) · **OpenCC** | Crisp vector UI icons extracted to `crates/splayer-ui/src/icons.rs` and Simplified/Traditional Chinese mapping in `crates/splayer-zh/src/lib.rs`. |

### Repository Layout

```text
Rplayer/
├── apps/splayer/          # Rune cross-platform client (UI, views, settings, updater, tray, brand, Web entry)
├── crates/
│   ├── splayer-core/      # Host-independent core (playback, queue, lyrics, requests, cache, netease, update)
│   ├── splayer-native/    # Native services (SQLite library, scanner, CUE, tags, proxy, UNM, migration, EAPI, update)
│   ├── splayer-state/     # Page models, session restoration, listening statistics and desktop controls
│   ├── splayer-ui/        # Design system, icons, brand assets and shared Rune components
│   └── splayer-zh/        # Simplified and Traditional Chinese conversion tables
├── assets/brand/          # Rplayer original brand vector masters & palette tokens
├── packaging/             # Multi-platform icons, macOS AppIcon.icon, Windows NSIS, Linux desktop, iOS/Android manifests
├── scripts/               # Sample generation, macOS install script, multi-platform packaging & brand tests
├── docs/                  # Migration specs (rust-rune.md), task trackers, brand guidelines, release notes
├── README.md              # Simplified Chinese documentation (default)
├── README.en.md           # English documentation
└── llms.txt               # Structured factual summary for AI assistants & crawlers
```

---

## Download and Install

Download releases from **[GitHub Releases](https://github.com/2716190547/Rplayer/releases)** or the **[Rplayer Official Website](https://2716190547.github.io/Rplayer/download/)**, and verify integrity with `SHA256SUMS`.

**Latest release: `v0.2.3`** ([Release notes](docs/releases/v0.2.3.md)) — Android now uses a permanent signing key and supports in-app update downloads. This release also fixes background playback interruptions and restores system back animations.

| Platform | Package | Verification Status | Install Instructions |
| --- | --- | --- | --- |
| **macOS 13+ (Apple Silicon)** | `macos-arm64.dmg` / `.zip` | Verified locally | Drag `Rplayer.app` into `/Applications`. Ad-hoc signed (not Apple-notarized). |
| **Windows `x86_64`** | `windows-x86_64-setup.exe` / `.zip` | Cross-built & CI-packaged; awaiting device test | Run the installer or extract the ZIP and launch `Rplayer/bin/Rplayer.exe`. Unsigned. |
| **Linux `x86_64` / `ARM64`** | `linux-{x86_64,aarch64}.{deb,tar.gz}` | CI-packaged on Ubuntu 24.04; awaiting device test | Install the `.deb` or run `Rplayer/bin/splayer` (requires desktop graphics and GStreamer plugins). |
| **Android 8+** | `android-{arm64-v8a,x86_64}-test.apk` | Awaiting device testing | Most phones use arm64-v8a. See [Android updates](#android-updates) before migrating. |
| **iOS 15+ (Device / Simulator)** | `ios-arm64-unsigned.ipa` / `ios-simulator-arm64.zip` | Packaged locally; awaiting device test | Device IPA is unsigned and requires your own Apple signing & provisioning profile. |
| **Web (WASM)** | `web-wasm.zip` | Verified in Chromium 156 | Extract and serve over HTTP (e.g. `python3 -m http.server 8080`). |

### Current Limitations (Transparent Status)

- Streaming servers (**Subsonic / Navidrome / Jellyfin**) are **not yet implemented**.
- Online audio file downloads are **unavailable** in the current version (lyrics export to `.lrc` is supported).
- Native mobile builds currently focus on sample playback, online search, and comments; full account sync is still in progress.
- Android releases use a permanent signing key. Desktop updates verify downloads against `SHA256SUMS` from the same GitHub Release. This check alone cannot verify the publisher’s identity.

---

## Default Keyboard Shortcuts

In-app shortcuts are automatically suspended while editing text fields and can be toggled under **Settings → Hotkeys**:

| Action | Shortcut |
| --- | --- |
| Play / Pause | `Space` |
| Seek −5s / +5s | `←` / `→` |
| Previous / Next track | `Shift + ←` / `Shift + →` |
| Volume −5% / +5% | `↓` / `↑` |
| Mute / Unmute | `M` |
| Toggle playback queue | `Q` |
| Toggle fullscreen player | `F` |
| Dismiss topmost panel / modal | `Esc` |

Desktop builds also support optional **global playback hotkeys** (disabled by default) with automatic rollback when registration conflicts occur.

---

## Build from Source

Requires **Rust `1.100.0`** and **Node.js 24** (to generate offline synthetic test samples). First build fetches the pinned Rune commit declared in [`Cargo.toml`](Cargo.toml).

```sh
git clone https://github.com/2716190547/Rplayer.git
cd Rplayer
node scripts/generate_p0_samples.mjs
cargo +1.100.0 run --locked --release -p splayer
cargo +1.100.0 run --locked --release -p splayer -- fixtures/p0-01/high.wav
cargo +1.100.0 test --locked --release --workspace
```

You can pass any local audio path as the CLI argument. A sibling `.png` with the same stem is loaded as the cover art. Sidecar lyrics are matched in order: `.json` (P0 timeline), `.ttml`, `.yrc`, `.qrc` (plain text), `.lrc`, optionally paired with `.trans.lrc` and `.roma.lrc`.

### Android updates

The v0.2.1 and v0.2.2 test builds have different signing certificates. Install the first release with a permanent signature manually from GitHub Releases. It uses `local.rplayer.android` and can coexist with `local.rplayer.prototype`. Sign in again in the new app. Keep the old app until you have backed up any local data you need.

For subsequent releases, use **Settings → About → Software Updates**. Rplayer checks the APK checksum, package name, signer and version before Android asks you to confirm installation. If Android asks for permission, return to Rplayer after granting it and tap Install again. The filename retains the `-test.apk` suffix for existing download links.

### macOS Local Packaging & Multi-Platform Releases

```sh
bash scripts/install_macos_app.sh --package-only  # Package to target/macos/Rplayer.app
bash scripts/install_macos_app.sh                 # Build, install, and relaunch /Applications/Rplayer.app
bash scripts/package_release.sh <platform>        # macos | windows | linux | android | ios | web
```

On an Apple Silicon Mac with Xcode, jq and an authenticated GitHub CLI, update the workspace version, Android manifest and `docs/releases/v<version>.md`. Push the clean release commit to `main`. Both builds can run in parallel. Publish from the same commit with the successful packages run ID.

Configure [Android signing](packaging/android/SIGNING.md) first. Stable and beta releases share a signing key and a single increasing `versionCode`.

~~~sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
bash scripts/stage_macos_release.sh  # Upload macOS DMG and ZIP, unsigned iOS IPA and simulator ZIP to a draft
gh workflow run packages.yml --ref main  # Build 9 Windows, Linux, Android and Web packages
gh workflow run prerelease.yml --ref main -f run_id=<run-id>
~~~

The publish workflow verifies both sets of SHA256 digests and publishes all 13 packages with `SHA256SUMS`. Stable releases also redeploy the website.

`install_macos_app.sh` only manages `/Applications/Rplayer.app` and never overwrites `/Applications/SPlayer.app`. See [`.github/workflows/packages.yml`](.github/workflows/packages.yml) for full CI environment dependencies, [`docs/specs/rust-rune.md`](docs/specs/rust-rune.md) for the migration roadmap, and [`docs/specs/rplayer-brand.md`](docs/specs/rplayer-brand.md) for brand guidelines and verification logs.

---

## FAQ

**What is Rplayer?**
Rplayer is an open-source, cross-platform music player built with **Rust** and **Rune** under the **AGPL-3.0** license, evolving from SPlayer-Tauri with UI inspiration from SPlayer-Next (@imsyy).

**Is Rplayer an Electron app?**
No. Rplayer renders directly through Rune's GPU-native backend with no Electron or Chromium bundled on desktop, and compiles to WebAssembly for browser preview.

**Which lyric formats does Rplayer support?**
Rplayer parses `.json` (P0 timeline), `.ttml`, `.yrc`, plain-text `.qrc`, and `.lrc` files (UTF-8, up to 4 MiB each), plus companion `.trans.lrc` translations and `.roma.lrc` romanizations.

**How do I receive Beta prerelease updates?**
Open **Settings → About** and enable **Receive Beta Updates**. Rplayer compares SemVer tags against GitHub Releases, includes prerelease builds when enabled, and still notifies you when a newer stable release supersedes a beta build.

**Will Rplayer overwrite my existing SPlayer-Tauri installation or data?**
No. On macOS it installs to `/Applications/Rplayer.app` (leaving `/Applications/SPlayer.app` untouched) and stores its own preferences and credentials separately in Rplayer's data directory. Legacy credential migration is read-only.

**Does Rplayer support Subsonic, Navidrome, or Jellyfin?**
Not yet. Streaming server connectors and online audio downloads are unavailable in the current version.

---

## Attribution & License

Rplayer evolved from SPlayer-Tauri, with UI and interaction design inspired by [SPlayer-Next](https://github.com/SPlayer-Dev/SPlayer-Next) (@imsyy). `crates/splayer-native` reuses local library, CUE, tag, scanner, audio proxy, and source-resolver modules originally written in `src-tauri`; Rplayer's brand vector masters (`assets/brand/`, `packaging/`), `splayer-core`, and the Rune client (`apps/splayer/`) are created and rewritten for the cross-platform architecture.

- **Key Dependencies & Assets**: [Rune](https://github.com/anomalyco/rune) (MIT), [roxmltree](https://github.com/RazrFalcon/roxmltree) (MIT / Apache-2.0), [Lucide](https://github.com/lucide-icons/lucide) icons (ISC, extracted to `crates/splayer-ui/src/icons.rs`), and OpenCC conversion tables (`crates/splayer-zh/src/lib.rs`).
- **Credits & Upstream Heritage**: [SPlayer](https://github.com/SPlayer-Dev/SPlayer), [UnblockNeteaseMusic](https://github.com/UnblockNeteaseMusic/server).
- **Historical Baseline (commit `a484fb2`)**: [Tauri](https://tauri.app/), [applemusic-like-lyrics](https://github.com/Steve-xmh/applemusic-like-lyrics), and [NeteaseCloudMusicApiEnhanced](https://github.com/neteasecloudmusicapienhanced/api-enhanced).

Licensed under the **[GNU Affero General Public License v3.0 (AGPL-3.0)](LICENSE)** (continuously developed as Rplayer since 2026-12-19 with original copyright and license notices preserved):

- Any modified version or distribution must remain under **AGPL-3.0** with complete corresponding source code provided.
- Original copyright notices and attribution must be preserved.
- Commercial use must include source code and a link to the original repository; note that third-party service integrations carry independent legal considerations.
- Provided "AS IS" without warranty of any kind.

## Disclaimer

Rplayer is provided for personal learning and research purposes only and must not be used for commercial or unlawful purposes. Some optional features rely on third-party APIs; users are responsible for complying with applicable laws and terms of service.
