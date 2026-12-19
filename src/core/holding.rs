//! What an agent's own settings say holds the commands it runs. envai only
//! reads it: the agent alone keeps to it.

use std::path::Path;

/// One of its settings.
#[derive(Debug, PartialEq, Eq)]
pub enum Setting {
    Is(String),
    /// Nobody set it, so the agent goes by its own default.
    NotSet,
    /// Why envai cannot tell.
    Unknown(&'static str),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Held {
    /// envai knows of no setting of the agent's that holds its commands.
    Untold,
    /// Two things apart: a sandbox limits what a command can do, and asking
    /// only who lets it run. Never asking is no weaker sandbox, and asking
    /// is none.
    AsSet { sandbox: Setting, asks: Setting },
}

/// An agent envai starts and does not hold itself. Not part of `Outside`,
/// which starts and watches it.
pub trait Holding: Sync {
    fn held(&self, profile: &Path, home: &Path, cwd: &Path) -> Held;
}
