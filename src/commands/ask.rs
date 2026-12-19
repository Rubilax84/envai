//! Whether a person is there, and the question a command asks before it
//! takes something away.

use std::io::IsTerminal;

use anyhow::{Result, bail};

/// Whether a person is at the terminal: an agent that runs envai has none to
/// answer from or to read.
pub fn at_terminal() -> bool {
    std::io::stdin().is_terminal() && std::io::stderr().is_terminal()
}

/// Refuses with `message` where no person is there.
pub fn a_person(message: &str) -> Result<()> {
    if !at_terminal() {
        bail!("{message}")
    }
    Ok(())
}

/// Asks `question` where a person is at the terminal, no by default; `verb`
/// names the command that asks where nobody is there to answer.
pub fn confirmed(verb: &str, question: &str) -> Result<bool> {
    if !std::io::stdin().is_terminal() {
        bail!("{verb} asks before it acts; pass --yes to skip the question")
    }
    Ok(cliclack::confirm(question)
        .initial_value(false)
        .interact()?)
}
