#!/bin/sh
# Installs claude-nest, a ready program for Apple silicon and Intel Macs.
#
#   curl -fsSL https://gitlab.com/dryaglin.andrei/claude-nest/-/raw/main/install.sh | sh
#
# CLAUDE_NEST_INSTALL_DIR  where to put it, ~/.local/bin by default
# CLAUDE_NEST_VERSION      a version such as 0.1.0, the newest by default
#
# It needs no sudo and changes nothing but that one file. Everything is inside
# functions, so a download of this script that was cut off runs nothing.
set -eu

RELEASES="${CLAUDE_NEST_RELEASES:-https://gitlab.com/dryaglin.andrei/claude-nest/-/releases}"
NAME=claude-nest

fail() {
  printf '✗ %s\n' "$1" >&2
  exit 1
}

fetch() {
  curl -fsSL --proto "$allowed" --retry 2 -o "$2" "$1" ||
    fail "cannot download $1"
}

# A redirect must not lead from https to anything weaker.
protocol() {
  case "$1" in
    https://*) echo '=https' ;;
    file://*) echo '=file' ;;
    *) fail "releases are fetched over https, not from $1" ;;
  esac
}

release_address() {
  case "$1" in
    latest) echo "$RELEASES/permalink/latest/downloads" ;;
    *[!0-9.]* | '') fail "'$1' is not a version" ;;
    *) echo "$RELEASES/v$1/downloads" ;;
  esac
}

check_mac() {
  [ "$(uname -s)" = Darwin ] || fail "$NAME runs on macOS only"
  case "$(uname -m)" in
    arm64 | x86_64) ;;
    *) fail "there is no $NAME for $(uname -m)" ;;
  esac
}

check_sum() {
  expected=$(cut -d ' ' -f 1 <"$2")
  actual=$(shasum -a 256 "$1" | cut -d ' ' -f 1)
  [ -n "$expected" ] && [ "$expected" = "$actual" ] ||
    fail "the download does not match its checksum; nothing was installed"
}

# The rename replaces the program in one step, even while it is running.
place() {
  mkdir -p "$2" || fail "cannot create $2"
  [ ! -d "$2/$NAME" ] || fail "$2/$NAME is a folder"
  cp "$1" "$2/.$NAME.$$" && chmod 755 "$2/.$NAME.$$" && mv -f "$2/.$NAME.$$" "$2/$NAME" || {
    rm -f "$2/.$NAME.$$"
    fail "cannot write to $2"
  }
}

advise() {
  found=$(command -v "$NAME" || true)
  if [ "$found" = "$1/$NAME" ]; then
    printf 'Run claude-nest init in a folder to begin\n'
  elif [ -n "$found" ]; then
    printf '! Another one comes first in your PATH: %s\n' "$found"
  else
    printf '! %s is not in your PATH. Add it, for zsh with:\n\n' "$1"
    printf "  echo 'export PATH=\"%s:\$PATH\"' >> ~/.zshrc\n\n" "$1"
    printf 'Then open a new terminal and run claude-nest init in a folder\n'
  fi
}

main() {
  check_mac
  dir="${CLAUDE_NEST_INSTALL_DIR:-${HOME:?HOME is not set}/.local/bin}"
  case "$dir" in
    /*) ;;
    *) fail "CLAUDE_NEST_INSTALL_DIR must be a full path, not '$dir'" ;;
  esac
  allowed=$(protocol "$RELEASES")
  address=$(release_address "${CLAUDE_NEST_VERSION:-latest}")
  work=$(mktemp -d "${TMPDIR:-/tmp}/claude-nest.XXXXXX") || fail "cannot make a temporary folder"
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM
  fetch "$address/$NAME-macos" "$work/$NAME"
  fetch "$address/$NAME-macos.sha256" "$work/sum"
  check_sum "$work/$NAME" "$work/sum"
  chmod 755 "$work/$NAME"
  version=$("$work/$NAME" --version) || fail "this Mac cannot run the download; nothing was installed"
  place "$work/$NAME" "$dir"
  printf '✓ %s is in %s\n' "$version" "$dir"
  advise "$dir"
}

main
