#!/bin/sh
# Prints the Homebrew formula of a published version:
#
#   scripts/formula.sh 0.28.0 <sha256 of its envai-macos> >Formula/envai.rb
set -eu

version=${1:?a version such as 0.28.0}
sha256=${2:?the SHA-256 of envai-macos}
case "$version" in *[!0-9.]*) echo "'$version' is not a version" >&2 && exit 1 ;; esac
case "$sha256" in *[!0-9a-f]*) echo "'$sha256' is not a SHA-256" >&2 && exit 1 ;; esac
[ ${#sha256} -eq 64 ] || { echo "a SHA-256 has 64 characters" >&2 && exit 1; }

cat <<RUBY
class Envai < Formula
  desc "Which Claude, Codex or Antigravity works in which folder: every login kept apart"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v$version/downloads/envai-macos"
  sha256 "$sha256"
  license "MIT"

  depends_on :macos
  depends_on "terminal-notifier"

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
RUBY
