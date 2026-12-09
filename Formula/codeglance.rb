class Codeglance < Formula
  desc "Shows an AI coding agent the shape of a repository, and a board agents share"
  homepage "https://gitlab.com/dryaglin.andrei/codeglance"
  url "https://gitlab.com/dryaglin.andrei/codeglance/-/releases/v0.4.0/downloads/codeglance-macos"
  sha256 "0b15feca5d1635234212f3cae4d335788e00ed980df91df857500d2356cc027f"
  license "MIT"

  depends_on :macos

  def install
    bin.install "codeglance-macos" => "codeglance"
  end

  def caveats
    <<~EOS
      Add it to Claude Code, from inside a repository:
        claude mcp add codeglance -- codeglance serve
      Semantic search (Apple Neural Engine) needs its model once, 252 MB:
        codeglance model
      The hooks, for Claude Code and Codex, are set up as the README says:
        https://gitlab.com/dryaglin.andrei/codeglance#add-it-to-claude-code
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/codeglance --version")
  end
end
