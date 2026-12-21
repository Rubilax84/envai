class Codeglance < Formula
  desc "Shows an AI coding agent the shape of a repository, and a board agents share"
  homepage "https://github.com/Rubilax84/codeglance"
  url "https://gitlab.com/dryaglin.andrei/codeglance/-/releases/v0.14.0/downloads/codeglance-macos"
  sha256 "fa313b8d50b963ce52a0f93763a125c85716848f063b46c2a6ebc084fb8cc7d8"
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
        https://github.com/Rubilax84/codeglance#add-it-to-claude-code
    EOS
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/codeglance --version")
  end
end
