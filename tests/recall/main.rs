//! `envai recall` in one test program: each file here was a program of its
//! own once, and each of those carried the whole crate and the shared helpers
//! again. A test that needs a process to itself stays outside.

#[path = "../codex_rollouts/mod.rs"]
mod codex_rollouts;
#[path = "../commit_fixture/mod.rs"]
mod commit_fixture;
#[path = "../support/mod.rs"]
mod support;

#[cfg(target_os = "macos")]
mod antigravity;
mod codex;
mod codex_arguments;
mod codex_reader;
mod codex_scope;
mod commit;
mod commit_git;
mod compact_size;
mod events;
mod folder_profile;
mod kept;
mod mask_corpus;
mod mask_random;
mod narrow;
mod search;
mod session;
mod session_codex;
mod show_pick;
mod stale;
mod stats;
mod subagent;
mod tool_output;
mod tune;
