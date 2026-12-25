#!/bin/sh
# Uploads target/dist/envai-macos and its checksum, built on a Mac by
# scripts/build-release.sh, to the GitLab package of a release tag, where the
# release's envai-macos link points. Needs glab signed in as a maintainer.
# clippy and the tests pass on this Mac first: GitLab runs them on Linux, and
# on a Mac only where the project has a runner for it.
set -eu
cd "$(dirname "$0")/.."
tag=${1:?a tag such as v0.15.0}
[ "$tag" = "v$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)" ] || {
  echo "$tag is not the version in Cargo.toml" >&2
  exit 1
}
# A build left from an earlier release has a checksum that fits it as well.
built=$(target/dist/envai-macos --version) || built="nothing that runs"
[ "$built" = "envai ${tag#v}" ] || {
  echo "target/dist holds $built, not $tag: run scripts/build-release.sh first" >&2
  exit 1
}
# Or the tests would tell of another envai than the one released.
[ -z "$(git status --porcelain)" ] &&
  [ "$(git rev-parse HEAD)" = "$(git rev-parse --verify --quiet "$tag^{commit}")" ] || {
  echo "check out $tag, with nothing changed, first" >&2
  exit 1
}
(cd target/dist && shasum -a 256 -c envai-macos.sha256)
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
cd target/dist
for each in envai-macos envai-macos.sha256; do
  glab api -X PUT "projects/dryaglin.andrei%2Fenvai/packages/generic/envai/$tag/$each" --input "$each" >/dev/null
  echo "uploaded $each"
done
