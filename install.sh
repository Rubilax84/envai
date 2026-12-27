#!/bin/sh
# Installs envai, a ready program for Apple silicon and Intel Macs, and for
# Linux on x86-64 and ARM64 (one static program for any distribution).
#
#   curl -fsSL https://raw.githubusercontent.com/Rubilax84/envai/main/install.sh | sh
#
# ENVAI_INSTALL_DIR  where to put it, ~/.local/bin by default
# ENVAI_VERSION      a version such as 0.1.0, the newest by default
#
# It needs no sudo and changes nothing but that one file; on a Mac with Homebrew
# it also installs terminal-notifier, where that is missing. Everything is inside
# functions, so a download of this script that was cut off runs nothing.
set -eu

RELEASES="${ENVAI_RELEASES:-https://gitlab.com/dryaglin.andrei/envai/-/releases}"
NAME=envai
# The maintainer's release key (keys/envai-release.asc), believed only by
# this fingerprint: a key fetched beside the release would vouch for nothing.
FINGERPRINT=4ACE37AD7E65A92DEF66A2EA8D88C0463A57C9A9

fail() {
  printf '✗ %s\n' "$1" >&2
  exit 1
}

# The curl of macOS 27 with --retry says a failed download went well, so the
# file has to be there too; one cut short is left to the checksum.
fetch() {
  curl -fsSL --proto "$allowed" --retry 2 -o "$2" "$1" && [ -f "$2" ] ||
    fail "${3:-cannot download $1}"
}

# A redirect must not lead from https to anything weaker.
protocol() {
  case "$1" in
    https://*) echo '=https' ;;
    file://*) echo '=file' ;;
    *) fail "releases are fetched over https, not from $1" ;;
  esac
}

# The version asked for, by its number. The newest is the one the releases
# page leads to, so that it is known before anything is downloaded.
wanted() {
  wanted=$1
  if [ "$1" = latest ]; then
    leads=$(curl -fsS --proto "$allowed" --retry 2 -o /dev/null -w '%{redirect_url}' \
      "$RELEASES/permalink/latest") || leads=
    wanted=${leads#"$RELEASES/v"}
    [ "$wanted" != "$leads" ] || fail "cannot tell which version is the newest"
  fi
  case "$wanted" in
    *[!0-9.]* | '') fail "'$wanted' is not a version" ;;
  esac
  echo "$wanted"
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

# What signs the checksum of every release from 0.17.0 on.
release_key() {
  cat <<'KEY'
-----BEGIN PGP PUBLIC KEY BLOCK-----

mDMEaxlk3BYJKwYBBAHaRw8BAQdA+1xqAUTf3Gqrx0AL8DgpUZ3a26lcwV57YZj+
hnkyMrW0FWVudmFpIHJlbGVhc2Ugc2lnbmluZ4ivBBMWCgBXFiEESs43rX5lqS3v
ZqLqjYjARjpXyakFAmsZZNwbFIAAAAAABAAObWFudTIsMi41KzEuMTIsMCwzAhsD
BQsJCAcCAiICBhUKCQgLAgQWAgMBAh4HAheAAAoJEI2IwEY6V8mpncEA/RQklJbL
b1GLRxtM6FPhGVfvuSkc//8A8VwhG8oEAYC5AP9bqSwhIXLkakD2q+OesaHhalP3
kOHw/YBFXte4DrJMDA==
=kxKO
-----END PGP PUBLIC KEY BLOCK-----
KEY
}

# Releases from 0.17.0 on are signed.
expects_signature() {
  major=${1%%.*}
  rest=${1#*.}
  minor=${rest%%.*}
  [ "$major" -gt 0 ] 2>/dev/null || [ "${minor:-0}" -ge 17 ] 2>/dev/null
}

# A gpg that cannot even tell its version is no gpg.
has_gpg() {
  command -v gpg >/dev/null && gpg --version >/dev/null 2>&1
}

# The checksum file $1 signed, in $2, by the key of FINGERPRINT and no
# other. gpg keeps to a folder of its own in $3, so the user's keys are
# neither read nor changed.
check_signature() {
  mkdir -m 700 "$3/gpg" || fail "cannot make a temporary folder"
  release_key | gpg --homedir "$3/gpg" --batch --quiet --dearmor >"$3/key.gpg" 2>/dev/null ||
    fail "gpg cannot read the release key; nothing was installed"
  status=$(gpg --homedir "$3/gpg" --batch --no-default-keyring --keyring "$3/key.gpg" \
    --trust-model always --status-fd 1 --verify "$2" "$1" 2>/dev/null) || status=
  case "$status" in
    *"[GNUPG:] VALIDSIG $FINGERPRINT "*) ;;
    *) fail "the download is not signed by its maintainer; nothing was installed" ;;
  esac
}

# The checksum in $2/sum vouched for by the maintainer's signature fetched
# from $1.sha256.asc, where release $3 is signed and gpg is here to check it.
# The newest ($4 is latest) always is: the page may lead to an older number.
vouch() {
  if [ "$4" = latest ] || expects_signature "$3"; then
    if has_gpg; then
      fetch "$1.sha256.asc" "$2/sum.asc" \
        "the download has no signature; nothing was installed"
      check_signature "$2/sum" "$2/sum.asc" "$2"
    else
      printf "! gpg is not on %s: the checksum was checked, the maintainer's signature was not.\n" "$(computer)" >&2
      printf '  With gpg installed this script checks both; envai upgrade always does.\n' >&2
    fi
  fi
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

# On a Mac the watch shows its notices through terminal-notifier: a click on
# one opens envai watch, not Script Editor. Installed with Homebrew where it
# is there; envai is installed all the same where it cannot be.
notifier() {
  [ "$(uname -s)" = Darwin ] || return 0
  command -v terminal-notifier >/dev/null && return 0
  if ! command -v brew >/dev/null; then
    printf '! Without Homebrew the notices of the watch open Script Editor: brew install terminal-notifier mends that\n'
  elif brew install terminal-notifier >/dev/null 2>&1; then
    printf '✓ terminal-notifier is installed: a click on a notice of the watch opens envai watch\n'
  else
    printf '! terminal-notifier could not be installed: brew install terminal-notifier\n'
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
  work=$(mktemp -d "${TMPDIR:-/tmp}/envai.XXXXXX") || fail "cannot make a temporary folder"
  trap 'rm -rf "$work"' EXIT
  trap 'exit 1' HUP INT TERM
  asked=${ENVAI_VERSION:-latest}
  version=$(wanted "$asked")
  address="$RELEASES/v$version/downloads"
  fetch "$address/$file" "$work/$NAME"
  fetch "$address/$file.sha256" "$work/sum"
  check_sum "$work/$NAME" "$work/sum"
  vouch "$address/$file" "$work" "$version" "$asked"
  chmod 755 "$work/$NAME"
  said=$("$work/$NAME" --version) || fail "$(computer) cannot run the download; nothing was installed"
  [ "$said" = "$NAME $version" ] || fail "the download is not $NAME $version; nothing was installed"
  place "$work/$NAME" "$dir"
  printf '✓ %s is in %s\n' "$said" "$dir"
  notifier
  advise "$dir"
}

main
