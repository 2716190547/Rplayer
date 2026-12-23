# 本机暂存和 CI 发布共用同一份版本与资产清单。
version=$(awk '/^\[workspace\.package\]$/{in_pkg=1; next} /^\[/{in_pkg=0} in_pkg && /^version = /{split($0, a, "\""); print a[2]; exit}' Cargo.toml)
[[ "$version" =~ ^[0-9]+[.][0-9]+[.][0-9]+(-[0-9A-Za-z.]+)?$ ]]
tag="v$version"
apple_files=(Rplayer-"$tag"-{macos-arm64.{dmg,zip},ios-arm64-unsigned.ipa,ios-simulator-arm64.zip})
ci_files=(Rplayer-"$tag"-{windows-x86_64{.zip,-setup.exe},linux-{x86_64,aarch64}.{tar.gz,deb},android-{arm64-v8a,x86_64}-test.apk,web-wasm.zip})
