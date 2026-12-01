use std::io::IsTerminal;

use anyhow::{Result, bail};

use super::app::App;
use super::login;
use crate::core::fsutil::tilde;
use crate::core::nest::Nest;

pub fn run(app: &App, nest: &Nest, yes: bool) -> Result<()> {
    if !yes {
        if !std::io::stdin().is_terminal() {
            bail!("remove asks before it acts; pass --yes to skip the question")
        }
        let question = format!(
            "Sign out and move Claude of {} to the Trash?",
            tilde(nest.root(), app.home())
        );
        if !cliclack::confirm(question)
            .initial_value(false)
            .interact()?
        {
            println!("Nothing was changed");
            return Ok(());
        }
    }
    println!("{}", remove(app, nest)?);
    Ok(())
}

/// Signs out first, while the profile is where the Keychain knows it: after
/// the move nothing could delete that entry.
pub fn remove(app: &App, nest: &Nest) -> Result<String> {
    let signed_out = login::sign_out(app, nest);
    let trashed = nest.move_to_trash(app.home())?;
    app.store.update(|registry| {
        registry.nests.remove(nest.root());
        Ok(())
    })?;
    let place = match trashed {
        Some(path) => format!(
            "Claude of this folder is in the Trash: {}",
            tilde(&path, app.home())
        ),
        None => "The folder's Claude was already gone".into(),
    };
    Ok(match signed_out {
        Ok(()) => place,
        Err(error) => format!(
            "{place}\nIt could not sign out ({error}). Its login may still be in Keychain Access \
             under Claude Code-credentials"
        ),
    })
}
