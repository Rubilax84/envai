class Envai < Formula
  desc "Which Claude works in which folder: every login on a Mac, kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.4.0/downloads/envai-macos"
  sha256 "203d3e1262f6a3d4d63fd5e8d54722b30ff0c204c37b1431633ba069c7f44cf5"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
