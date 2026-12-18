class Envai < Formula
  desc "Which Claude, Codex or Antigravity works in which folder: every login kept apart"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.32.0/downloads/envai-macos"
  sha256 "e78983c10fc4f3e290de99a8c30769f0398dfdb15c495bca44dde272a71f9c11"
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
