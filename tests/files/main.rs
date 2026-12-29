//! Files a person or an agent keeps: read safely, changed in place. One test program, since each carries the whole crate.

#[path = "../support/mod.rs"]
mod support;

mod jsonc;
mod long_lines;
mod plain_files;
mod rewrite;
mod toml_lines;
mod utc;
