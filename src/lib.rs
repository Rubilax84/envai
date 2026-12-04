//! envai: which Claude Code, Codex or Antigravity CLI works in which folder,
//! each login kept apart.
//!
//! `core` knows nothing of the terminal; `ui` draws and decides nothing;
//! `commands` joins the two, one file for each verb.

pub mod commands;
pub mod core;
pub mod ui;
