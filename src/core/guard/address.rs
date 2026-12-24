//! Whether a command that sends or fetches something reaches past this
//! computer and the network it is in, as far as the addresses in it tell.

use std::net::{Ipv4Addr, Ipv6Addr};

/// Names that lead nowhere else.
const HERE: [&str; 2] = ["localhost", "host.docker.internal"];
/// Programs that take an address with no scheme before it.
const REACHING: [&str; 11] = [
    "curl", "wget", "nc", "ncat", "netcat", "telnet", "ssh", "scp", "sftp", "rsync", "ftp",
];
const HERE_UNDER: [&str; 3] = [".localhost", ".local", ".test"];

/// Whether `text` reaches somewhere else, `commands` being the
/// words of its commands. One whose address is not known is taken for one
/// that does.
pub fn leaves(text: &str, commands: &[Vec<String>]) -> bool {
    let reaching = commands.iter().filter(|words| reaches(words)).flatten();
    let bare: Vec<&str> = reaching.filter_map(|word| bare_host(word)).collect();
    let mut hosts = text.split("://").skip(1).map(host).chain(bare).peekable();
    hosts.peek().is_none() || hosts.any(|host| !is_near(host))
}

/// Whether a program that takes addresses is among `words`.
fn reaches(words: &[String]) -> bool {
    let name = |word: &String| word.rsplit('/').next().map(str::to_owned);
    let mut names = words.iter().filter_map(name);
    names.any(|name| REACHING.contains(&name.as_str()))
}

/// The host a word names without a scheme before it. A file's name may read
/// as one, and is then taken for one.
fn bare_host(word: &str) -> Option<&str> {
    let scheme = word
        .split("://")
        .next()
        .filter(|scheme| scheme.len() < word.len());
    if scheme.is_some_and(|scheme| scheme.chars().all(|c| c.is_ascii_alphanumeric())) {
        return None;
    }
    let host = host(word);
    let is_host = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || ".-".contains(c));
    let ends_so = host.rsplit_once('.').is_some_and(|(before, end)| {
        !before.is_empty() && (end.len() > 1 || host.parse::<Ipv4Addr>().is_ok())
    });
    let is_flag = host.starts_with(['-', '.']);
    (is_host && !is_flag && (ends_so || is_near(host))).then_some(host)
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
