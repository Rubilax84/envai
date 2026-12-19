class Envai < Formula
  desc "Right Claude or Codex account in every folder, checked before it starts"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.36.0/downloads/envai-macos"
  sha256 "c339ca078845e4386f310116e3f2da9c54c14e477f7c6a0f7b47557dfb2e6423"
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
