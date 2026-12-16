class Envai < Formula
  desc "Which Claude, Codex or Antigravity works in which folder: every login kept apart"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.24.1/downloads/envai-macos"
  sha256 "c7e058bab2244fd7e1d54b539b9ea44379cc7ef080269a856bcd1d3965c4aac5"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
