//! Search across the Claude transcripts of one account's profiles.

pub mod bm25;
pub mod cache;
pub mod events;
pub mod fuse;
pub mod handoff;
pub mod mask;
pub mod model;
pub mod render;
pub mod scope;
pub mod search;
pub mod semantic;
pub mod transcript;
pub mod vectors;
pub mod words;

pub use cache::Cache;
pub use scope::{
    Address, TranscriptRef, claude_profile_homes, scoped_profiles, transcripts_in_scope,
};
pub use search::{
    DEFAULT_BUDGET, DEFAULT_LIMIT, Hit, Passage, RECENT_ALWAYS, Reranker, SearchOptions,
    SearchOutcome, ShownEntry, Texts, search, show,
};
