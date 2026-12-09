//! The arguments of `envai recall`.

use clap::Args;

#[derive(Args)]
pub struct RecallArgs {
    /// Words to search for: a command, a path, a number, a decision
    pub query: Vec<String>,
    /// Maximum number of hits to show
    #[arg(long, default_value_t = crate::core::recall::DEFAULT_LIMIT)]
    pub limit: usize,
    /// Search every project folder of this account, not only this folder
    #[arg(long)]
    pub everywhere: bool,
    /// Print entries whole: `<session>#<n>`, a span `#<first>-<last>`, the
    /// last few `#-<count>`, after `<session>:<agent>` for a subagent. A shell
    /// call shows its command and the head of its output, masked; what is not
    /// found is a warning on stderr
    #[arg(long, value_name = "ADDRESS", num_args = 1..)]
    pub show: Vec<String>,
    /// One session's latest entries (its id, or the first 6 or more characters
    /// of it); with words, search that session only
    #[arg(long, value_name = "ID", conflicts_with_all = ["show", "everywhere"])]
    pub session: Option<String>,
    /// The session that made a commit and the entries that explain why (its
    /// hash or 7 to 64 digits of it); no words, no --session
    #[arg(long, value_name = "SHA")]
    pub commit: Option<String>,
    /// Turn recall after a compaction on or off for a Claude profile
    #[arg(long, value_parser = ["on", "off"], value_name = "STATE")]
    pub set: Option<String>,
    /// The profile for --set, by default the folder's
    #[arg(long)]
    pub profile: Option<String>,
    /// Download the model that reorders hits by meaning (macOS, 113 MB)
    #[arg(long)]
    pub get_model: bool,
    /// Fine-tune that model on your own sessions, on this Mac; kept only if it finds more
    #[arg(long, conflicts_with_all = ["get_model", "untune", "show", "session", "commit", "set"])]
    pub tune: bool,
    /// Switch back to the model recall used before the last --tune
    #[arg(long, conflicts_with_all = ["get_model", "show", "session", "commit", "set"])]
    pub untune: bool,
    /// Agree to --tune without being asked
    #[arg(long, requires = "tune")]
    pub yes: bool,
    /// Read one Claude Code event on stdin and print any answer on stdout
    #[arg(long, hide = true)]
    pub event: bool,
}
