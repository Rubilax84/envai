//! Profiles and folders: which there are and what starts where. One test program, since each carries the whole crate.

#[path = "../codex_rollouts/mod.rs"]
mod codex_rollouts;
#[path = "../support/mod.rs"]
mod support;

mod base;
mod busy;
mod cli;
mod complete;
mod folder;
mod groups;
mod handoff;
mod ide;
mod launch;
mod os;
mod profiles;
mod restart;
mod sessions;
mod talks;
