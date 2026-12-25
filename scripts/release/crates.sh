#!/bin/sh
# Publishes to crates.io what of this commit is not there yet: envai-embed
# first, since envai depends on it. A version there can never be replaced.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh

for crate in envai-embed envai; do
  version=$(cargo metadata --no-deps --format-version 1 --locked |
    jq -er --arg crate "$crate" '.packages[] | select(.name == $crate).version')
  answer=$(curl -sS -o /dev/null -w '%{http_code}' -A envai-release \
    "https://crates.io/api/v1/crates/$crate/$version")
  case "$answer" in
  200) echo "$crate $version is on crates.io" ;;
  404) cargo publish --locked -p "$crate" ;;
  *) die "crates.io answered $answer about $crate $version" ;;
  esac
done
