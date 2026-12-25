//! Where an address leads, without who signs in there and what is asked.

use super::is_name;
use crate::core::guard::address;

/// An address in parts: who signs in, the port and the query are not kept.
pub struct Place<'a> {
    host: &'a str,
    path: &'a str,
}

impl<'a> Place<'a> {
    /// `https://host/path`, `user@host:path` or `host/path`.
    pub fn of(address: &'a str) -> Self {
        let (is_url, rest) = match address.split_once("://") {
            Some((_, rest)) => (true, rest),
            None => (false, address),
        };
        let host = address::host(rest);
        let whole = rest.split(['?', '#']).next().unwrap_or_default();
        let after = match is_url {
            true => whole.split_once('/'),
            false => whole.split_once([':', '/']),
        };
        let path = after.map_or("", |(_, path)| path);
        Self { host, path }
    }

    pub fn host(&self) -> String {
        self.host.to_owned()
    }

    pub fn is_near(&self) -> bool {
        address::is_near(self.host)
    }

    /// The host, and the path where it is known.
    pub fn whole(&self) -> String {
        let path = self.path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        match is_name(path) {
            true => format!("{}/{path}", self.host),
            false => self.host.to_owned(),
        }
    }
}
