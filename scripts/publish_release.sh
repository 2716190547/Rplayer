#!/usr/bin/env bash
# 核对 packages/ 下的产物并创建 GitHub Release，供 packages.yml 和 prerelease.yml 共用。
# 用法: bash scripts/publish_release.sh <构建运行编号> <源码提交>
set -euo pipefail
run_id=$1
sha=$2
tag=v$(awk '/^\[workspace\.package\]$/{in_pkg=1; next} /^\[/{in_pkg=0} in_pkg && /^version = /{split($0, a, "\""); print a[2]; exit}' Cargo.toml)
[[ "$tag" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]
test -s "docs/releases/$tag.md"

(
  cd packages
  files=(Rplayer-"$tag"-{windows-x86_64.zip,windows-x86_64-setup.exe,linux-{x86_64,aarch64}.{tar.gz,deb},android-{arm64-v8a,x86_64}-test.apk,ios-arm64-unsigned.ipa,ios-simulator-arm64.zip,web-wasm.zip})
  for file in "${files[@]}"; do test -s "$file"; done
  for file in *.zip *.apk *.ipa; do unzip -tq "$file"; done
  for file in *.tar.gz; do tar -tzf "$file" | grep -x 'Rplayer/bin/splayer'; done
  for file in *.deb; do dpkg-deb --info "$file"; done
)

release=$(gh release view "$tag" --json tagName,isDraft,targetCommitish,assets)
[[ $(jq -r .tagName <<<"$release") == "$tag" && $(jq -r .isDraft <<<"$release") == true &&
   $(jq -r .targetCommitish <<<"$release") == "$sha" ]]
for name in "Rplayer-$tag-macos-arm64.dmg" "Rplayer-$tag-macos-arm64.zip"; do
  jq -e --arg name "$name" 'any(.assets[]; .name == $name)' <<<"$release" >/dev/null
  gh release download "$tag" --pattern "$name" --dir packages
done
(
  cd packages
  files=(Rplayer-"$tag"-{macos-arm64.{dmg,zip},windows-x86_64{.zip,-setup.exe},linux-{x86_64,aarch64}.{tar.gz,deb},android-{arm64-v8a,x86_64}-test.apk,ios-arm64-unsigned.ipa,ios-simulator-arm64.zip,web-wasm.zip})
  test "${#files[@]}" -eq 13
  for file in "${files[@]}"; do test -s "$file"; done
  sha256sum "${files[@]}" | LC_ALL=C sort -k2 > SHA256SUMS
  test "$(wc -l < SHA256SUMS)" -eq 13
  test "$(awk '{print $2}' SHA256SUMS | sort -u | wc -l)" -eq 13
)

notes=$(mktemp)
trap 'rm -f "$notes"' EXIT
cat "docs/releases/$tag.md" > "$notes"
printf '\n[构建记录](%s/%s/actions/runs/%s) · [源码提交](%s/%s/commit/%s)\n' \
  "$GITHUB_SERVER_URL" "$GITHUB_REPOSITORY" "$run_id" \
  "$GITHUB_SERVER_URL" "$GITHUB_REPOSITORY" "$sha" >> "$notes"
if [[ "$tag" == *-* ]]; then
  channel=(--prerelease --latest=false)
else
  channel=(--latest=true)
fi
upload_files=(packages/Rplayer-"$tag"-{windows-x86_64.zip,windows-x86_64-setup.exe,linux-{x86_64,aarch64}.{tar.gz,deb},android-{arm64-v8a,x86_64}-test.apk,ios-arm64-unsigned.ipa,ios-simulator-arm64.zip,web-wasm.zip})
gh release upload "$tag" "${upload_files[@]}" packages/SHA256SUMS
gh release edit "$tag" --verify-tag --draft=false "${channel[@]}" \
  --title "Rplayer $tag" --notes-file "$notes"
