//! The sites a confined Claude may reach.

use anyhow::{Result, bail};

const LOCAL: &str = "localhost";

/// A star for a whole ending would be any site again: `*.com`, or `*`.
pub fn checked(raw: &str) -> Result<String> {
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
