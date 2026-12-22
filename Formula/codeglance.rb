class Codeglance < Formula
  desc "Shows an AI coding agent the shape of a repository, and a board agents share"
  homepage "https://github.com/Rubilax84/codeglance"
  url "https://gitlab.com/dryaglin.andrei/codeglance/-/releases/v0.15.2/downloads/codeglance-macos"
  sha256 "ec72b29d2e8f26f3613dc94156f025d9ab272b8b7b0ba67182e8f5892b6ad791"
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
