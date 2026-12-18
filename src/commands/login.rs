use anyhow::{Result, bail};

use super::app::App;
use super::run::spawn;
use crate::core::account;
use crate::core::agent::AgentKind;
use crate::core::limits;
use crate::core::nest::Nest;
use crate::ui::{report, theme};

pub fn run(app: &App, nest: &Nest) -> Result<()> {
    sign_in(app, nest)?;
    let typing = app.make_typing_work();
    let starts_here = app
        .place()?
        .is_some_and(|place| place.profile == nest.profile());
    if starts_here {
        println!(
            "{}",
            report::start(nest.root(), &typing, app.home(), AgentKind::Claude)
        );
    }
    Ok(())
}

pub fn sign_in(app: &App, nest: &Nest) -> Result<()> {
    if !spawn(app, nest, nest.root(), &["auth", "login"])?.success() {
        bail!("Claude did not sign in. Try again with envai login")
    }
    forget_limits(app, nest);
    let account = account::read(nest, &app.record(nest)?, &app.paths)?;
    let scope = if nest.is_shared() {
        ""
    } else {
        ", only in this folder"
    };
    println!(
        "{} {}{scope}",
        theme::good("✓ Signed in as"),
        account.label()
    );
    Ok(())
}

pub fn sign_out(app: &App, nest: &Nest) -> Result<()> {
    if !spawn(app, nest, nest.root(), &["auth", "logout"])?.success() {
        bail!("Claude did not sign out")
    }
    forget_limits(app, nest);
    Ok(())
}

/// The limits kept for the profile were another login's: not shown again.
fn forget_limits(app: &App, nest: &Nest) {
    limits::forget(&app.paths.cache_dir, &nest.profile());
}
