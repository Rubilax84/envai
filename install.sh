#!/bin/sh
# Installs envai, a ready program for Apple silicon and Intel Macs, and for
# Linux on x86-64 and ARM64 (one static program for any distribution).
#
#   curl -fsSL https://gitlab.com/dryaglin.andrei/envai/-/raw/main/install.sh | sh
#
# ENVAI_INSTALL_DIR  where to put it, ~/.local/bin by default
# ENVAI_VERSION      a version such as 0.1.0, the newest by default
#
# It needs no sudo and changes nothing but that one file. Everything is inside
# functions, so a download of this script that was cut off runs nothing.
set -eu

RELEASES="${ENVAI_RELEASES:-https://gitlab.com/dryaglin.andrei/envai/-/releases}"
NAME=envai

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

# The file of a release built for this computer: one for both kinds of Mac.
asset() {
  case "$(uname -s) $(uname -m)" in
    'Darwin arm64' | 'Darwin x86_64') echo "$NAME-macos" ;;
    'Linux x86_64') echo "$NAME-linux-x64" ;;
    'Linux aarch64' | 'Linux arm64') echo "$NAME-linux-arm64" ;;
    *) fail "there is no $NAME for $(uname -m) on $(uname -s)" ;;
  esac
}

computer() {
  case "$(uname -s)" in
    Darwin) echo 'this Mac' ;;
    *) echo 'this computer' ;;
  esac
}

# Linux has sha256sum, not always shasum; every Mac has shasum.
sha256() {
  if command -v sha256sum >/dev/null; then
    sha256sum "$1"
  else
    shasum -a 256 "$1"
  fi
}

check_sum() {
  expected=$(cut -d ' ' -f 1 <"$2")
  actual=$(sha256 "$1" | cut -d ' ' -f 1)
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
    printf 'Run envai to begin\n'
  elif [ -n "$found" ]; then
    printf '! Another one comes first in your PATH: %s\n' "$found"
  else
    # Each shell reads its own file, sh and its kin ~/.profile; fish has a
    # command of its own.
    case "${SHELL:-}" in
      */bash) shell=bash file=.bashrc ;;
      '' | */zsh) shell=zsh file=.zshrc ;;
      *) shell=${SHELL##*/} file=.profile ;;
    esac
    printf '! %s is not in your PATH. Add it, for %s with:\n\n' "$1" "$shell"
    if [ "$shell" = fish ]; then
      printf "  fish_add_path '%s'\n\n" "$1"
    else
      printf "  echo 'export PATH=\"%s:\$PATH\"' >> ~/%s\n\n" "$1" "$file"
    fi
    printf 'Then open a new terminal and run envai\n'
  fi
}

main() {
  file=$(asset)
  dir="${ENVAI_INSTALL_DIR:-${HOME:?HOME is not set}/.local/bin}"
  case "$dir" in
    /*) ;;
    *) fail "ENVAI_INSTALL_DIR must be a full path, not '$dir'" ;;
  esac
  allowed=$(protocol "$RELEASES")
  address=$(release_address "${ENVAI_VERSION:-latest}")
  work=$(mktemp -d "${TMPDIR:-/tmp}/envai.XXXXXX") || fail "cannot make a temporary folder"
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM
  fetch "$address/$file" "$work/$NAME"
  fetch "$address/$file.sha256" "$work/sum"
  check_sum "$work/$NAME" "$work/sum"
  chmod 755 "$work/$NAME"
  version=$("$work/$NAME" --version) || fail "$(computer) cannot run the download; nothing was installed"
  place "$work/$NAME" "$dir"
  printf '✓ %s is in %s\n' "$version" "$dir"
  advise "$dir"
}

main
