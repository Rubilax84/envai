//! The question a command asks before it takes something away.

use std::io::IsTerminal;

use anyhow::{Result, bail};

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
