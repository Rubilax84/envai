class Envai < Formula
  desc "Which Claude, Codex or Antigravity works in which folder: every login kept apart"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.22.0/downloads/envai-macos"
  sha256 "6a88f65d0781b0e8f90250ab9a7ccc01c05a371d6ef79aa636d9f4e3ccc57a1e"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
