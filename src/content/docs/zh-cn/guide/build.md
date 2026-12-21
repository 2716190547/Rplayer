---
title: 从源码构建
description: 使用 Rust 1.100.0 与 Node.js 24 在本地编译与打包 Rplayer。
---

## 环境要求

- **Rust `1.100.0`**（通过 `rustup` 管理）
- **Node.js 24**（用于生成离线合成测试样本）
- 各平台构建依赖清单见 [`.github/workflows/packages.yml`](https://github.com/2716190547/Rplayer/blob/main/.github/workflows/packages.yml)

## 本地运行与测试

```sh
git clone https://github.com/2716190547/Rplayer.git
cd Rplayer
node scripts/generate_p0_samples.mjs
cargo +1.100.0 run --locked --release -p splayer
cargo +1.100.0 test --locked --release --workspace
```

## macOS 本机打包安装

```sh
bash scripts/install_macos_app.sh --package-only  # 仅打包至 target/macos/Rplayer.app
bash scripts/install_macos_app.sh                 # 安装并重启 /Applications/Rplayer.app
```

安装脚本仅操作 `/Applications/Rplayer.app`，不会覆盖本机已有的 `/Applications/SPlayer.app`。

## 多平台打包

```sh
bash scripts/package_release.sh macos    # 可选 windows | linux | android | ios | web
```

构建产物输出到 `target/packages/`。
