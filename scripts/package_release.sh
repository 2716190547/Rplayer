#!/usr/bin/env bash
# 在对应平台构建，输出统一放入 target/packages。
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(awk '/^\[workspace\.package\]$/{in_pkg=1; next} /^\[/{in_pkg=0} in_pkg && /^version = /{split($0, a, "\""); print a[2]; exit}' Cargo.toml)
out="$PWD/target/packages"
base="$out/Rplayer-v$version"
mkdir -p "$out"
node scripts/generate_p0_samples.mjs --bundle-only
case "$1" in
  macos)
    bash scripts/install_macos_app.sh --package-only
    stage=$(mktemp -d)
    trap 'rm -rf "$stage"' EXIT
    ditto target/macos/Rplayer.app "$stage/Rplayer.app"
    ln -s /Applications "$stage/Applications"
    ditto -c -k --keepParent "$stage/Rplayer.app" "$base-macos-arm64.zip"
    hdiutil create -ov -volname Rplayer -srcfolder "$stage" -format UDZO "$base-macos-arm64.dmg"
    hdiutil verify "$base-macos-arm64.dmg"
    ;;
  ios)
    bash scripts/build_p2_ios.sh all
    stage=$(mktemp -d)
    trap 'rm -rf "$stage"' EXIT
    mkdir "$stage/Payload"
    ditto target/p2-ios/aarch64-apple-ios/Rplayer.app "$stage/Payload/Rplayer.app"
    ditto -c -k --norsrc --keepParent "$stage/Payload" "$base-ios-arm64-unsigned.ipa"
    sim=target/p2-ios/aarch64-apple-ios-sim/Rplayer.app
    codesign --force --sign - "$sim"
    codesign --verify --strict "$sim"
    ditto -c -k --norsrc --keepParent "$sim" "$base-ios-simulator-arm64.zip"
    ;;
  web)
    node scripts/build_p2_web.mjs --standalone
    rm -f "$base-web-wasm.zip"
    (cd target/web && zip -qr "$base-web-wasm.zip" .)
    ;;
  android)
    # 清单版本需与 Cargo 真源同步，versionCode 发版时手动递增。
    grep -q "android:versionName=\"$version\"" packaging/android/AndroidManifest.xml
    export ANDROID_ABIS=arm64-v8a,x86_64
    bash scripts/build_p2_android.sh apk --split-per-abi --out-dir "$PWD/target/apk"
    signer=$(find "$ANDROID_HOME/build-tools" -name apksigner | sort -V | tail -1)
    for abi in arm64-v8a x86_64; do
      apk="target/apk/rplayer-android-$abi.apk"
      "$signer" verify --verbose "$apk"
      unzip -t "$apk" "lib/$abi/librplayer_android.so" classes.dex AndroidManifest.xml
      cp "$apk" "$base-android-$abi-test.apk"
    done
    ;;
  linux|windows)
    cargo build --locked --release -p splayer --bin splayer
    stage="$PWD/target/package-$1"
    rm -rf "$stage"
    mkdir -p "$stage/Rplayer"/{bin,Resources}
    cp fixtures/p0-01/{low,high}.{wav,json,png} "$stage/Rplayer/Resources/"
    cp LICENSE "$stage/Rplayer/"
    if [[ $1 == windows ]]; then
      cp target/release/splayer.exe "$stage/Rplayer/bin/Rplayer.exe"
      cp packaging/windows/rplayer.ico "$stage/Rplayer/"
      (cd "$stage" && 7z a -tzip "$base-windows-x86_64.zip" Rplayer)
      # Git Bash 会转换以斜杠开头的 NSIS 选项。
      MSYS2_ARG_CONV_EXCL='*' "/c/Program Files (x86)/NSIS/makensis.exe" "/DVERSION=$version" packaging/windows/rplayer.nsi
      exit 0
    fi
    arch=$(dpkg --print-architecture)
    name="$base-linux-$(uname -m)"
    install -m755 target/release/splayer "$stage/Rplayer/bin/splayer"
    strip "$stage/Rplayer/bin/splayer"
    tar -czf "$name.tar.gz" -C "$stage" Rplayer
    root="$stage/deb"
    mkdir -p "$root"/{DEBIAN,opt,usr/bin,usr/share/applications,usr/share/icons}
    mv "$stage/Rplayer" "$root/opt/"
    ln -s /opt/Rplayer/bin/splayer "$root/usr/bin/splayer"
    cp packaging/linux/rplayer.desktop "$root/usr/share/applications/"
    cp -r packaging/linux/hicolor "$root/usr/share/icons/"
    cat > "$root/DEBIAN/control" <<EOF
Package: rplayer
Version: ${version/-beta./~beta.}
Architecture: $arch
Maintainer: Rplayer <2716190547@users.noreply.github.com>
Section: sound
Priority: optional
Depends: libc6 (>= 2.39), libgcc-s1, libssl3t64, libx11-6, libxkbcommon-x11-0, libfontconfig1, libvulkan1, libdbus-1-3, gstreamer1.0-plugins-base, gstreamer1.0-plugins-good, gstreamer1.0-alsa | gstreamer1.0-pulseaudio
Description: Rplayer music player built with Rust and Rune
EOF
    dpkg-deb --root-owner-group -b "$root" "$name.deb"
    dpkg-deb --info "$name.deb"
    ldd "$root/opt/Rplayer/bin/splayer" | tee "$stage/dependencies"
    if grep -q 'not found' "$stage/dependencies"; then exit 1; fi
    ;;
  *) echo "用法: bash scripts/package_release.sh macos|ios|android|web|linux|windows" >&2; exit 2 ;;
esac
