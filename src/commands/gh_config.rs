//! `envai config gh-config`: the folder gh keeps a profile's GitHub login
//! in, carried to its Claude's settings and, for every other agent and the
//! terminal, to the gh wrapper. envai never signs in nor reads a token: the
//! person signs in with gh itself.

use std::path::Path;

use anyhow::Result;

use super::app::App;
use crate::core::fsutil::{rewrite, tilde};
use crate::core::gh_account::{holds_login, login_command};
use crate::core::gh_env;
use crate::core::gh_wrapper::{self, Outcome, Wrapper};
use crate::core::github::Login;
use crate::core::hooks::SETTINGS;
use crate::core::nest::Nest;
use crate::ui::theme;

/// A login of `envai github` and a folder named here each put their own
/// `GH_CONFIG_DIR` in front of Claude; the settings' one wins. That login is
/// not taken away (it would forget a token): the person is told instead.
fn beside_own_login(app: &App, nest: &Nest) -> Result<Option<String>> {
    let Some(login) = Login::of(nest) else {
        return Ok(None);
    };
    let name = app.name(nest)?;
    let user = login.user().unwrap_or_else(|| "a GitHub account".into());
    Ok(Some(format!(
        "{name} also has a GitHub login of envai github ({user}); this folder goes \
         before it. To forget that one: envai github --profile {name} --logout"
    )))
}

/// The profile's Claude settings say `after`; where nothing is named any
/// more, `before` is taken out. A new folder simply takes the old one's place.
pub fn carry(nest: &Nest, before: Option<&Path>, after: Option<&Path>) -> Result<()> {
    let settings = nest.profile().join(SETTINGS);
    match (before, after) {
        (_, Some(dir)) => rewrite(&settings, |text| gh_env::with_dir(text, dir))?,
        (Some(old), None) => rewrite(&settings, |text| gh_env::without_dir(text, old))?,
        (None, None) => false,
    };
    Ok(())
}

/// What is left to the person once the setting is kept, a line each; nothing
/// where no folder is named.
pub fn left_to_do(app: &App, nest: &Nest, after: Option<&Path>) -> Result<Vec<String>> {
    let Some(dir) = after else {
        return Ok(Vec::new());
    };
    let sign_in = (!holds_login(dir)).then(|| {
        let command = theme::accent(login_command(dir, app.home()));
        format!("No GitHub login there yet. Sign in: {command}")
    });
    Ok(beside_own_login(app, nest)?
        .into_iter()
        .chain(sign_in)
        .collect())
}

pub fn told(app: &App, nest: &Nest, after: Option<&Path>) -> Result<()> {
    for line in left_to_do(app, nest, after)? {
        println!("  {line}");
    }
    let outcome = refresh(app)?;
    if let Some(line) = said(app, &outcome) {
        println!("  {line}");
    }
    Ok(())
}

/// After the folders of a profile changed: a word only where the wrapper
/// changed or cannot be written. A failure is told, never fatal, for the
/// folder itself was set as asked. Returned, not printed: the dashboard
/// shows it in its own place.
fn refresh_after_folders(app: &App) -> Option<String> {
    match refresh(app) {
        Ok(outcome) => said(app, &outcome),
        Err(error) => Some(format!("gh wrapper not updated: {error:#}")),
    }
}

/// `message` with what became of the wrapper under it, if anything did.
pub fn with_wrapper_news(app: &App, message: String) -> String {
    match refresh_after_folders(app) {
        Some(news) => format!("{message}\n{news}"),
        None => message,
    }
}

fn refresh(app: &App) -> Result<Outcome> {
    let routes = gh_wrapper::routes(&app.profiles()?);
    let path = std::env::var_os("PATH");
    Wrapper::of(&app.paths).sync(&routes, path.as_deref())
}

fn said(app: &App, outcome: &Outcome) -> Option<String> {
    let wrapper = Wrapper::of(&app.paths).file;
    let shown = tilde(&wrapper, app.home());
    let bin = wrapper.parent().map(|dir| tilde(dir, app.home()));
    let bin = bin.unwrap_or_default();
    Some(match outcome {
        Outcome::Unchanged | Outcome::NotNeeded => return None,
        Outcome::Written => format!(
            "{} {shown} gives gh each profile's GitHub login in its folders, \
             for Codex, Antigravity and terminals too",
            theme::good("✓")
        ),
        Outcome::Removed => format!(
            "{} {shown} is gone: no profile names a gh folder",
            theme::good("✓")
        ),
        Outcome::Foreign => format!(
            "{shown} is not envai's, so Codex, Antigravity and terminals keep gh's own login. \
             Move it away and run envai config gh-config again"
        ),
        Outcome::AnotherLists => format!(
            "{shown} was made for another list of profiles (ENVAI_DIR), so it is left as it is and \
             does not know this list's folders. Where that list is of no use any more, delete the \
             file and run envai config gh-config again"
        ),
        Outcome::NoGh => {
            "gh is not installed, so there is no gh to send to this login: brew install gh".into()
        }
        Outcome::NotFirst { real } => format!(
            "{bin} is not on PATH ahead of {}, so Codex, Antigravity and terminals keep gh's own login. \
             Put {bin} first on PATH and run envai config gh-config again",
            tilde(real, app.home())
        ),
    })
}
