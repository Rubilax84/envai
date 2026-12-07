class Envai < Formula
  desc "Which Claude, Codex or Antigravity works in which folder: every login kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.15.2/downloads/envai-macos"
  sha256 "8e94cf58119963f30031c601eaf7d03397a737ca06c4eb8838799e1156099706"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
