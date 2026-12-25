#!/bin/sh
# Points the Homebrew formula to a published version: writes it, pushes it to
# main and waits until GitHub's mirror, which is the tap, has it.
#
# The checksum is that of the program built here. The one in the package
# registry could be anyone's who may write there, and Homebrew looks at no
# signature.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
version=${1:?a version such as 1.2.3}
from=${2:?the folder with the programs}
whole "$from" envai-macos || die "envai-macos is not what its checksum says"

# In a checkout of its own: main may have moved on, and this one is at the tag.
git fetch -q origin main
tree=$(mktemp -d)
trap 'git worktree remove --force "$tree"' EXIT
git worktree add -q --detach "$tree" origin/main
formula="$tree/Formula/envai.rb"
newest=$({
  sed -n 's|.*/releases/v\([0-9.]*\)/.*|\1|p' "$formula"
  echo "$version"
} | sort -t. -k1,1n -k2,2n -k3,3n | tail -1)
[ "$newest" = "$version" ] || die "the formula is at $newest already"
scripts/formula.sh "$version" "$(cut -d' ' -f1 "$from/envai-macos.sha256")" >"$formula"
if [ -n "$(git -C "$tree" status --porcelain)" ]; then
  # .gitlab-ci.yml knows this title: such a commit is checked, not built.
  git -C "$tree" commit -q -m "chore: the Homebrew formula of $version" -- Formula/envai.rb
  git -C "$tree" push -q origin HEAD:refs/heads/main
fi

tries=0
until gh api -H "Accept: application/vnd.github.raw" \
  repos/Rubilax84/envai/contents/Formula/envai.rb 2>/dev/null | cmp -s - "$formula"; do
  tries=$((tries + 1))
  [ $tries -lt 60 ] || die "GitHub's mirror did not get the formula of $version"
  sleep 5
done
echo "Homebrew has $version"
