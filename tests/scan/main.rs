//! What is read before an agent starts, and watched afterwards. One test program, since each carries the whole crate.

#[path = "../support/mod.rs"]
mod support;

mod corpus;
mod guard;
mod itself;
mod judge_rules;
mod places;
mod scan;
mod start_asked;
mod watch;
mod watch_at_start;
