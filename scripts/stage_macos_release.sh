#!/usr/bin/env bash
# 本机打包 Apple 平台，草稿正文暂存校验摘要，正式发布时替换为发行说明。
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# -eq 0 ]] || { echo "用法: bash scripts/stage_macos_release.sh" >&2; exit 2; }
[[ "$(uname -s)" == Darwin && "$(uname -m)" == arm64 ]] || { echo "需要 Apple Silicon Mac" >&2; exit 1; }
source scripts/release_assets.sh
test -s "docs/releases/$tag.md"
repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)
sha=$(git rev-parse HEAD)
check_source() {
  [[ -z "$(git status --porcelain)" && "$(git rev-parse HEAD)" == "$sha" &&
     "$(gh api "repos/$repo/commits/main" --jq .sha)" == "$sha" ]] || {
    echo "请先提交并推送干净的 main 工作区" >&2; exit 1
  }
  local existing
  existing=$(git ls-remote origin "refs/tags/$tag")
  [[ -z "$existing" ]] || { echo "标签 $tag 已存在" >&2; exit 1; }
}
check_source
unset RUNE_ROOT CARGO_TARGET_DIR CARGO_BUILD_TARGET
bash scripts/package_release.sh macos
bash scripts/package_release.sh ios
check_source
cd target/packages
for file in "${apple_files[@]}"; do
  test -s "$file"
  case "$file" in
    *.dmg) continue ;;
    *macos*) plist=Rplayer.app/Contents/Info.plist ;;
    *.ipa) plist=Payload/Rplayer.app/Info.plist ;;
    *) plist=Rplayer.app/Info.plist ;;
  esac
  unzip -tq "$file"
  actual=$(unzip -p "$file" "$plist" | plutil -extract CFBundleShortVersionString raw -)
  [[ "$actual" == "${version%%-*}" ]] || { echo "$file 版本错误: $actual" >&2; exit 1; }
done
sums=$(shasum -a 256 "${apple_files[@]}" | LC_ALL=C sort -k2)
if draft=$(gh release view "$tag" --repo "$repo" --json isDraft,targetCommitish,assets); then
  # 仅允许重试同一提交且尚未合入 CI 产物的草稿。
  jq -e --arg sha "$sha" '.isDraft and .targetCommitish == $sha and
    all(.assets[]; .name as $name | $ARGS.positional | index($name) != null)' \
    --args "${apple_files[@]}" <<<"$draft" >/dev/null
  gh release upload "$tag" --repo "$repo" --clobber "${apple_files[@]}"
  gh release edit "$tag" --repo "$repo" --notes "$sums"
else
  gh release create "$tag" --repo "$repo" --draft --target "$sha" \
    --title "Rplayer $tag" --notes "$sums" "${apple_files[@]}"
fi
gh release view "$tag" --repo "$repo" --json assets | jq -r \
  '.assets[] | select(.state == "uploaded") | (.digest | ltrimstr("sha256:")) + "  " + .name' \
  | LC_ALL=C sort -k2 | diff - <(echo "$sums")
echo "$tag 的四个 Apple 包已上传并校验完成"
