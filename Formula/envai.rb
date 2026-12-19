class Envai < Formula
  desc "Right Claude or Codex account in every folder, checked before it starts"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.36.1/downloads/envai-macos"
  sha256 "f91181f679d6186f8c32142d7d949c25a5008842fdc579d47d5ddde32bdbe472"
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
