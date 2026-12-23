#!/usr/bin/env bash
# 在 Apple Silicon Mac 本机构建并上传 macOS 草稿资产，供 CI 完成其余平台后发布。
set -euo pipefail
cd "$(dirname "$0")/.."
[[ $# -eq 0 ]] || { echo "用法: bash scripts/stage_macos_release.sh" >&2; exit 2; }
[[ "$(uname -s)" == "Darwin" && "$(uname -m)" == "arm64" ]] || { echo "需要 Apple Silicon Mac" >&2; exit 1; }

repo=$(gh repo view --json nameWithOwner --jq .nameWithOwner)
sha=$(git rev-parse HEAD)
version=$(awk '/^\[workspace\.package\]$/{in_pkg=1; next} /^\[/{in_pkg=0} in_pkg && /^version = /{split($0, a, "\""); print a[2]; exit}' Cargo.toml)
tag="v$version"
[[ -z "$(git status --porcelain)" && "$(gh api "repos/$repo/commits/main" --jq .sha)" == "$sha" ]] || {
  echo "请先提交并推送干净的 main 工作区" >&2
  exit 1
}
if gh release view "$tag" --repo "$repo" >/dev/null 2>&1; then
  echo "Release $tag 已存在" >&2
  exit 1
fi

bash scripts/package_release.sh macos
for path in "target/packages/Rplayer-$tag-macos-arm64.dmg" "target/packages/Rplayer-$tag-macos-arm64.zip"; do
  test -s "$path"
done
gh release create "$tag" --repo "$repo" --draft --target "$sha" \
  --title "Rplayer $tag" --notes-file "docs/releases/$tag.md" \
  "target/packages/Rplayer-$tag-macos-arm64.dmg" \
  "target/packages/Rplayer-$tag-macos-arm64.zip"
