class Envai < Formula
  desc "Which Claude works in which folder: every login on a Mac, kept apart"
  homepage "https://gitlab.com/dryaglin.andrei/envai"
  url "https://gitlab.com/dryaglin.andrei/envai/-/releases/v0.2.4/downloads/envai-macos"
  sha256 "b15830bb5ed7f730d64d120915c10d11f6ed976976d1771d9be0974cc4570be4"
  license "MIT"

  depends_on :macos

  def install
    bin.install "envai-macos" => "envai"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/envai --version")
  end
end
