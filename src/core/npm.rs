//! Which version of a package is the newest, as the npm registry answers:
//! the one `npm install -g` brings.

use anyhow::{Context, Result};
use serde::Deserialize;

use super::net;
use super::newest::Newest;
use super::release::Version;

const REGISTRY: &str = "https://registry.npmjs.org";

pub struct NpmRegistry {
    agent: ureq::Agent,
    package: &'static str,
}

impl NpmRegistry {
    pub fn of(package: &'static str) -> Self {
        Self {
            agent: net::careful().build().into(),
            package,
        }
    }
}

impl Newest for NpmRegistry {
    fn newest(&self) -> Result<Version> {
        version_in(&net::text(&self.agent, &address(self.package))?)
    }
}

/// Where the registry answers about a package's newest; a scoped package's
/// slash is sent as npm itself sends it.
pub fn address(package: &str) -> String {
    format!("{REGISTRY}/{}/latest", package.replace('/', "%2F"))
}

#[derive(Deserialize)]
struct Answer {
    version: String,
}

/// The version in what the registry answers about a package's newest.
pub fn version_in(answer: &str) -> Result<Version> {
    let answer: Answer =
        serde_json::from_str(answer).context("npm answered in a way envai cannot read")?;
    answer
        .version
        .parse()
        .with_context(|| format!("npm names a version envai cannot read: {}", answer.version))
}
