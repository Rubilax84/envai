class Envai < Formula
  desc "Which Claude or Codex works in which folder: every login on a Mac, kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.7.1/downloads/envai-macos"
  sha256 "315e024b7511d2e06945b6c6b01be21994574de1d70667d3910a7c32a151552b"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
