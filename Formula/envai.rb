class Envai < Formula
  desc "Which Claude, Codex or Gemini works in which folder: every login kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.8.0/downloads/envai-macos"
  sha256 "7fb0d96962cb8229f2900a0fea716a7ad90365ab9e65f1b7f99a54269d6e29a5"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
