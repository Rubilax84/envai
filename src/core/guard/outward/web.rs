//! What is sent to an address: `curl` and `wget` with something to send, and
//! files copied to another computer. Of an address only its host is kept.

use super::given::{Alone, Given};
use super::place::Place;
use super::{Kind, Outward};
use crate::core::scan::Word;

const CURL: Alone = Alone {
    letters: "0123456aBfgGiIjJklLMnNOpqRsSvVZ#:",
    words: &[
        "anyauth",
        "basic",
        "compressed",
        "create-dirs",
        "digest",
        "disable",
        "fail",
        "fail-early",
        "fail-with-body",
        "get",
        "globoff",
        "head",
        "http1.0",
        "http1.1",
        "http2",
        "http3",
        "include",
        "insecure",
        "ipv4",
        "ipv6",
        "junk-session-cookies",
        "location",
        "location-trusted",
        "negotiate",
        "next",
        "ntlm",
        "parallel",
        "path-as-is",
        "post301",
        "post302",
        "post303",
        "progress-bar",
        "raw",
        "remote-header-name",
        "remote-name",
        "remote-time",
        "retry-all-errors",
        "retry-connrefused",
        "show-error",
        "show-headers",
        "silent",
        "ssl-reqd",
        "tcp-nodelay",
        "tlsv1",
        "tlsv1.2",
        "tlsv1.3",
        "trace-time",
        "verbose",
    ],
};
const WGET: Alone = Alone {
    letters: "bcdEFhHkKLmnNpqrSvVx",
    words: &[
        "content-on-error",
        "continue",
        "debug",
        "https-only",
        "quiet",
        "recursive",
        "server-response",
        "show-progress",
        "spider",
        "timestamping",
        "trust-server-names",
        "verbose",
    ],
};
const SCP: Alone = Alone {
    letters: "346ABCOpqRrsTv",
    words: &[],
};
const RSYNC: Alone = Alone {
    letters: "avzrltpgoDnuchHAXSxWPqiCRmyKLkOJsF0468dbIEN",
    words: &[
        "append",
        "append-verify",
        "archive",
        "checksum",
        "compress",
        "copy-links",
        "delete",
        "delete-after",
        "delete-before",
        "delete-delay",
        "delete-during",
        "delete-excluded",
        "dry-run",
        "existing",
        "force",
        "human-readable",
        "ignore-errors",
        "ignore-existing",
        "inplace",
        "itemize-changes",
        "links",
        "list-only",
        "mkpath",
        "omit-dir-times",
        "partial",
        "perms",
        "progress",
        "protect-args",
        "prune-empty-dirs",
        "quiet",
        "recursive",
        "relative",
        "remove-source-files",
        "size-only",
        "sparse",
        "stats",
        "times",
        "update",
        "verbose",
        "whole-file",
    ],
};
const CURL_BODY: [&str; 10] = [
    "d",
    "data",
    "data-ascii",
    "data-binary",
    "data-raw",
    "data-urlencode",
    "json",
    "F",
    "form",
    "form-string",
];
/// Methods that only ask for something.
const ASKING: [&str; 4] = ["GET", "HEAD", "OPTIONS", "TRACE"];

pub fn of_curl(given: &[Word]) -> Vec<Outward> {
    let given = Given::of(given, &CURL);
    // With `-G` what would be sent is asked for in the address.
    let is_asked = given.has(&["get", "G"]);
    let sends = given.has(&["T", "upload-file"])
        || given.has(&CURL_BODY) && !is_asked
        || given.value(&["X", "request"]).is_some_and(writes);
    if !sends || given.has(&["unix-socket", "abstract-unix-socket"]) {
        return Vec::new();
    }
    let named = given.values(&["url"]);
    sent(named.chain(given.rest.iter().copied()))
}

pub fn of_wget(given: &[Word]) -> Vec<Outward> {
    let given = Given::of(given, &WGET);
    let body = ["post-data", "post-file", "body-data", "body-file"];
    let sends = given.has(&body) || given.value(&["method"]).is_some_and(writes);
    match sends {
        true => sent(given.rest.iter().copied()),
        false => Vec::new(),
    }
}

/// `scp` and `rsync`: the last they are given is where the files go.
pub fn of_copy(program: &str, given: &[Word]) -> Option<Outward> {
    let given = match program {
        "scp" => Given::of(given, &SCP),
        _ => Given::of(given, &RSYNC),
    };
    let is_dry = program == "rsync" && given.has(&["n", "dry-run", "list-only"]);
    let to = given.rest.last().filter(|_| given.rest.len() > 1)?;
    // A colon past a slash is part of a file's name.
    let is_far = to
        .find(':')
        .is_some_and(|at| !to[..at].contains('/') && at > 0);
    let place = Place::of(to);
    (is_far && !is_dry && !place.is_near()).then(|| Outward::new(Kind::Send, Some(place.host())))
}

fn writes(method: &str) -> bool {
    !ASKING.contains(&method.to_ascii_uppercase().as_str())
}

/// To each address that is not of this computer or its network; to nobody
/// known where none is told.
fn sent<'a>(addresses: impl Iterator<Item = &'a str>) -> Vec<Outward> {
    let mut addresses = addresses.peekable();
    if addresses.peek().is_none() {
        return vec![Outward::new(Kind::Send, None)];
    }
    let far = addresses
        .filter(|address| !address.starts_with("file:"))
        .map(|address| (address, Place::of(address)))
        .filter(|(_, place)| !place.is_near());
    let told = far.map(|(address, place)| {
        // A bare word may be a piece of what is sent, left out of its quotes.
        let is_address = address.contains("://") || place.host().contains('.');
        Outward::new(Kind::Send, is_address.then(|| place.host()))
    });
    told.collect()
}
