#!/usr/bin/env bash
# 默认只做 ARM64 编译检查，不安装工具或向设备写入文件。
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-check}" in
  check|apk) ;;
  *) echo "用法: bash scripts/build_p2_android.sh [check|apk]" >&2; exit 2 ;;
esac
for sample in fixtures/p0-01/{low,high}.{wav,json,png}; do
  if [[ ! -s "$sample" ]]; then
    echo "缺少 $sample，请先运行 node scripts/generate_p0_samples.mjs" >&2
    exit 1
  fi
done
if [[ "${1:-check}" == check ]]; then
  # rustls 依赖 ring 的 C 代码。检查模式可用 Clang 交叉编译，APK 仍由 Rune 配置 NDK。
  if [[ -z "${CC_aarch64_linux_android:-}" ]] && ! command -v aarch64-linux-android-clang >/dev/null; then
    export CC_aarch64_linux_android=clang
    export AR_aarch64_linux_android="${AR_aarch64_linux_android:-ar}"
    export CFLAGS_aarch64_linux_android="${CFLAGS_aarch64_linux_android:-} --target=aarch64-linux-android26 -nostdlibinc -DRING_CORE_NOSTDLIBINC=1"
  fi
  cargo check --locked -p rplayer-android --target aarch64-linux-android
else
  shift
  if [[ -n "${RUNE_ROOT:-}" ]]; then
    rune_root="$RUNE_ROOT"
  else
    rune_root=$(cargo metadata --locked --format-version 1 | node -e '
      const data = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
      const file = data.packages.find((p) => p.name === "rune").manifest_path;
      console.log(require("node:path").resolve(file, "../../.."));
    ')
  fi
  cli_dir="$PWD/target/rune-cli"
  cli_bin="$cli_dir/debug/rune"
  cli_stamp="$cli_dir/.rune-root"
  # 缓存匹配当前 rune 源码路径的 CLI 二进制，避免每次触发 cargo run 解析依赖树。
  if [[ ! -x "$cli_bin" || ! -f "$cli_stamp" || "$(cat "$cli_stamp")" != "$rune_root" ]]; then
    mkdir -p "$cli_dir"
    cargo build --locked --manifest-path "$rune_root/crates/rune-cli/Cargo.toml" \
      --target-dir "$cli_dir" --bin rune
    printf '%s' "$rune_root" > "$cli_stamp"
  fi
  "$cli_bin" android build --release --abi "${ANDROID_ABIS:-arm64-v8a}" "$@" \
    --manifest-path "$PWD/packaging/android/Cargo.toml" \
    --android-manifest "${RPLAYER_ANDROID_MANIFEST:-$PWD/packaging/android/AndroidManifest.xml}" \
    --source "$PWD/packaging/android/kotlin" \
    --res "$PWD/packaging/android/res" --rune-kotlin-dir "$rune_root/crates/rune/android/src/main/java/dev/rune"
fi
