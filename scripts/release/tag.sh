#!/bin/sh
# Names the commit checked out with an annotated tag, whose text is the note,
# and pushes it. A tag that is there already has to be the same.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
tag=${1:?a tag such as v1.2.3}
note=${2:?the file with the release note}

there=$(git ls-remote origin "refs/tags/$tag" | cut -f1)
if [ -n "$there" ]; then
  git fetch -q origin "refs/tags/$tag:refs/tags/$tag" || die "the tag $tag here is not the one on GitLab"
elif ! git rev-parse --verify --quiet "refs/tags/$tag" >/dev/null; then
  git tag -a "$tag" --cleanup=verbatim -F "$note"
fi
[ "$(git rev-parse "$tag^{commit}")" = "$(git rev-parse HEAD)" ] || die "$tag names another commit"
[ "$(git tag -l --format='%(contents)' "$tag")" = "$(cat "$note")" ] || die "$tag has another note"
[ -n "$there" ] || git push -q origin "refs/tags/$tag"
[ "$(git ls-remote origin "refs/tags/$tag" | cut -f1)" = "$(git rev-parse "refs/tags/$tag")" ] ||
  die "GitLab has another tag $tag"
echo "$tag is pushed"
