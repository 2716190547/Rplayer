#!/usr/bin/env bash
# 仅在 APK 已生成后读取凭据，禁止退回 Rune 的临时调试证书。
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/release_assets.sh
: "${RPLAYER_ANDROID_KEYSTORE_BASE64:?缺少 Android 发布密钥库}"
: "${RPLAYER_ANDROID_STORE_PASSWORD:?缺少 Android 发布密钥库密码}"
: "${RPLAYER_ANDROID_CERT_SHA256:?缺少固定的签名证书 SHA-256 指纹}"
expected=$(printf %s "$RPLAYER_ANDROID_CERT_SHA256" | tr -d ':[:space:]' | tr 'A-F' 'a-f')
[[ "$expected" =~ ^[0-9a-f]{64}$ ]] || { echo "签名证书指纹格式错误" >&2; exit 1; }
umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
printf %s "$RPLAYER_ANDROID_KEYSTORE_BASE64" | base64 --decode > "$work/release.p12"
unset RPLAYER_ANDROID_KEYSTORE_BASE64
signer=$(find "$ANDROID_HOME/build-tools" -name apksigner | sort -V | tail -1)
aapt=$(dirname "$signer")/aapt
code=$(awk -F'"' '/android:versionCode=/ {print $2}' packaging/android/AndroidManifest.xml)
for abi in arm64-v8a x86_64; do
  source_apk="target/apk/rplayer-android-$abi.apk"
  target_apk="$work/Rplayer-$tag-android-$abi-test.apk"
  "$signer" sign --ks "$work/release.p12" --ks-pass env:RPLAYER_ANDROID_STORE_PASSWORD \
    --v4-signing-enabled false --out "$target_apk" "$source_apk"
  # Build Tools 37 使用 V3.0 Signer: 等前缀。只接受唯一且与固定证书相符的摘要。
  cert=$("$signer" verify --print-certs "$target_apk" |
    awk '/ certificate SHA-256 digest: / {print tolower($NF)}' | sort -u)
  [[ "$cert" == "$expected" ]] || { echo "$abi 发布证书校验失败，实际指纹 ${cert:-未读取到}" >&2; exit 1; }
  echo "$abi 发布证书 SHA-256 $cert"
  "$aapt" dump badging "$target_apk" |
    grep -F "package: name='local.rplayer.android' versionCode='$code' versionName='$version'"
  unzip -t "$target_apk" "lib/$abi/librplayer_android.so" classes.dex AndroidManifest.xml
done
mkdir -p target/packages
cp "$work"/*.apk target/packages/
