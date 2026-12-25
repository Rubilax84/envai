//! Search across the Claude transcripts, Codex rollouts and Antigravity
//! conversations of one account's profiles.

pub mod active_model;
mod address;
pub mod after_compaction;
pub mod antigravity_brain;
mod antigravity_db;
pub mod antigravity_scope;
pub mod bm25;
pub mod cache;
mod call_view;
pub mod claude_scope;
pub mod codex_rollout;
pub mod codex_scope;
pub mod commit;
pub mod cwd_book;
pub mod earlier;
pub mod entry;
pub mod events;
pub mod folder;
pub mod format;
pub mod fuse;
mod git_call;
mod git_line;
pub mod handoff;
mod head;
mod head_cwd;
mod listed;
mod load;
pub mod mask;
pub mod model;
pub mod nearest;
mod noise;
mod own_compaction;
pub mod packet;
mod per_session;
mod pick;
pub mod render;
pub mod scope;
pub mod search;
pub mod searched;
pub mod semantic;
pub mod session;
mod shell_view;
pub mod show;
pub mod since;
pub mod stale;
pub mod subagent_start;
mod subagent_task;
mod taint;
pub mod transcript;
pub mod tune;
pub mod usage;
pub mod vectors;
mod view;
pub mod words;
pub(super) mod worktrees;

pub use address::make_unique;
pub use antigravity_scope::{antigravity_homes_in_scope, conversations_in_scope};
pub use cache::Cache;
pub use claude_scope::{transcripts_in_scope, transcripts_inside};
pub use codex_scope::{codex_homes_in_scope, rollouts_in_scope};
pub(crate) use entry::{masked_cut, minute};
pub use format::Format;
pub use load::Unread;
pub use scope::{Address, CallerWhy, TranscriptRef, caller_of, caller_profile_of, scoped_profiles};
pub use search::{
    DEFAULT_BUDGET, DEFAULT_LIMIT, Hit, Narrow, PER_SESSION, Passage, RECENT_ALWAYS, Reranker,
    SearchOptions, SearchOutcome, Texts, search, search_compact, search_narrowed,
};
pub use show::{Shown, ShownEntry, show};
pub use since::Since;
