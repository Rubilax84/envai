class Codeglance < Formula
  desc "Shows an AI coding agent the shape of a repository, and a board agents share"
  homepage "https://github.com/Rubilax84/codeglance"
  url "https://gitlab.com/dryaglin.andrei/codeglance/-/releases/v0.11.0/downloads/codeglance-macos"
  sha256 "dcaa033909b0ffd0c309f808ea82cd64871e1c0bf9aa4d7839f5f230ae14ef9b"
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
