#!/bin/sh
# Uploads target/dist/envai-macos and its checksum, built on a Mac by
# scripts/build-release.sh, to the GitLab package of a release tag, where the
# release's envai-macos link points. Needs glab signed in as a maintainer.
set -eu
cd "$(dirname "$0")/.."
tag=${1:?a tag such as v0.15.0}
[ "$tag" = "v$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)" ] || {
  echo "$tag is not the version in Cargo.toml" >&2
  exit 1
}
cd target/dist
shasum -a 256 -c envai-macos.sha256
for each in envai-macos envai-macos.sha256; do
  glab api -X PUT "projects/dryaglin.andrei%2Fenvai/packages/generic/envai/$tag/$each" --input "$each" >/dev/null
  echo "uploaded $each"
done
