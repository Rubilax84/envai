#!/bin/sh
# Fetches into a folder the Linux programs of a commit, with their checksums,
# as GitLab's own build job made them on main. The package registry takes a
# file from every developer of the project; main is pushed by maintainers
# only, and what its job keeps can be changed by none.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
commit=${1:?a commit of main}
into=${2:?a folder for the programs}

# Asked for and checked again: a tag may bear the name main, and a merge
# request's pipeline may be at the same commit.
pipelines=$(glab api "$PROJECT/pipelines?ref=main&source=push&sha=$commit" |
  jq -r --arg commit "$commit" '.[] | select(.ref == "main" and .source == "push"
    and .sha == $commit and .status == "success").id')
job=
for pipeline in $pipelines; do
  # A green pipeline may lack a job: each has to be there, and to have passed.
  job=$(glab api "$PROJECT/pipelines/$pipeline/jobs?per_page=100" |
    jq -r --arg commit "$commit" 'map(select(.ref == "main" and .tag == false
        and .commit.id == $commit and .status == "success"))
      | if (["check", "minimum-rust", "build"] - map(.name)) == []
        then first(.[] | select(.name == "build")).id else empty end')
  [ -z "$job" ] || break
done
[ -n "$job" ] || die "GitLab has no whole green pipeline of main at $commit"
for file in envai-linux-x64 envai-linux-arm64; do
  for each in "$file" "$file.sha256"; do
    glab api "$PROJECT/jobs/$job/artifacts/target/dist/$each" >"$into/$each"
  done
  whole "$into" "$file" || die "$file is not what its checksum says"
done
