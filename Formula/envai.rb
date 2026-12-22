class Envai < Formula
  desc "Right Claude or Codex account in every folder, checked before it starts"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.43.0/downloads/envai-macos"
  sha256 "05c39c4f627dfbed5324652ab36c6cd26b1f8b9a491d95786d801c851bd27882"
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
