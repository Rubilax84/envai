#!/bin/sh
# Releases the commit checked out, from its checks to the envai of this Mac:
#
#   scripts/release.sh 1.2.3 <file with the note> --live-checked <commit>
#   scripts/release.sh 1.2.3 <file with the note> --rehearse
#
# --live-checked says which commit was used by hand (RELEASING.md); another
# one than this is not released. --rehearse stops before the tag, with nothing
# published. Run again after a failure, it goes on from where it stopped.
#
# ENVAI_HEAVY is put before the command that builds and tests on this Mac,
# such as `nice`. What was built is kept in ENVAI_RELEASES, outside the
# checkout, by default ~/.local/state/envai-releases.
set -eu
usage="usage: scripts/release.sh <version> <note> (--live-checked <commit> | --rehearse)"
version=${1:?$usage}
note=$(cd "$(dirname "${2:?$usage}")" && pwd)/$(basename "$2")
cd "$(dirname "$0")/.."
. scripts/release/lib.sh
step=scripts/release
tag="v$version"
commit=$(git rev-parse HEAD)
case "${3:-}" in
--rehearse) ;;
--live-checked)
  [ "$(git rev-parse --verify --quiet "${4:?$usage}^{commit}")" = "$commit" ] ||
    die "the live check was of another commit than $commit"
  ;;
*) die "$usage" ;;
esac

$step/ready.sh "$version" "$note"
files="${ENVAI_RELEASES:-$HOME/.local/state/envai-releases}/$version-$commit"
mkdir -p "$files"
chmod 700 "$files"

# GitLab and this Mac check the commit at the same time. The Mac's part stays
# in front: a program started behind with & takes no Ctrl-C, and tests of
# envai need one.
$step/main-green.sh "$commit" &
main=$!
trap 'kill $main 2>/dev/null || true' EXIT
${ENVAI_HEAVY:-} $step/mac.sh "$version" "$files"
wait $main
trap - EXIT
$step/ci-built.sh "$commit" "$files"
[ "$3" != --rehearse ] || {
  echo "$version can be released; nothing was published. Built: $files"
  exit 0
}

$step/tag.sh "$tag" "$note"
sums=$(for program in $PROGRAMS; do echo "$program $program.sha256"; done)
signatures=$(for program in $PROGRAMS; do echo "$program.sha256.asc"; done)
$step/upload.sh "$tag" "$files" $sums
$step/sign.sh "$tag" "$files"
$step/upload.sh "$tag" "$files" $signatures
$step/gitlab-release.sh "$tag" "$note"
$step/public.sh "$tag" "$files"
$step/crates.sh
$step/homebrew.sh "$version" "$files"
envai upgrade
[ "$(envai --version)" = "envai $version" ] || die "this Mac still has $(envai --version)"
echo "$version is out; the formula's commit is on main: git pull"
