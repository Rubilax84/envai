class Envai < Formula
  desc "Right Claude or Codex account in every folder, checked before it starts"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.48.1/downloads/envai-macos"
  sha256 "e10a87ececbbc50a3f4d390bff09c1dc8772f9db5abc57c24552c9d24f0ffe48"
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
