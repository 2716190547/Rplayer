#!/usr/bin/env bash
# 核对本机 Apple 草稿和 CI 产物，合并摘要后公开发布。
set -euo pipefail
run_id=$1
sha=$2
source scripts/release_assets.sh
test -s "docs/releases/$tag.md"
read_draft() {
  draft=$(gh release view "$tag" --json tagName,isDraft,targetCommitish,assets,body)
  jq -e --arg tag "$tag" --arg sha "$sha" \
    '.tagName == $tag and .isDraft and .targetCommitish == $sha' <<<"$draft" >/dev/null
}
read_draft
(
  cd packages
  sha256sum "${ci_files[@]}" | LC_ALL=C sort -k2 | diff - SHA256SUMS
  for file in "${apple_files[@]}"; do
    gh release download "$tag" --pattern "$file"
  done
  sha256sum "${apple_files[@]}" | LC_ALL=C sort -k2 | diff - <(jq -r .body <<<"$draft" | tr -d '\r')
  files=("${ci_files[@]}" "${apple_files[@]}")
  for file in "${files[@]}"; do
    test -s "$file"
    case "$file" in
      *.zip|*.apk|*.ipa) unzip -tq "$file" ;;
      *.tar.gz) tar -tzf "$file" | grep -x 'Rplayer/bin/splayer' ;;
      *.deb) dpkg-deb --info "$file" ;;
    esac
  done
  sha256sum "${files[@]}" | LC_ALL=C sort -k2 > SHA256SUMS
  test "$(awk '{print $2}' SHA256SUMS | sort -u | wc -l)" -eq 13
  # 重试时跳过已上传的文件，发布前逐一核对远端内容，不覆盖已有资产。
  missing=()
  for file in "${ci_files[@]}" SHA256SUMS; do
    if ! jq -e --arg name "$file" 'any(.assets[]; .name == $name)' <<<"$draft" >/dev/null; then
      missing+=("$file")
    fi
  done
  if (( ${#missing[@]} )); then gh release upload "$tag" "${missing[@]}"; fi
  read_draft
  jq -r '.assets[] | select(.state == "uploaded") | (.digest | ltrimstr("sha256:")) + "  " + .name' \
    <<<"$draft" | LC_ALL=C sort -k2 | diff - <(sha256sum "${files[@]}" SHA256SUMS | LC_ALL=C sort -k2)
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
  channel=(--prerelease=false --latest=true)
fi
refs="repos/$GITHUB_REPOSITORY/git"
existing=$(gh api "$refs/matching-refs/tags/$tag" | jq -r --arg ref "refs/tags/$tag" '.[] | select(.ref == $ref) | .object.sha')
if [[ -z "$existing" ]]; then
  gh api "$refs/refs" -f ref="refs/tags/$tag" -f sha="$sha" --silent
fi
[[ $(gh api "$refs/ref/tags/$tag" --jq .object.sha) == "$sha" ]]
gh release edit "$tag" --verify-tag --draft=false "${channel[@]}" \
  --title "Rplayer $tag" --notes-file "$notes"
