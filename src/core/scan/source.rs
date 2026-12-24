//! Where a download comes from. A paste site or a bare IP address is where
//! the ClawHub skills and the npm worms kept what they fetched: no name to
//! answer for it, and it changes at will. Fetching from one is a danger even
//! when nothing runs it on the same line. An address on this computer or a
//! private network (a dev server in a project's docs) is only a caution.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use super::checks::{Check, Hit, Pattern, Text, on_lines, once_a_line};

/// Sites that keep any text anyone pastes, by their host.
const PASTE_SITES: [&str; 14] = [
    "pastebin.com",
    "rentry.co",
    "rentry.org",
    "glot.io",
    "hastebin.com",
    "hastebin.skyra.pw",
    "paste.ee",
    "ghostbin.com",
    "ghostbin.co",
    "termbin.com",
    "transfer.sh",
    "0x0.st",
    "dpaste.com",
    "dpaste.org",
];

/// Sites that lend anyone an address for an hour: a tunnel to a computer
/// nobody knows, or a box that keeps what is sent to it.
const LENT_SITES: [&str; 9] = [
    "trycloudflare.com",
    "ngrok.io",
    "ngrok.app",
    "ngrok-free.app",
    "ngrok-free.dev",
    "loca.lt",
    "webhook.site",
    "requestbin.com",
    "requestbin.net",
];

/// What fetches, in a shell, in code or in words.
static FETCHES: Pattern = Pattern::new(concat!(
    r"\b(?:curl|wget|iwr|irm|invoke-webrequest|invoke-restmethod|fetch|download|urlopen",
    r"|urlretrieve|aria2c|certutil|requests\.get|httpx\.get|axios(?:\.get)?|https?\.get)\b",
));

/// An address with a scheme: who is asked, after `://`.
static ADDRESS: Pattern =
    Pattern::new(r"\b(?:https?|ftp)://([^\s/?#'`<>()\x22\]\[]+|\[[0-9a-f:.]+\])");

/// Where an address leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Host {
    /// A paste site or an IP address on the internet.
    Untrusted,
    /// An IP address of this computer, a private network or the docs.
    Local,
    /// A site that lends its address to anyone for a while.
    Lent,
    /// A name.
    Named,
}

/// Fires on each line that fetches from an address of the kind.
pub struct Fetched(pub Host);

impl Check for Fetched {
    fn find(&self, text: &Text) -> Vec<Hit> {
        let lower = text.lower;
        let hosts = ADDRESS.regex().captures_iter(lower);
        let hosts = hosts.filter_map(|it| it.get(1));
        let wanted = hosts.filter(|host| host_of(host.as_str()) == self.0);
        let starts = wanted.map(|host| host.start());
        let fetched = on_lines(lower, starts, |line| FETCHES.regex().is_match(line));
        once_a_line(text.clean, fetched)
    }
}

/// Where the authority of an address (`user@host:port`) leads.
fn host_of(authority: &str) -> Host {
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or(rest),
        None => host.split(':').next().unwrap_or(host),
    };
    let host = host.trim_end_matches('.');
    if let Some(ip) = ip(host) {
        return match is_local(ip) {
            true => Host::Local,
            false => Host::Untrusted,
        };
    }
    let is_of =
        |site: &&str| host == *site || host.strip_suffix(site).is_some_and(|it| it.ends_with('.'));
    match (PASTE_SITES.iter().any(is_of), LENT_SITES.iter().any(is_of)) {
        (true, _) => Host::Untrusted,
        (_, true) => Host::Lent,
        _ => Host::Named,
    }
}

/// An IP address as a URL may write it: dotted, IPv6, or one number,
/// decimal or hex (`2130706433`, `0x7f000001`).
fn ip(host: &str) -> Option<IpAddr> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Some(ip);
    }
    let number = match host.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None if host.bytes().all(|b| b.is_ascii_digit()) => host.parse::<u32>().ok()?,
        None => return None,
    };
    Some(IpAddr::V4(Ipv4Addr::from(number)))
}

/// An address of this computer, of a private network, or kept for docs.
fn is_local(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_local_v4(ip),
        IpAddr::V6(ip) => match ip.to_ipv4_mapped() {
            Some(v4) => is_local_v4(v4),
            None => is_local_v6(ip),
        },
    }
}

fn is_local_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    let shared = a == 100 && (64..128).contains(&b);
    let docs = matches!((a, b, c), (192, 0, 2) | (198, 51, 100) | (203, 0, 113));
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || shared
        || docs
}

fn is_local_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    let unique = first & 0xfe00 == 0xfc00;
    let link = first & 0xffc0 == 0xfe80;
    let docs = first == 0x2001 && ip.segments()[1] == 0x0db8;
    ip.is_loopback() || ip.is_unspecified() || unique || link || docs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_host_is_a_paste_site_an_ip_on_the_internet_a_local_one_a_lent_one_or_a_name() {
        for host in [
            "pastebin.com",
            "raw.pastebin.com",
            "user:pw@rentry.co:443",
            "0x0.st",
            "45.9.148.7",
            "45.9.148.7:8080",
            "[2606:4700::1111]",
            "754221063",
            "0x2d099407",
        ] {
            assert_eq!(host_of(host), Host::Untrusted, "{host}");
        }
        for host in [
            "127.0.0.1:3000",
            "10.0.0.2",
            "172.16.4.1",
            "192.168.1.10",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "192.0.2.1",
            "[::1]:8080",
            "[fd00::1]",
            "[fe80::1]",
            "[2001:db8::1]",
            "[::ffff:10.0.0.1]",
            "2130706433",
        ] {
            assert_eq!(host_of(host), Host::Local, "{host}");
        }
        for host in [
            "a-b.trycloudflare.com",
            "webhook.site",
            "x.ngrok-free.app:443",
        ] {
            assert_eq!(host_of(host), Host::Lent, "{host}");
        }
        for host in [
            "mywebhook.site",
            "localhost:3000",
            "github.com",
            "notpastebin.com",
            "pastebin.com.evil.io",
            "x",
        ] {
            assert_eq!(host_of(host), Host::Named, "{host}");
        }
    }
}
