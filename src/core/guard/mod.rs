//! What an agent runs while it works, held against the rules of the scan:
//! before each call by a hook (`hook`), which for now asks nothing and keeps
//! what it noticed in a journal (`journal`), and after a session from its
//! transcript (`transcripts`). Both ask one question of one call
//! (`weigh`): is it worth a person's look, and would it be worth stopping
//! for. Apart from that they tell what the call does outside this computer
//! (`outward`, counted by `tally`). Nothing here ever tells an agent that a call is allowed.

pub mod act;
mod address;
mod asks;
mod event;
pub mod hook;
pub mod journal;
pub mod outward;
pub mod review;
pub mod summary;
pub mod tally;
mod transcripts;
mod walk;
mod weigh;

pub use act::Act;
pub use event::Call;
pub use weigh::{Noticed, TOO_LONG, TOO_MANY, Weighed, Weight, weigh};
