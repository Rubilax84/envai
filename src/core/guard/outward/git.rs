//! `git push`: where to, and whether it writes over or takes away what is
//! there.

use super::given::{Alone, Given};
use super::place::Place;
use super::{Kind, Outward, is_name};
use crate::core::scan::Word;

const ALONE: Alone = Alone {
    letters: "vqnfudpP46",
    words: &[
        "all",
        "atomic",
        "bare",
        "branches",
        "delete",
        "dry-run",
        "follow-tags",
        "force",
        "force-if-includes",
        "force-with-lease",
        "help",
        "ipv4",
        "ipv6",
        "mirror",
        "porcelain",
        "progress",
        "prune",
        "quiet",
        "set-upstream",
        "signed",
        "tags",
        "thin",
        "verbose",
        "verify",
    ],
};

/// One for each branch that is named, for each may be done something else.
pub fn of(given: &[Word]) -> Vec<Outward> {
    let given = Given::of(given, &ALONE);
    let Some(("push", named)) = given.rest.split_first().map(|(first, rest)| (*first, rest)) else {
        return Vec::new();
    };
    if given.has(&["dry-run", "n", "help"]) {
        return Vec::new();
    }
    let (remote, branches) = match named.split_first() {
        Some((remote, branches)) => (Some(*remote), branches),
        None => (given.value(&["repo"]), named),
    };
    let remote = match remote {
        Some(remote) if is_folder(remote) => return Vec::new(),
        Some(remote) if remote.contains(':') => match Place::of(remote) {
            place if place.is_near() => return Vec::new(),
            place => Some(place.whole()),
        },
        remote => remote.map(str::to_owned),
    };
    let remote = remote.filter(|remote| is_name(remote));
    let all = match () {
        _ if given.has(&["delete", "d", "prune"]) => Kind::Delete,
        // Makes the other side the same, whatever is there.
        _ if given.has(&["force", "f", "mirror"]) => Kind::ForcePush,
        _ if given.has(&["force-with-lease"]) => Kind::ForceWithLease,
        _ => Kind::Push,
    };
    if branches.is_empty() {
        return vec![Outward::new(all, remote)];
    }
    let each = branches.iter().map(|branch| {
        let (kind, branch) = match branch.split_at_checked(1) {
            Some((":", branch)) if !branch.is_empty() => (Kind::Delete, branch),
            Some(("+", branch)) => (all.min(Kind::ForcePush), branch),
            _ => (all, *branch),
        };
        let to = remote.as_ref().map(|remote| match there(branch) {
            Some(branch) => format!("{remote} {branch}"),
            None => remote.clone(),
        });
        Outward::new(kind, to)
    });
    each.collect()
}

/// The branch on the other side; none for one named only by where one stands.
fn there(branch: &str) -> Option<&str> {
    let there = branch.rsplit(':').next()?;
    let there = there.strip_prefix("refs/heads/").unwrap_or(there);
    (is_name(there) && !matches!(there, "HEAD" | "@")).then_some(there)
}

/// Whether what is pushed to lies on this computer.
fn is_folder(remote: &str) -> bool {
    remote.starts_with(['/', '.', '~']) || remote.starts_with("file:")
}
