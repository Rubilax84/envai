//! What the dashboard and the doctor draw, and what its keys do. One test program, since each carries the whole crate.

#[path = "../support/settings.rs"]
mod settings;
#[path = "../support/mod.rs"]
mod support;

#[cfg(target_os = "macos")]
mod actions;
#[cfg(target_os = "macos")]
mod colours;
mod grouping;
mod main_screen;
mod picker;
mod report_findings;
mod rooms_screen;
mod screen;
mod screens;
mod settings_screen;
mod side_by_side;
mod skin_cli;
mod talking;
