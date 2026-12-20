//! The arguments of `envai recall`.

use clap::Args;

use crate::core::agent::AgentKind;

#[derive(Args)]
pub struct OutputArgs {
    /// Maximum number of hits to show
    #[arg(long, default_value_t = crate::core::recall::DEFAULT_LIMIT, value_parser = at_least_one)]
    pub limit: usize,
    /// Compact results, one hit per line: `<address>#<n> <agent> <YYYY-MM-DD> <role> | <snippet>`
    #[arg(
        long,
        long_help = "Compact results, one hit per line: `<address>#<n> <agent> <YYYY-MM-DD> <role> | <snippet>`. Use `envai recall --compact \"<query>\"` to find earlier messages. Each hit starts with an address. Copy it intact into `envai recall --show <address>` to check the source. An ellipsis marks omitted text. Verify truncated excerpts before acting.",
        conflicts_with_all = [
            "show", "commit", "stats", "set", "tune", "untune", "get_model", "event"
        ]
    )]
    pub compact: bool,
}

#[derive(Args)]
pub struct RecallArgs {
    /// Words to search for: a command, a path, a number, a decision
    pub query: Vec<String>,
    #[command(flatten)]
    pub output: OutputArgs,
    /// Search every project folder of this account, not only this folder
    #[arg(long)]
    pub everywhere: bool,
    /// Only entries written since then: a span back from now (30m, 3h, 2d,
    /// 1w) or a day (2026-12-08, from midnight UTC)
    #[arg(long, value_name = "WHEN", conflicts_with_all = ["show", "session", "commit"])]
    pub since: Option<String>,
    /// Only one agent's sessions: claude, codex or antigravity (agy)
    #[arg(long, conflicts_with_all = ["show", "session", "commit"])]
    pub agent: Option<AgentKind>,
    /// At most this many hits of one session, shown together; what is left
    /// out is counted as "+N more in this session"
    #[arg(
        long,
        value_name = "K",
        default_value_t = crate::core::recall::PER_SESSION,
        value_parser = at_least_one,
        conflicts_with_all = ["show", "session", "commit"]
    )]
    pub per_session: usize,
    /// Print entries whole: `<session>#<n>`, a span `#<first>-<last>`, the
    /// last few `#-<count>`, after `<session>:<agent>` for a subagent. A shell
    /// call shows its command and the head of its output, masked; what is not
    /// found is a warning on stderr. An address of another folder's session
    /// needs --everywhere
    #[arg(long, value_name = "ADDRESS", num_args = 1.., conflicts_with = "query")]
    pub show: Vec<String>,
    /// One session's latest entries (its id, or the first 6 or more characters
    /// of it); with words, search that session only. Another folder's needs
    /// --everywhere
    #[arg(long, value_name = "ID", conflicts_with = "show")]
    pub session: Option<String>,
    /// The session that made a commit and the entries that explain why (its
    /// hash or 7 to 64 digits of it); no words, no --session
    #[arg(long, value_name = "SHA")]
    pub commit: Option<String>,
    /// How many lookups (searches, --show, --commit, handoff) each Claude
    /// profile's sessions made: the last 7 days, or --since; this folder's
    /// sessions, or --everywhere. Counts only
    #[arg(
        long,
        conflicts_with_all = [
            "query", "show", "session", "commit", "agent", "set", "tune", "untune", "get_model"
        ]
    )]
    pub stats: bool,
    /// Turn recall after a compaction on or off for a Claude profile
    #[arg(
        long,
        value_parser = ["on", "off"],
        value_name = "STATE",
        conflicts_with_all = NON_SETTINGS_ARGS
    )]
    pub set: Option<String>,
    /// The profile for --set, by default the folder's
    #[arg(long, requires = "set", conflicts_with_all = NON_SETTINGS_ARGS)]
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

// Apply conflicts to both flags. Clap waives a required argument when
// another supplied argument conflicts with it.
const NON_SETTINGS_ARGS: &[&str] = &[
    "query",
    "compact",
    "show",
    "session",
    "commit",
    "get_model",
    "event",
    "agent",
    "since",
    "everywhere",
    "per_session",
    "limit",
    "tune",
    "untune",
    "stats",
];

/// A count of one or more.
fn at_least_one(raw: &str) -> Result<usize, String> {
    match raw.parse::<usize>() {
        Ok(count) if count > 0 => Ok(count),
        _ => Err(format!("{raw:?} is not a count of one or more")),
    }
}
