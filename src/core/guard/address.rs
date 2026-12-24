//! Whether a command that sends or fetches something reaches past this
//! computer and the network it is in, as far as the addresses in it tell.

use std::net::{Ipv4Addr, Ipv6Addr};

/// Names that lead nowhere else.
const HERE: [&str; 2] = ["localhost", "host.docker.internal"];
const HERE_UNDER: [&str; 3] = [".localhost", ".local", ".test"];

/// Whether `text` reaches somewhere else. One whose address is not known is
/// taken for one that does.
pub fn leaves(text: &str) -> bool {
    let mut hosts = text.split("://").skip(1).map(host).peekable();
    match hosts.peek() {
        Some(_) => hosts.any(|host| !is_near(host)),
        None => !text.split_whitespace().any(|word| is_near(host(word))),
    }
}

/// The host an address starts with, past who signs in there.
fn host(address: &str) -> &str {
    let end = |c: char| c.is_whitespace() || "/?#\"'`\\|;&)<>,".contains(c);
    let authority = address.split(end).next().unwrap_or_default();
    let host = authority.rsplit('@').next().unwrap_or_default();
    match host.strip_prefix('[') {
        Some(host) => host.split(']').next().unwrap_or_default(),
        None => host.split(':').next().unwrap_or_default(),
    }
}

fn is_near(host: &str) -> bool {
    let host = host.to_ascii_lowercase();
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_link_local() || ip.is_unspecified();
    }
    if let Ok(ip) = host.parse::<Ipv6Addr>() {
        return ip.is_loopback() || ip.is_unspecified();
    }
    HERE.contains(&host.as_str()) || HERE_UNDER.iter().any(|end| host.ends_with(end))
}

#[cfg(test)]
mod tests;
