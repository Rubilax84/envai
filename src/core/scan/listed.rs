//! What the rules find in a file of MCP servers: in what it starts and
//! connects to, and in all else that is written there.

use std::collections::HashSet;

use super::named::Bases;
use super::rules::{BROKEN_SERVERS, LOADER_ENV, Severity};
use super::servers::{self, Servers};
use super::walk::Taken;
use super::{Finding, HITS, checked, command_findings, read, shown, whole};
use crate::core::recall::mask::mask;

/// What the rules find in the file `taken`, which by one of its names holds
/// servers, read as those and as text; trusted by `sha256`.
pub fn found(taken: &Taken, bytes: &[u8], sha256: &str, bases: Option<&Bases>) -> Vec<Finding> {
    let mut found = match servers::read(taken.names(), bytes) {
        Ok(servers) => started(taken, &servers, sha256),
        Err(why) => {
            let sha256 = Some(sha256.to_owned());
            vec![whole(taken.path.clone(), &BROKEN_SERVERS, &why, sha256)]
        }
    };
    let more = written(taken, bytes, sha256, bases, &found);
    found.extend(more);
    found
}

/// What the rules find in `servers`, at no line: theirs are of what is
/// started, not of the file.
pub fn started(taken: &Taken, servers: &Servers, sha256: &str) -> Vec<Finding> {
    let mut found = checked(taken, servers.lines.as_bytes(), sha256, None);
    for found in &mut found {
        // Shown without the values of its env and headers.
        let line = found.line.checked_sub(1);
        if let Some(line) = line.and_then(|at| servers.shown.get(at)) {
            found.excerpt = shown(line);
        }
        found.line = 0;
    }
    let sha = || Some(sha256.to_owned());
    let loaders = servers.loaders.iter().take(HITS);
    found.extend(loaders.map(|set| whole(taken.path.clone(), &LOADER_ENV, set, sha())));
    let commands = servers.commands.iter().map(String::as_str);
    found.extend(command_findings(&taken.path, commands, sha256));
    found
}

fn of(found: &Finding) -> (&'static str, Severity) {
    (found.rule.id, found.rule.severity)
}

/// What the rules find in the text of the file, but for what was `told` of
/// its servers; shown with no value that may be a secret.
fn written(
    taken: &Taken,
    bytes: &[u8],
    sha256: &str,
    bases: Option<&Bases>,
    told: &[Finding],
) -> Vec<Finding> {
    let all = checked(taken, bytes, sha256, bases);
    if all.is_empty() {
        return all;
    }
    let untold = servers::untold(taken.names(), bytes);
    let mut found = checked(taken, untold.as_bytes(), sha256, bases);
    // What only stands in a value that was masked, where nothing as grave was
    // told of it by a server's line.
    let met: HashSet<_> = found.iter().chain(told).map(of).collect();
    let is_met = |it: &Finding| {
        let (id, severity) = of(it);
        met.contains(&(id, severity)) || met.contains(&(id, Severity::Danger))
    };
    let hidden = all.into_iter().filter(|it| !is_met(it));
    let text = servers::masked(&read::decoded(bytes));
    let hidden = hidden.map(|it| {
        let line = it.line.checked_sub(1).and_then(|at| text.lines().nth(at));
        let excerpt = shown(line.unwrap_or_default().trim());
        Finding { excerpt, ..it }
    });
    found.extend(hidden);
    for found in &mut found {
        found.excerpt = mask(&found.excerpt);
    }
    found
}
