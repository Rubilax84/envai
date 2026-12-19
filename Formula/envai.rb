class Envai < Formula
  desc "Right Claude or Codex account in every folder, checked before it starts"
  homepage "https://github.com/Rubilax84/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.35.2/downloads/envai-macos"
  sha256 "1e7da4859dcbaf156ad91eeaed57236fcfcdffd4f7202f27e5e6635aff774667"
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
