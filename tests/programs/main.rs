//! The programs envai installs, updates and takes away, itself included. One test program, since each carries the whole crate.

#[path = "../support/mod.rs"]
mod support;

mod cli;
mod install;
mod installed;
mod installer;
mod program;
mod release;
mod remote;
mod removal;
mod signed;
mod upgrade;
