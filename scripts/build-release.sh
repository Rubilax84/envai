#!/bin/sh
# Builds target/dist/claude-nest-macos, one file for both kinds of Mac, and
# its checksum. Publish them with:
#
#   glab release create v<version> target/dist/claude-nest-macos target/dist/claude-nest-macos.sha256
set -eu
cd "$(dirname "$0")/.."

NAME=claude-nest
OUT=target/dist
FILE=$OUT/$NAME-macos
TARGETS="aarch64-apple-darwin x86_64-apple-darwin"

# The compiler writes source paths into the program. Whoever builds a release
# must not publish the name of their home folder with it.
export MACOSX_DEPLOYMENT_TARGET=11.0
export RUSTFLAGS="--remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/src --remap-path-prefix=$(rustc --print sysroot)=/rust --remap-path-prefix=$HOME=/home"
export CFLAGS="-ffile-prefix-map=$HOME=/home"
export CARGO_TARGET_DIR=target/release-build

[ -z "$(git status --porcelain)" ] || {
  echo "commit first: a release is built from what is published" >&2
  exit 1
}
rm -rf "$OUT"
mkdir -p "$OUT"
for target in $TARGETS; do
  cargo build --release --locked --target "$target"
done
lipo -create -output "$FILE" $(for target in $TARGETS; do echo "$CARGO_TARGET_DIR/$target/release/$NAME"; done)
codesign --force --sign - --identifier "$NAME" "$FILE"
codesign --verify --strict "$FILE"
if strings -a - "$FILE" | grep -F -e "$HOME" -e "$(id -un)"; then
  echo "the program carries the paths above" >&2
  exit 1
fi
(cd "$OUT" && shasum -a 256 "$NAME-macos" >"$NAME-macos.sha256")
lipo -info "$FILE"
"$FILE" --version
cat "$FILE.sha256"
