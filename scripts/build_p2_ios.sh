#!/usr/bin/env bash
# 只组装未签名的本地验证包，不安装、不上传、不读取签名身份。
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-sim}" in
  sim) modes=(sim) ;;
  device) modes=(device) ;;
  all) modes=(device sim) ;;
  *) echo "用法: bash scripts/build_p2_ios.sh [sim|device|all]" >&2; exit 2 ;;
esac
source scripts/release_assets.sh
bundle_version=${version%%-*}
export IPHONEOS_DEPLOYMENT_TARGET=15.0
# 复用锁定源码自带的 UIKit 场景和隐私清单模板；传 all 时仅查询一次 metadata。
if [[ -n "${RUNE_ROOT:-}" ]]; then
  rune_root="$RUNE_ROOT"
else
  rune_root=$(cargo metadata --locked --format-version 1 | node -e '
    const data = JSON.parse(require("node:fs").readFileSync(0, "utf8"));
    const file = data.packages.find((p) => p.name === "rune").manifest_path;
    console.log(require("node:path").resolve(file, "../../.."));
  ')
fi
for mode in "${modes[@]}"; do
  if [[ "$mode" == sim ]]; then
    target=aarch64-apple-ios-sim
  else
    target=aarch64-apple-ios
  fi
  cargo build --locked --release --bin splayer -p splayer --target "$target"
  out="$PWD/target/p2-ios/$target"
  bash "$rune_root/scripts/ios-app" --manifest-path "$PWD/Cargo.toml" --package splayer --name Rplayer \
    --version "$bundle_version" --build-number "$bundle_version" \
    --binary "$PWD/target/$target/release/splayer" --out "$out" --target "$mode" \
    --icon "$PWD/packaging/ios/Assets.xcassets" --bundle-id local.rplayer.prototype --release --no-sign
  app="$out/Rplayer.app"
  test "$(plutil -extract CFBundleShortVersionString raw "$app/Info.plist")" = "$bundle_version"
  test -s "$app/Assets.car"
  test "$(plutil -extract CFBundleIconName raw "$app/Info.plist")" = AppIcon
  # 锁定的 ios-app 只写顶层图标名。补全 actool 针对手机、平板各自的主图标声明。
  test -s "$app/AppIcon60x60@2x.png"
  test -s "$app/AppIcon76x76@2x~ipad.png"
  plutil -insert CFBundleIcons -json \
    '{"CFBundlePrimaryIcon":{"CFBundleIconName":"AppIcon","CFBundleIconFiles":["AppIcon60x60"]}}' "$app/Info.plist"
  plutil -insert 'CFBundleIcons~ipad' -json \
    '{"CFBundlePrimaryIcon":{"CFBundleIconName":"AppIcon","CFBundleIconFiles":["AppIcon60x60","AppIcon76x76"]}}' "$app/Info.plist"
  cp fixtures/p0-01/{low,high}.{wav,json,png} "$app/"
  # iOS 17 起按 IP 指定例外，只允许播放器连接本机音频代理。
  plutil -insert NSAppTransportSecurity -json \
    '{"NSExceptionDomains":{"127.0.0.1":{"NSExceptionAllowsInsecureHTTPLoads":true}}}' "$app/Info.plist"
  plutil -insert UIBackgroundModes -json '["audio"]' "$app/Info.plist"
  plutil -lint "$app/Info.plist" "$app/PrivacyInfo.xcprivacy"
done
