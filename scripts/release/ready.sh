#!/bin/sh
# Says whether the commit checked out can be released as a version, before
# anything of it is built, tagged or published:
#
#   scripts/release/ready.sh 1.2.3 <file with the note>
set -eu
cd "$(dirname "$0")/../.."
. scripts/release/lib.sh
version=${1:?a version such as 1.2.3}
note=${2:?the file with the release note}

printf '%s\n' "$version" | grep -qxE '[0-9]+\.[0-9]+\.[0-9]+' || die "'$version' is not a version"
for tool in cargo curl envai gh git glab gpg jq shasum; do
  command -v "$tool" >/dev/null || die "$tool is not installed"
done
cargo audit --version >/dev/null 2>&1 || die "cargo-audit is not installed"

# The tree.
[ -z "$(git status --porcelain)" ] || die "commit first: a release is what is published"
git fetch -q origin main
git merge-base --is-ancestor HEAD origin/main || die "push this commit to main first"

# The version, everywhere it stands.
says() {
  grep -qF -- "$2" "$1" || die "$1 does not say $2"
}
[ "$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)" = "$version" ] ||
  die "$version is not the version in Cargo.toml"
grep -A1 -x 'name = "envai"' Cargo.lock | grep -qxF "version = \"$version\"" ||
  die "Cargo.lock has another version of envai: run cargo build"
says CHANGELOG.md "## $version"
says README.md "ENVAI_VERSION=$version"
says scripts/formula.sh "formula.sh $version"

# envai is built by others with the envai-embed of crates.io, not with ours.
last=$(git describe --tags --abbrev=0 --match 'v*' --exclude "v$version" HEAD)
embed=crates/envai-embed
git diff --quiet "$last" HEAD -- "$embed" ||
  ! git diff --quiet -G'^version = ' "$last" HEAD -- "$embed/Cargo.toml" ||
  die "$embed changed since $last, its version did not"

# The note: read by more than one tool, and by everyone.
grep -q '[^[:space:]]' "$note" || die "the note is empty"
! grep -n '[`$]' "$note" >&2 || die "the note has a backtick or a dollar sign"
! grep -nE '/Users/|/home/|[[:alnum:]]@[[:alnum:]-]+\.' "$note" >&2 ||
  die "the note has a path of this computer or an address"

# Only a maintainer (40) may push what a release is made from and named by:
# what follows believes a build of main for that reason alone.
closed='length > 0 and all(.[]; .access_level != null and .access_level >= 40)'
glab api "$PROJECT/protected_branches/main" |
  jq -e "(.push_access_levels | $closed) and (.merge_access_levels | $closed)" >/dev/null ||
  die "GitLab lets more than maintainers change main"
glab api "$PROJECT/protected_tags" |
  jq -e "map(select(.name == \"v*\")) | length == 1 and (.[0].create_access_levels | $closed)" >/dev/null ||
  die "GitLab lets more than maintainers push a tag v*"

# What would stop the release halfway.
gh auth status >/dev/null 2>&1 || die "gh is not signed in"
echo trial | gpg --batch --yes --local-user "$KEY!" --armor --detach-sign >/dev/null ||
  die "gpg does not sign with the release key $KEY"
echo "ready: $version at $(git rev-parse --short HEAD)"
