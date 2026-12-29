#!/usr/bin/env bash
set -euo pipefail

# Makes what an update brings instead of the whole package: for each of the three newest stable
# releases dist/maple-<tag>-<system>-from-<version>.diff, once dist holds the new packages. One
# that cannot be made, or is not under half the size of the whole package, is left out with a
# message. Each takes about two minutes and 2 GB of memory.
tag=$1
target=$2
export GITHUB_REPOSITORY=${GITHUB_REPOSITORY:-Venipa/maple}

case "$target" in
  x86_64-pc-windows-msvc)
    system=windows-x64 kind=exe whole=dist/Maple-Setup.exe
    new=dist/maple-$tag-windows-x64.exe ;;
  aarch64-apple-darwin)
    system=macos-arm64 kind=dmg whole=dist/maple-$tag-macos-arm64.dmg
    new=staging/Maple.app ;;
  *) echo "no differences for $target" >&2; exit 1 ;;
esac

temporary=$(mktemp -d)
image=$temporary/image
mkdir "$image"
clean() {
  if [ -d "$image/Maple.app" ]; then hdiutil detach -quiet -force "$image" || true; fi
  rm -rf "$temporary"
}
trap clean EXIT

cargo build --release --locked --package delta --bin differ --target "$target"
differ=${CARGO_TARGET_DIR:-target}/$target/release/differ

# Makes the difference from the release $1 as the file $2. The steps are chained, since -e does
# not hold inside a condition.
difference() {
  local old=$temporary/old.$kind
  bash scripts/download-release-asset.sh "$1" "maple-$1-$system.$kind" "$old" || return 1
  if [ "$kind" = exe ]; then
    "$differ" "$old" "$new" "$2"
    return
  fi
  hdiutil attach -quiet -nobrowse -readonly -mountpoint "$image" "$old" || return 1
  local made=0
  "$differ" "$image/Maple.app" "$new" "$2" || made=1
  hdiutil detach -quiet -force "$image" && return "$made"
}

releases=$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=100" \
  --jq '.[] | select((.draft or .prerelease) | not) | .tag_name')
releases=$(grep -E '^v[0-9]+\.[0-9]+\.[0-9]+$' <<< "$releases" | grep -vxF "$tag" | sort -V | tail -n 3)
limit=$(($(wc -c < "$whole") / 2))
for old in $releases; do
  name=maple-$tag-$system-from-${old#v}.diff
  if ! difference "$old" "$temporary/$name"; then
    echo "::warning::no difference from $old: it cannot be made"
    continue
  fi
  size=$(($(wc -c < "$temporary/$name")))
  if [ "$size" -ge "$limit" ]; then
    echo "::notice::no difference from $old: $size bytes are not under half the whole package"
    continue
  fi
  mv "$temporary/$name" "dist/$name"
  echo "$name: $size bytes"
done
