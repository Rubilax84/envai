//! Search across the Claude transcripts and Codex rollouts of one account's profiles.

pub mod active_model;
mod address;
pub mod bm25;
pub mod cache;
mod call_view;
pub mod claude_scope;
pub mod codex_rollout;
pub mod codex_scope;
pub mod commit;
pub mod cwd_book;
pub mod entry;
pub mod events;
mod folder;
pub mod format;
pub mod fuse;
mod git_call;
mod git_line;
pub mod handoff;
mod head_cwd;
mod load;
pub mod mask;
pub mod model;
pub mod nearest;
mod noise;
pub mod render;
pub mod scope;
pub mod search;
pub mod semantic;
pub mod session;
mod shell_view;
pub mod show;
pub mod stale;
pub mod subagent_start;
mod subagent_task;
pub mod transcript;
pub mod tune;
pub mod vectors;
pub mod words;

pub use address::make_unique;
pub use cache::Cache;
pub use claude_scope::transcripts_in_scope;
pub use codex_scope::{codex_homes_in_scope, rollouts_in_scope};
pub use format::Format;
pub use scope::{Address, TranscriptRef, caller_profile_of, claude_profile_homes, scoped_profiles};
pub use search::{
    DEFAULT_BUDGET, DEFAULT_LIMIT, Hit, Passage, RECENT_ALWAYS, Reranker, SearchOptions,
    SearchOutcome, Texts, search,
};
pub use show::{ShownEntry, show};
