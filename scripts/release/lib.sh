# What the scripts of a release share. Sourced by them, never run.

PROJECT="projects/dryaglin.andrei%2Fenvai"
PAGE="https://gitlab.com/dryaglin.andrei/envai/-/releases"
PROGRAMS="envai-macos envai-linux-x64 envai-linux-arm64"
# The key envai itself believes (src/core/release_key.rs).
KEY=4ACE37AD7E65A92DEF66A2EA8D88C0463A57C9A9

die() {
  echo "$*" >&2
  exit 1
}

# package <tag>: where the files of a release are kept.
package() {
  echo "$PROJECT/packages/generic/envai/$1"
}

# whole <folder> <program>: the checksum beside a program is its own, written
# as shasum writes it. What a file from elsewhere names is never read.
whole() {
  [ "$(cat "$1/$2.sha256")" = "$(cd "$1" && shasum -a 256 "$2")" ]
}
