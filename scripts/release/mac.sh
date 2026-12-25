#!/bin/sh
# Runs clippy, the tests and the check for known holes on this Mac, builds the
# Mac program, and puts it with its checksum into a folder. GitLab runs the
# same on Linux, and on a Mac only where the project has a runner for it.
# Does nothing where the folder holds what it made of this very commit.
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
version=${1:?a version such as 1.2.3}
into=${2:?a folder for the program}
commit=$(git rev-parse HEAD)
passed="$into/envai-macos.passed"

if [ "$(cat "$passed" 2>/dev/null)" = "$commit" ] && whole "$into" envai-macos; then
  echo "envai-macos: made before"
  exit 0
fi
rm -f "$passed"
cargo audit
cargo clippy --workspace --locked --all-targets -- -D warnings
cargo test --workspace --locked
scripts/build-release.sh
# Or this told of another envai than the one released.
[ -z "$(git status --porcelain)" ] && [ "$(git rev-parse HEAD)" = "$commit" ] ||
  die "the checkout changed meanwhile: start again"
[ "$(target/dist/envai-macos --version)" = "envai $version" ] ||
  die "target/dist holds another version than $version"
cp target/dist/envai-macos target/dist/envai-macos.sha256 "$into/"
whole "$into" envai-macos || die "envai-macos is not what its checksum says"
echo "$commit" >"$passed"
