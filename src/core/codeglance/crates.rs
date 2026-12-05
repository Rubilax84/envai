//! Which codeglance is the newest, as crates.io answers: cargo installs it
//! from there, so its newest stable version is the one an upgrade brings.
//! Asked of the sparse index cargo itself reads: one short line per
//! version, where the API answers with the whole crate's record.

use anyhow::{Context, Result};
use serde::Deserialize;

use super::NAME;
use crate::core::net;
use crate::core::newest::Newest;
use crate::core::release::Version;

const INDEX: &str = "https://index.crates.io";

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
        let address = format!("{INDEX}/{}", index_path(NAME));
        version_in(&net::text(&self.agent, &address)?)
    }
}

/// Where the index keeps a crate, by cargo's rule: a folder by the length of
/// a short name, two of two letters each for a longer one.
pub fn index_path(name: &str) -> String {
    let name = name.to_ascii_lowercase();
    match name.len() {
        1 => format!("1/{name}"),
        2 => format!("2/{name}"),
        3 => format!("3/{}/{name}", &name[..1]),
        _ => format!("{}/{}/{name}", &name[..2], &name[2..4]),
    }
}

#[derive(Deserialize)]
struct Line {
    vers: String,
    #[serde(default)]
    yanked: bool,
}

/// The newest stable version of the index's lines that is not yanked. The
/// lines go in the order versions were published, and a fix to an older
/// line may come after a newer one, so the highest wins, not the last.
pub fn version_in(answer: &str) -> Result<Version> {
    let mut newest: Option<Version> = None;
    for line in answer.lines().filter(|line| !line.trim().is_empty()) {
        let line: Line =
            serde_json::from_str(line).context("crates.io answered in a way envai cannot read")?;
        if line.yanked || line.vers.contains('-') {
            continue;
        }
        let Ok(version) = line.vers.parse::<Version>() else {
            continue;
        };
        if newest.as_ref().is_none_or(|known| version > *known) {
            newest = Some(version);
        }
    }
    newest.context("crates.io does not say which codeglance is the newest")
}
