#!/bin/sh
# Downloads every file of a release as anyone does, and holds it against the
# folder it was published from.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
tag=${1:?a tag such as v1.2.3}
from=${2:?the folder with the files}
back=$(mktemp)
trap 'rm -f "$back"' EXIT
for program in $PROGRAMS; do
  for file in "$program" "$program.sha256" "$program.sha256.asc"; do
    curl -fsSL --retry 5 --retry-all-errors "$PAGE/$tag/downloads/$file" -o "$back"
    cmp "$from/$file" "$back" || die "the release page gives another $file"
  done
done
echo "the release page gives the files of $tag"
