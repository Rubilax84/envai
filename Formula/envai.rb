class Envai < Formula
  desc "Which Claude works in which folder: every login on a Mac, kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.2.2/downloads/envai-macos"
  sha256 "26b0b6c7b64dffac998757a0e00e72bba44969eb6891259acdb9c2ccda388075"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
