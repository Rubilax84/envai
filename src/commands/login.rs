use anyhow::{Result, bail};

use super::app::App;
use super::run::spawn;
use crate::core::account;
use crate::core::nest::Nest;
use crate::ui::report;

pub fn run(app: &App, nest: &Nest) -> Result<()> {
    sign_in(app, nest)?;
    let typing = app.make_typing_work();
    println!("{}", report::start(nest.root(), &typing, app.home()));
    Ok(())
}

pub fn sign_in(app: &App, nest: &Nest) -> Result<()> {
    if !spawn(app, nest, nest.root(), &["auth", "login"])?.success() {
        bail!("Claude did not sign in. Try again with claude-nest login")
    }
    let account = account::read(nest, &app.record(nest)?, &app.paths)?;
    println!("Signed in as {}, only in this folder", account.label());
    Ok(())
}

pub fn sign_out(app: &App, nest: &Nest) -> Result<()> {
    if !spawn(app, nest, nest.root(), &["auth", "logout"])?.success() {
        bail!("Claude did not sign out")
    }
    Ok(())
}
