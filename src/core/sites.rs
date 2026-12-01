//! The sites a confined Claude may reach. Nobody said which: any.

use anyhow::{Result, bail};

const ANY: &str = "any";
const NONE: &str = "none";
const LOCAL: &str = "localhost";

pub type Sites = Option<Vec<String>>;

pub fn parse(raw: &str) -> Result<Sites> {
    match raw.trim() {
        ANY | "" => Ok(None),
        NONE => Ok(Some(Vec::new())),
        list => {
            let sites = list.split(',').map(|site| checked(site.trim()));
            let mut sites: Vec<_> = sites.collect::<Result<_>>()?;
            sites.sort();
            sites.dedup();
            Ok(Some(sites))
        }
    }
}

pub fn show(sites: &Sites) -> String {
    match sites {
        None => ANY.into(),
        Some(sites) if sites.is_empty() => NONE.into(),
        Some(sites) => sites.join(","),
    }
}

/// A star for a whole ending would be any site again: `*.com`, or `*`.
fn checked(raw: &str) -> Result<String> {
    let site = raw.to_ascii_lowercase();
    let name = site.strip_prefix("*.").unwrap_or(&site);
    let labels: Vec<_> = name.split('.').collect();
    let label = |label: &&str| {
        let plain = |c: char| c.is_ascii_alphanumeric() || c == '-';
        !label.is_empty() && label.chars().all(plain)
    };
    if labels.len() < 2 && site != LOCAL || !labels.iter().all(label) {
        bail!(
            "'{raw}' is not a site. Write it as github.com, or as *.github.com for what is \
             under it; or any, or none"
        )
    }
    Ok(site)
}
