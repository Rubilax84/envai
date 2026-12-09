class Codeglance < Formula
  desc "Shows an AI coding agent the shape of a repository, and a board agents share"
  homepage "https://gitlab.com/dryaglin.andrei/codeglance"
  url "https://gitlab.com/dryaglin.andrei/codeglance/-/releases/v0.6.1/downloads/codeglance-macos"
  sha256 "5a060d82875581887494cfdc7e5932e962dce030f05b9aef6fc35e2e9750d27c"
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
