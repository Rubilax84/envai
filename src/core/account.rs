use std::process::{Command, Stdio};
use std::time::SystemTime;

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::identity::{Identity, Login, UNSEEN};
use super::launch;
use super::nest::Nest;
use super::paths::Paths;
use super::registry::Record;
use super::text::printable;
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
    /// not say, and what is not a text is taken for not said.
    #[serde(deserialize_with = "text_or_nothing")]
    pub login_expires_at: Option<String>,
}

fn text_or_nothing<'de, D: Deserializer<'de>>(said: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(said)? {
        Value::String(text) => Some(text),
        _ => None,
    })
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

/// What a Claude made ready to be asked says.
pub fn answer(mut claude: Command) -> Result<Account> {
    let output = claude
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .context("cannot ask Claude who is signed in")?;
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
