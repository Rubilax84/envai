//! Which codeglance is the newest, as crates.io answers: cargo installs it
//! from there, so its newest stable version is the one an upgrade brings.

use anyhow::{Context, Result};
use serde::Deserialize;

use super::NAME;
use crate::core::net;
use crate::core::newest::Newest;
use crate::core::release::Version;

const API: &str = "https://crates.io/api/v1/crates";

pub struct CratesIo {
    agent: ureq::Agent,
}

/// crates.io turns away whoever does not say who asks.
impl Default for CratesIo {
    fn default() -> Self {
        Self {
            agent: net::introduced().build().into(),
        }
    }
}

impl Newest for CratesIo {
    fn newest(&self) -> Result<Version> {
        version_in(&net::text(&self.agent, &format!("{API}/{NAME}"))?)
    }
}

#[derive(Deserialize)]
struct Answer {
    #[serde(rename = "crate")]
    published: Published,
}

#[derive(Deserialize)]
struct Published {
    max_stable_version: Option<String>,
}

/// The newest stable version in what crates.io answers about the crate.
pub fn version_in(answer: &str) -> Result<Version> {
    let answer: Answer =
        serde_json::from_str(answer).context("crates.io answered in a way envai cannot read")?;
    let newest = answer.published.max_stable_version.unwrap_or_default();
    newest
        .parse()
        .context("crates.io does not say which codeglance is the newest")
}
