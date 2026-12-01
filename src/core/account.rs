use std::process::Stdio;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::claude::Identity;
use super::launch;
use super::nest::Nest;
use super::paths::Paths;
use super::registry::Record;
use super::text::printable;

/// Who is signed in to one folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub logged_in: bool,
    pub email: Option<String>,
    pub org_name: Option<String>,
    pub subscription_type: Option<String>,
    pub auth_method: Option<String>,
}

impl Account {
    pub fn label(&self) -> String {
        match (&self.email, self.logged_in) {
            (Some(email), true) => email.clone(),
            (None, true) => self
                .auth_method
                .clone()
                .unwrap_or_else(|| "signed in".into()),
            (_, false) => "not signed in".into(),
        }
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
            logged_in: identity.signed_in,
            email: identity.email,
            org_name: identity.company,
            subscription_type: identity.plan,
            auth_method: None,
        }
    }
}

/// Asks the folder's own Claude, the only one that can read its login.
pub fn read(nest: &Nest, record: &Record, paths: &Paths) -> Result<Account> {
    let args = ["auth", "status", "--json"].map(Into::into);
    let mut launch = launch::prepare(nest, record, paths, nest.root(), &args, std::env::vars_os())?;
    let output = launch
        .command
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
    })
}
