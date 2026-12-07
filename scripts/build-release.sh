#!/bin/sh
# Builds into target/dist envai-macos, one file for both kinds of Mac, and
# envai-linux-x64 and envai-linux-arm64, static programs that run on any Linux
# distribution, each with its checksum. On a Mac (plain cargo, lipo, codesign)
# it builds the Mac program only; on Linux (GitLab, cargo-zigbuild and zig) the
# Linux ones only.
set -eu
cd "$(dirname "$0")/.."

NAME=envai
OUT=target/dist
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

# build <Rust target> <file in target/dist>
build() {
  cargo zigbuild --release --locked --target "$1"
  cp "$BUILT/$1/release/$NAME" "$OUT/$2"
  if grep -aoF -e "$PWD/" -e "$HOME/" "$OUT/$2"; then
    echo "$2 carries the paths of this machine" >&2
    exit 1
  fi
  (cd "$OUT" && shasum -a 256 "$2" >"$2.sha256")
  cat "$OUT/$2.sha256"
}

# The Mac build links Core ML and Metal from the macOS SDK, so it is made on a
# Mac only (scripts/publish-macos.sh uploads it); GitLab's Linux runner makes
# the two Linux programs.
if [ "$(uname -s)" = Darwin ]; then
  for target in aarch64-apple-darwin x86_64-apple-darwin; do
    cargo build --release --locked --target "$target"
  done
  lipo -create -output "$OUT/$NAME-macos" \
    "$BUILT/aarch64-apple-darwin/release/$NAME" "$BUILT/x86_64-apple-darwin/release/$NAME"
  # An ad-hoc signature on both halves: Apple Silicon starts nothing unsigned,
  # and lipo keeps only what the arm64 linker signed.
  codesign --force --sign - "$OUT/$NAME-macos"
  codesign --verify --strict "$OUT/$NAME-macos"
  if grep -aoF -e "$PWD/" -e "$HOME/" "$OUT/$NAME-macos"; then
    echo "$NAME-macos carries the paths of this machine" >&2
    exit 1
  fi
  (cd "$OUT" && shasum -a 256 "$NAME-macos" >"$NAME-macos.sha256")
  cat "$OUT/$NAME-macos.sha256"
else
  build x86_64-unknown-linux-musl "$NAME-linux-x64"
  build aarch64-unknown-linux-musl "$NAME-linux-arm64"
fi
