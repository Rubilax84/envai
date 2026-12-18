class Envai < Formula
  desc "Which Claude, Codex or Antigravity works in which folder: every login kept apart"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.29.0/downloads/envai-macos"
  sha256 "bae25b5b987e81a34c92d73f75092f4e54b806a06a18ca17022be149f9904bf1"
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
