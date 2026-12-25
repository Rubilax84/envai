#!/bin/sh
# Fetches into a folder the checksums of the Linux builds of a release tag as
# GitLab's own build job wrote them. The package registry takes a file from
# every developer of the project; what the job of a protected tag keeps can
# be changed by none. Used by scripts/sign-release.sh; needs glab and jq.
set -eu
tag=${1:?a tag such as v0.17.0}
into=${2:?a folder for the checksums}
project="projects/dryaglin.andrei%2Fenvai"
commit=$(git rev-parse --verify --quiet "refs/tags/$tag^{commit}") || {
  echo "there is no tag $tag here" >&2
  exit 1
}

# A branch may bear the tag's name: only a job of the tag itself, at the very
# commit the tag has here, is taken.
pipelines=$(glab api "$project/pipelines?scope=tags&ref=$tag&sha=$commit" | jq -r '.[].id')
job=
for pipeline in $pipelines; do
  job=$(glab api "$project/pipelines/$pipeline/jobs?per_page=100" |
    jq -r --arg tag "$tag" --arg commit "$commit" 'first(.[] | select(.name == "build"
      and .tag == true and .ref == $tag and .commit.id == $commit and .status == "success")).id // empty')
  [ -z "$job" ] || break
done
[ -n "$job" ] || {
  echo "GitLab has no finished build of $tag at $commit" >&2
  exit 1
}
for file in envai-linux-x64 envai-linux-arm64; do
  glab api "$project/jobs/$job/artifacts/target/dist/$file.sha256" >"$into/$file.sha256"
done
