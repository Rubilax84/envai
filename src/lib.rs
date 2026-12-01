//! claude-nest: Claude Code installed into one folder, with a login, skills
//! and rules that work only there.
//!
//! `core` knows nothing of the terminal; `ui` draws and decides nothing;
//! `commands` joins the two, one file for each verb.

pub mod commands;
pub mod core;
pub mod ui;
