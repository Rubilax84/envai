use std::io;
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::bounded;
use super::identity::{Identity, Login, UNSEEN};
use super::launch;
use super::nest::Nest;
use super::paths::Paths;
use super::profile::Profile;
use super::registry::Record;
use super::text::{printable, text_or_nothing};
use super::utc;

/// Who is signed in to one folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    /// Nothing when it cannot be told from where this runs.
    pub logged_in: Option<bool>,
    pub email: Option<String>,
    pub org_name: Option<String>,
    pub subscription_type: Option<String>,
    pub auth_method: Option<String>,
    /// When the login stops working, as Claude writes it. Older Claudes do
    /// not say.
    #[serde(deserialize_with = "text_or_nothing")]
    pub login_expires_at: Option<String>,
}

impl Account {
    pub fn label(&self) -> String {
        match (&self.email, self.logged_in) {
            (Some(email), Some(true)) => email.clone(),
            (None, Some(true)) => self
                .auth_method
                .clone()
                .unwrap_or_else(|| "signed in".into()),
            (_, Some(false)) => "not signed in".into(),
            (_, None) => UNSEEN.into(),
        }
    }

    /// Claude says nobody is signed in when it is its own login that it cannot
    /// see.
    pub fn doubted(self, login: Login) -> Self {
        let logged_in = match self.logged_in {
            Some(false) if login == Login::Unseen => None,
            said => said,
        };
        Self { logged_in, ..self }
    }

    /// Only a login that is there runs out.
    pub fn login_ends(&self) -> Option<SystemTime> {
        let held = self.logged_in == Some(true);
        let ends = self.login_expires_at.as_deref().filter(|_| held);
        ends.and_then(utc::parse)
    }

    pub fn plan(&self) -> Option<String> {
        let parts: Vec<&str> = [&self.subscription_type, &self.org_name]
            .into_iter()
            .flatten()
            .map(String::as_str)
            .collect();
        if parts.is_empty() {
            None
        } else {
            Some(parts.join(" · "))
        }
    }
}

/// What the profile's files say, when there is no Claude yet to ask.
impl From<Identity> for Account {
    fn from(identity: Identity) -> Self {
        Self {
            logged_in: identity.login.known(),
            email: identity.email,
            org_name: identity.company,
            subscription_type: identity.plan,
            auth_method: None,
            login_expires_at: None,
        }
    }
}

/// Asks the folder's own Claude, the only one that can read its login.
pub fn read(nest: &Nest, record: &Record, paths: &Paths) -> Result<Account> {
    let args = ASK.map(Into::into);
    let launch = launch::prepare(nest, record, paths, nest.root(), &args, std::env::vars_os())?;
    answer(launch.command)
}

/// What a Claude is asked for who is signed in to it.
pub const ASK: [&str; 3] = ["auth", "status", "--json"];

/// The longest an agent is waited for when asked about its login: it asks
/// the system's store of logins, and a locked one may wait for the person.
pub(super) const WAIT: Duration = Duration::from_secs(30);
/// The most kept of what an agent says of its login: a few short lines.
const MOST_BYTES: usize = 64 * 1024;

/// What `agent`, asked about its login, printed within `limit`.
pub(super) fn told(agent: &mut Command, limit: Duration) -> io::Result<Output> {
    bounded::output(agent, limit, MOST_BYTES)
}

/// What a Claude made ready to be asked says.
pub fn answer(claude: Command) -> Result<Account> {
    answer_within(claude, WAIT)
}

fn answer_within(mut claude: Command, limit: Duration) -> Result<Account> {
    let output = told(&mut claude, limit).context("cannot ask Claude who is signed in")?;
    parse(&output.stdout)
}

pub fn parse(stdout: &[u8]) -> Result<Account> {
    let account: Account = serde_json::from_slice(stdout)
        .context("Claude's answer about the login is not readable")?;
    let clean = |text: Option<String>| text.map(|text| printable(&text));
    Ok(Account {
        logged_in: account.logged_in,
        email: clean(account.email),
        org_name: clean(account.org_name),
        subscription_type: clean(account.subscription_type),
        auth_method: clean(account.auth_method),
        login_expires_at: clean(account.login_expires_at),
    })
}

/// The profiles whose login can be asked when it ends: only a login that is
/// there runs out, and only Claude says when.
pub fn ending(profiles: &[Profile]) -> impl Iterator<Item = &Profile> {
    let claudes = profiles.iter().filter(|profile| profile.agent.is_claude());
    claudes.filter(|profile| profile.identity.signed_in())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(script: &str, limit: Duration) -> Result<Account> {
        let mut sh = Command::new("/bin/sh");
        sh.args(["-c", script]);
        answer_within(sh, limit)
    }

    #[test]
    fn a_claude_that_does_not_answer_is_not_waited_for() {
        let late = asked("exec sleep 30", Duration::from_millis(100)).unwrap_err();
        let late = format!("{late:#}");
        assert!(late.contains("did not answer in time"), "{late}");
        let said = asked(r#"echo '{"loggedIn":true}'; echo oops >&2"#, WAIT);
        assert_eq!(said.unwrap().logged_in, Some(true));
        assert!(asked("echo no", WAIT).is_err(), "not readable");
    }
}
