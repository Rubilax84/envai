#!/bin/sh
# Puts files of a folder into the package of a release tag, and reads each
# back. One that is there already is left; another one under its name stops it.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
tag=${1:?a tag such as v1.2.3}
from=${2:?the folder with the files}
shift 2

id=$(glab api "$PROJECT/packages?package_type=generic&package_name=envai&package_version=$tag" |
  jq -r --arg tag "$tag" 'first(.[] | select(.name == "envai" and .version == $tag)).id // empty')
there='[]'
[ -z "$id" ] || there=$(glab api "$PROJECT/packages/$id/package_files?per_page=100")
back=$(mktemp)
trap 'rm -f "$back"' EXIT
for file in "$@"; do
  sum=$(shasum -a 256 "$from/$file" | cut -d' ' -f1)
  # All of that name: GitLab keeps each, and gives out the last.
  others=$(printf %s "$there" | jq -r --arg file "$file" --arg sum "$sum" \
    'map(select(.file_name == $file)) | if . == [] then "none"
     elif all(.[]; .file_sha256 == $sum) then "ours" else "other" end')
  case "$others" in
  none) glab api -X PUT "$(package "$tag")/$file" --input "$from/$file" >/dev/null ;;
  ours) ;;
  *) die "GitLab holds another $file of $tag" ;;
  esac
  glab api "$(package "$tag")/$file" >"$back"
  cmp "$from/$file" "$back" || die "$file did not arrive as it is"
  echo "$file is there"
done
