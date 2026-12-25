//! The watch: the system starts envai when what an agent reads by itself
//! changes, without envai being started, and what holds a danger is moved
//! where no agent reads it.

pub mod at_start;
pub mod binary;
pub mod click;
pub mod left_for;
pub mod lock;
pub mod log;
pub(crate) mod marketplace;
pub mod notifier;
pub mod notify;
mod only_readme;
pub mod quarantine;
pub mod readers;
mod readmes;
mod recheck;
pub mod refused;
pub mod reveal;
pub mod service;
pub mod shares;
pub mod state;
pub mod sweep;
pub mod told;
pub mod unit;
pub mod untold;

mod launchd;
mod systemd;
