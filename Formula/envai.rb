class Envai < Formula
  desc "Which Claude, Codex or Antigravity works in which folder: every login kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.13.0/downloads/envai-macos"
  sha256 "f3c601d342b2cf40ee4f71c204521008cc6f51d552c8fd559c8a631cbe58ed48"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
