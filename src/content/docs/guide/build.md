---
title: Build from Source
description: Compile Rplayer locally and package releases with Rust 1.100.0 and Node.js 24.
---

## Prerequisites

- **Rust `1.100.0`** (with `rustup`)
- **Node.js 24** (to generate synthetic offline test samples)
- Platform SDKs listed in [`.github/workflows/packages.yml`](https://github.com/2716190547/Rplayer/blob/main/.github/workflows/packages.yml)

## Run Locally

```sh
git clone https://github.com/2716190547/Rplayer.git
cd Rplayer
node scripts/generate_p0_samples.mjs
cargo +1.100.0 run --locked --release -p splayer
cargo +1.100.0 test --locked --release --workspace
```

## Package for macOS

```sh
bash scripts/install_macos_app.sh --package-only  # Output to target/macos/Rplayer.app
bash scripts/install_macos_app.sh                 # Install & relaunch /Applications/Rplayer.app
```

This script only manages `/Applications/Rplayer.app` and never modifies `/Applications/SPlayer.app`.

## Package Other Targets

```sh
bash scripts/package_release.sh macos    # or windows | linux | android | ios | web
```

Outputs are written to `target/packages/`.
