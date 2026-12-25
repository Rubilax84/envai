#!/bin/sh
# Signs the checksum file of each build of a release tag with envai's release
# key and uploads each signature beside it, as <file>.sha256.asc, where
# envai upgrade looks for it. Run on the maintainer's Mac once CI published
# the Linux builds and scripts/publish-macos.sh the Mac one. Needs jq, glab
# signed in as a maintainer, and gpg holding the key whose fingerprint is
# ENVAI_SIGNING_KEY (RELEASING.md, "The signing key").
set -eu
cd "$(dirname "$0")/.."
tag=${1:?a tag such as v0.17.0}
key=${ENVAI_SIGNING_KEY:?the fingerprint of the release key}
[ "$tag" = "v$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)" ] || {
  echo "$tag is not the version in Cargo.toml" >&2
  exit 1
}
package="projects/dryaglin.andrei%2Fenvai/packages/generic/envai/$tag"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/built"
scripts/ci-built.sh "$tag" "$work/built"
cp target/dist/envai-macos.sha256 "$work/built/"

for file in envai-macos envai-linux-x64 envai-linux-arm64; do
  # What is signed is what was published, checked against its program first,
  # and what was built: the Mac one here, the Linux ones by the tag's job.
  glab api "$package/$file" >"$work/$file"
  glab api "$package/$file.sha256" >"$work/$file.sha256"
  (cd "$work" && shasum -a 256 -c "$file.sha256")
  cmp "$work/built/$file.sha256" "$work/$file.sha256"
done

for file in envai-macos envai-linux-x64 envai-linux-arm64; do
  gpg --batch --yes --local-user "$key" --armor --detach-sign \
    --output "$work/$file.sha256.asc" "$work/$file.sha256"
  gpg --verify "$work/$file.sha256.asc" "$work/$file.sha256"
  glab api -X PUT "$package/$file.sha256.asc" --input "$work/$file.sha256.asc" >/dev/null
  echo "signed $file.sha256"
done
