//! Search across the Claude transcripts of one account's profiles.

pub mod bm25;
pub mod cache;
pub mod events;
pub mod handoff;
pub mod mask;
pub mod render;
pub mod scope;
pub mod search;
pub mod transcript;
pub mod words;

pub use cache::Cache;
pub use scope::{
    Address, TranscriptRef, claude_profile_homes, scoped_profiles, transcripts_in_scope,
};
pub use search::{
    DEFAULT_BUDGET, DEFAULT_LIMIT, Hit, RECENT_ALWAYS, SearchOptions, SearchOutcome, ShownEntry,
    search, show,
};
