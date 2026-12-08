//! Search across the Claude transcripts and Codex rollouts of one account's profiles.

pub mod active_model;
pub mod bm25;
pub mod cache;
pub mod codex_cwds;
pub mod codex_rollout;
pub mod codex_scope;
pub mod commit;
pub mod entry;
pub mod events;
pub mod format;
pub mod fuse;
pub mod handoff;
pub mod mask;
pub mod model;
mod noise;
pub mod render;
pub mod scope;
pub mod search;
pub mod semantic;
pub mod session;
pub mod show;
pub mod stale;
pub mod transcript;
pub mod tune;
pub mod vectors;
pub mod words;

pub use cache::Cache;
pub use codex_scope::{codex_homes_in_scope, rollouts_in_scope};
pub use format::Format;
pub use scope::{
    Address, TranscriptRef, caller_profile_of, claude_profile_homes, scoped_profiles,
    transcripts_in_scope,
};
pub use search::{
    DEFAULT_BUDGET, DEFAULT_LIMIT, Hit, Passage, RECENT_ALWAYS, Reranker, SearchOptions,
    SearchOutcome, Texts, search,
};
pub use show::{ShownEntry, show};
