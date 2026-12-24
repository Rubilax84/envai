//! What is printed outside the dashboard stays until the person has read
//! it: the dashboard clears the screen as it comes back.

use anyhow::{Context, Result};

use crate::ui::theme;

/// The outcome, given back once the person has read why it failed.
pub fn seen_through<T>(outcome: Result<T>) -> Result<T> {
    if let Err(error) = &outcome {
        theme::print_error(error);
        wait_for_enter()?;
    }
    outcome
}

pub fn wait_for_enter() -> Result<()> {
    println!("\nPress Enter to go back");
    std::io::stdin()
        .read_line(&mut String::new())
        .context("cannot read the key")?;
    Ok(())
}
