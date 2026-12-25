#!/bin/sh
# Makes the GitLab release of a tag that is pushed and whose files are
# uploaded: the note as it was written, and a link to each file. One that is
# there already has to be the same.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
tag=${1:?a tag such as v1.2.3}
note=${2:?the file with the release note}

number=$(glab api "$PROJECT" | jq -e .id)
# The note is data all the way: no shell line and no template sees its words.
wanted=$(jq -n --arg tag "$tag" --arg programs "$PROGRAMS" --rawfile note "$note" \
  --arg at "https://gitlab.com/api/v4/projects/$number/packages/generic/envai/$tag" '
  {tag_name: $tag, name: $tag, description: $note, assets: {links: [
    $programs | split(" ")[] | (., . + ".sha256", . + ".sha256.asc")
    | {name: ., url: ($at + "/" + .), direct_asset_path: ("/" + .), link_type: "package"}]}}')
there=$(glab api "$PROJECT/releases?per_page=100" |
  jq --arg tag "$tag" 'first(.[] | select(.tag_name == $tag)) // empty')
if [ -z "$there" ]; then
  printf %s "$wanted" |
    glab api -X POST -H "Content-Type: application/json" "$PROJECT/releases" --input - >/dev/null
  there=$(glab api "$PROJECT/releases/$tag")
fi
same='[(.description | sub("\\s+$"; "")), ([.assets.links[] | {name, url}] | sort_by(.name))]'
[ "$(printf %s "$there" | jq -c "$same")" = "$(printf %s "$wanted" | jq -c "$same")" ] ||
  die "GitLab has another release $tag"
echo "the release $tag is there"
