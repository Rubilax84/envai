class Envai < Formula
  desc "Which Claude or Codex works in which folder: every login on a Mac, kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.7.0/downloads/envai-macos"
  sha256 "98119ba29261d0375adb4d49365c9494801133d71d805e8f35988602706721b9"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
