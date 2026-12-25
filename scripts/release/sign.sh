#!/bin/sh
# Signs the checksum of each program of a folder with envai's release key, as
# <program>.sha256.asc, where envai upgrade looks for it. Signs nothing unless
# GitLab holds, under the tag, the very programs of the folder. A signature
# that is there already and holds is kept.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
tag=${1:?a tag such as v1.2.3}
from=${2:?the folder with the programs}
back=$(mktemp)
trap 'rm -f "$back"' EXIT

for program in $PROGRAMS; do
  whole "$from" "$program" || die "$program is not what its checksum says"
  for file in "$program" "$program.sha256"; do
    glab api "$(package "$tag")/$file" >"$back"
    cmp "$from/$file" "$back" || die "GitLab holds another $file of $tag"
  done
done

# signed <file>: its signature is there, and made by the release key.
signed() {
  gpg --batch --status-fd 1 --verify "$1.asc" "$1" 2>/dev/null |
    grep -q "^\[GNUPG:\] VALIDSIG $KEY "
}
for program in $PROGRAMS; do
  file="$from/$program.sha256"
  signed "$file" || gpg --batch --yes --local-user "$KEY!" --armor --detach-sign \
    --output "$file.asc" "$file"
  signed "$file" || die "$program.sha256.asc does not hold"
  echo "$program.sha256 is signed"
done
