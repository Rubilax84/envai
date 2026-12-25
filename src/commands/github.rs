//! envai github: a GitHub login of the profile's own, which only its Claude
//! uses. The Mac's own gh login and SSH keys stay as they are.

use std::process::Command;

use anyhow::{Context, Result, bail};

use super::app::App;
use crate::core::fsutil::{private_dir, tilde};
use crate::core::github::{self, CONFIG_DIR_VAR, Login};
use crate::core::nest::Nest;
use crate::core::programs;
use crate::ui::theme;

pub fn run(app: &App, nest: &Nest, sign_out: bool) -> Result<()> {
    let name = app.name(nest)?;
    if sign_out {
        return forget(nest, &name);
    }
    if let Some(dir) = app.record(nest)?.config.gh_config {
        bail!(
            "{name} sends gh to {} in its folders (gh-config). Use one of the two: \
             envai config --profile {name} gh-config none first",
            tilde(&dir, app.home())
        )
    }
    let dir = github::dir(nest);
    private_dir(&dir)?;
    for step in login_steps() {
        let mut gh = Command::new(programs::here("gh"));
        for other in github::OTHER_LOGINS {
            gh.env_remove(other);
        }
        gh.args(step).env(CONFIG_DIR_VAR, &dir);
        let done = gh
            .status()
            .context("cannot run gh. Install it: brew install gh")?;
        if !done.success() {
            bail!("gh did not sign in. Try again with envai github --profile {name}")
        }
    }
    let user = Login::of(nest).and_then(|login| login.user());
    let user = user.unwrap_or_else(|| "a GitHub account".into());
    println!(
        "{} {user} for {name}: only its Claude uses it",
        theme::good("✓ GitHub signed in as")
    );
    let sites = app.record(nest)?.config.allow_net;
    let missing = sites
        .as_deref()
        .map(github::unreachable)
        .unwrap_or_default();
    if !missing.is_empty() {
        let list = missing.join(",");
        println!("  A confined session reaches GitHub once allow-net has {list}");
    }
    Ok(())
}

/// The Keychain is out of a confined session's reach, and git is left alone:
/// gh asks to set it up for the whole Mac when the way in is https.
fn login_steps() -> [&'static [&'static str]; 2] {
    [
        &[
            "auth",
            "login",
            "--hostname",
            "github.com",
            "--git-protocol",
            "ssh",
            "--skip-ssh-key",
            "--insecure-storage",
        ],
        &[
            "config",
            "set",
            "git_protocol",
            "https",
            "--host",
            "github.com",
        ],
    ]
}

fn forget(nest: &Nest, name: &str) -> Result<()> {
    if !github::forget(nest).context("cannot forget the GitHub login")? {
        println!("{name} has no GitHub login of its own");
        return Ok(());
    }
    println!(
        "{} {name} forgot its GitHub login. It stays valid on GitHub until you revoke it \
         under Settings, Applications",
        theme::good("✓")
    );
    Ok(())
}
