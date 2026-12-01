#!/bin/sh
# Builds target/dist/envai-macos, one file for both kinds of Mac, and its
# checksum. Needs cargo-zigbuild and zig, and runs on Linux as well: GitLab
# builds every release with it.
set -eu
cd "$(dirname "$0")/.."

NAME=envai
OUT=target/dist
FILE=$OUT/$NAME-macos
BUILT=target/release-build

# The compiler writes source paths into the program. Whoever builds a release
# must not publish the name of their home folder with it.
export MACOSX_DEPLOYMENT_TARGET=11.0
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/src --remap-path-prefix=$(rustc --print sysroot)=/rust --remap-path-prefix=$HOME=/home"
export CFLAGS="-ffile-prefix-map=$HOME=/home"
export CARGO_TARGET_DIR=$BUILT

[ -z "$(git status --porcelain)" ] || {
  echo "commit first: a release is built from what is published" >&2
  exit 1
}
rm -rf "$OUT"
mkdir -p "$OUT"
cargo zigbuild --release --locked --target universal2-apple-darwin
cp "$BUILT/universal2-apple-darwin/release/$NAME" "$FILE"
if grep -aoF -e "$PWD/" -e "$HOME/" "$FILE"; then
  echo "the program carries the paths of this machine" >&2
  exit 1
fi
(cd "$OUT" && shasum -a 256 "$NAME-macos" >"$NAME-macos.sha256")
cat "$FILE.sha256"
