class Envai < Formula
  desc "Which Claude works in which folder: every login on a Mac, kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.6.0/downloads/envai-macos"
  sha256 "227629e3152011741cc76b29ca8b322c9550ea221cf45c3f8ef50fbbd797c903"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
