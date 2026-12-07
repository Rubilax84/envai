#!/bin/sh
# Builds into target/dist envai-macos, one file for both kinds of Mac, and
# envai-linux-x64 and envai-linux-arm64, static programs that run on any Linux
# distribution, each with its checksum. Needs cargo-zigbuild and zig. On a Mac
# it builds the Mac program only, on Linux (GitLab) the Linux ones only.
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
  build universal2-apple-darwin "$NAME-macos"
else
  build x86_64-unknown-linux-musl "$NAME-linux-x64"
  build aarch64-unknown-linux-musl "$NAME-linux-arm64"
fi
