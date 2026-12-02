class Envai < Formula
  desc "Which Claude works in which folder: every login on a Mac, kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.5.3/downloads/envai-macos"
  sha256 "973f929030381f1d4d157aef42f7f46708b524e733a2bee26953cabbf7d9d8e3"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
