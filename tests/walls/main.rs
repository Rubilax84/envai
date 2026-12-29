//! What an agent may touch, and when it asks. One test program, since each carries the whole crate.

#[path = "../support/mod.rs"]
mod support;

mod approval;
mod approval_cli;
mod asking;
mod confine;
mod isolation;
mod sandbox;
mod servers;
mod sites;
mod strict;
mod why;
mod workflows;
