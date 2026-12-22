#!/usr/bin/env bash
# 构建 Rust + Rune 原生桌面版 (apps/splayer)，打包为 Rplayer.app，安装到 /Applications 并重启。
# 仅操作 /Applications/Rplayer.app，不触碰 /Applications/SPlayer.app。
set -euo pipefail

cd "$(dirname "$0")/.."

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "仅支持在 macOS 上打包安装 Rplayer.app" >&2
  exit 1
fi

APP_NAME="Rplayer"
BUNDLE_ID="local.rplayer.desktop"
EXECUTABLE="splayer"
VERSION=$(awk '/^\[workspace\.package\]$/{in_pkg=1; next} /^\[/{in_pkg=0} in_pkg && /^version = /{split($0, a, "\""); print a[2]; exit}' Cargo.toml)
DEST_DIR="/Applications"
DEST_APP="${DEST_DIR}/${APP_NAME}.app"
STAGE_BUILD="$PWD/target/macos/${APP_NAME}.app"
STAGE_INSTALL="${DEST_DIR}/.${APP_NAME}.app.staging"
BACKUP_APP="${DEST_DIR}/.${APP_NAME}.app.backup"
ICON_DIR="$PWD/packaging/macos"
RESOURCES="${STAGE_BUILD}/Contents/Resources"
PLIST="${STAGE_BUILD}/Contents/Info.plist"
if [[ $# -gt 1 || ( $# -eq 1 && $1 != --package-only ) ]]; then
  echo "用法: bash scripts/install_macos_app.sh [--package-only]" >&2
  exit 2
fi

echo "1/4 构建 Release 二进制 (${EXECUTABLE})..."
cargo build --locked --release -p splayer --bin "${EXECUTABLE}"

echo "2/4 组装 ${APP_NAME}.app..."
rm -rf "${STAGE_BUILD}"
mkdir -p "${STAGE_BUILD}/Contents/MacOS" "${STAGE_BUILD}/Contents/Resources"

cp "$PWD/target/release/${EXECUTABLE}" "${STAGE_BUILD}/Contents/MacOS/${EXECUTABLE}"
chmod +x "${STAGE_BUILD}/Contents/MacOS/${EXECUTABLE}"
# 仅精简安装副本，保留 target/release 中的本地符号用于调试。
xcrun strip -x "${STAGE_BUILD}/Contents/MacOS/${EXECUTABLE}"

# 旧版 Xcode 不支持 Icon Composer。工具可用时编译失败应中止，避免掩盖缺失的图层。
modern=false
if [[ "${RPLAYER_FLAT_ICON:-0}" != 1 ]] && xcrun --find actool >/dev/null 2>&1 &&
   [[ $(xcodebuild -version | awk -F'[ .]' '/^Xcode / {print $2}') -ge 26 ]]; then
  for layer in {primary,leaf}-{light,dark}; do
    test -s "$ICON_DIR/AppIcon.icon/Assets/$layer.svg"
  done
  xcrun actool "$ICON_DIR/AppIcon.icon" --compile "$RESOURCES" --platform macosx \
    --minimum-deployment-target 13.0 --app-icon AppIcon --include-all-app-icons \
    --output-format human-readable-text --output-partial-info-plist "$PWD/target/macos/icon.plist"
  test -s "$RESOURCES/Assets.car"
  modern=true
else
  cp "$ICON_DIR/AppIcon.icns" "$RESOURCES/AppIcon.icns"
fi
test -s "$RESOURCES/AppIcon.icns"
sips -g format "$RESOURCES/AppIcon.icns" | grep -q 'format: icns'

# 打包默认离线样本，确保脱离仓库目录也能启动播放。
for ext in wav json png; do
  for name in low high; do
    src="$PWD/fixtures/p0-01/${name}.${ext}"
    if [[ -f "${src}" ]]; then
      cp "${src}" "${STAGE_BUILD}/Contents/Resources/"
    fi
  done
done

cat > "${STAGE_BUILD}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>zh_CN</string>
  <key>CFBundleDisplayName</key>
  <string>${APP_NAME}</string>
  <key>CFBundleExecutable</key>
  <string>${EXECUTABLE}</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon.icns</string>
  <key>CFBundleIdentifier</key>
  <string>${BUNDLE_ID}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>${APP_NAME}</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>${VERSION}</string>
  <key>CFBundleVersion</key>
  <string>${VERSION}</string>
  <key>LSMinimumSystemVersion</key>
  <string>13.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF

if $modern; then
  plutil -insert CFBundleIconName -string AppIcon "$PLIST"
fi
plutil -lint "$PLIST"
codesign --force --deep --sign - "$STAGE_BUILD"
codesign --verify --deep --strict "$STAGE_BUILD"
if [[ "${1:-}" == --package-only ]]; then
  exit 0
fi

running() {
  pgrep -f "^$DEST_APP/Contents/MacOS/$EXECUTABLE( |$)" >/dev/null
}

echo "3/4 校验安装副本并停止旧进程..."
rm -rf "$STAGE_INSTALL"
ditto "$STAGE_BUILD" "$STAGE_INSTALL"
codesign --verify --deep --strict "$STAGE_INSTALL"
if running; then
  osascript -e "tell application id \"$BUNDLE_ID\" to quit" >/dev/null 2>&1 || true
  for _ in $(seq 1 20); do
    running || break
    sleep 0.25
  done
  if running; then
    pkill -f "^$DEST_APP/Contents/MacOS/$EXECUTABLE( |$)" || true
    sleep 0.5
  fi
  if running; then
    echo "旧进程未退出，取消替换" >&2
    exit 1
  fi
fi

restore=false
if [[ -d "$DEST_APP" ]]; then
  rm -rf "$BACKUP_APP"
  mv "$DEST_APP" "$BACKUP_APP"
  restore=true
fi
echo "4/4 启动 $DEST_APP..."
if mv "$STAGE_INSTALL" "$DEST_APP" && open -n "$DEST_APP" && sleep 2 && running; then
  echo "完成，已安装并启动 $DEST_APP"
else
  echo "安装或启动失败，撤回本次替换" >&2
  if [[ -d "$DEST_APP" ]]; then
    mv "$DEST_APP" "$STAGE_INSTALL"
  fi
  if $restore; then
    mv "$BACKUP_APP" "$DEST_APP"
    open "$DEST_APP"
  fi
  exit 1
fi
