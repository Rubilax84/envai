//! `gh` and `glab`: what is published or changed on GitHub and GitLab.

use super::given::{Alone, Given};
use super::place::Place;
use super::{Kind, Outward, is_name};
use crate::core::scan::Word;

/// A letter means another thing in each command, so all but one are taken to
/// have a value.
const ALONE: Alone = Alone {
    letters: "i",
    words: &[
        "admin",
        "approve",
        "auto",
        "clone",
        "clobber",
        "confirm",
        "delete-branch",
        "draft",
        "dry-run",
        "edit-last",
        "fill",
        "fill-first",
        "fill-verbose",
        "generate-notes",
        "help",
        "include",
        "internal",
        "latest",
        "merge",
        "paginate",
        "prerelease",
        "private",
        "public",
        "push",
        "rebase",
        "remove-source-branch",
        "request-changes",
        "silent",
        "slurp",
        "squash",
        "undo",
        "web",
        "yes",
    ],
};
/// What each command does, by the group it is in; those not here only read,
/// or change this computer.
const DOES: [(&[&str], &[&str], Kind); 11] = [
    (
        &["release", "gist", "snippet"],
        &["create", "upload"],
        Kind::Publish,
    ),
    (
        &["release", "gist", "snippet"],
        &["edit", "rename"],
        Kind::Change,
    ),
    (
        &["release", "gist", "snippet"],
        &["delete", "delete-asset"],
        Kind::Delete,
    ),
    (
        &["repo", "project"],
        &[
            "create",
            "edit",
            "update",
            "fork",
            "rename",
            "archive",
            "unarchive",
            "transfer",
        ],
        Kind::Change,
    ),
    (
        &["repo", "project", "issue", "mr", "label", "run"],
        &["delete"],
        Kind::Delete,
    ),
    (
        &["pr", "mr"],
        &[
            "create",
            "comment",
            "note",
            "merge",
            "close",
            "reopen",
            "edit",
            "update",
            "review",
            "approve",
            "revoke",
            "ready",
            "lock",
            "unlock",
            "revert",
            "update-branch",
            "rebase",
        ],
        Kind::Change,
    ),
    (
        &["issue"],
        &[
            "create", "comment", "note", "close", "reopen", "edit", "update", "lock", "unlock",
            "pin", "unpin", "transfer",
        ],
        Kind::Change,
    ),
    (&["label"], &["create", "edit", "clone"], Kind::Change),
    (
        &["workflow", "run", "ci", "pipeline"],
        &[
            "run", "enable", "disable", "rerun", "cancel", "retry", "trigger",
        ],
        Kind::Change,
    ),
    (&["secret", "variable"], &["set", "update"], Kind::Change),
    (&["secret", "variable"], &["delete", "remove"], Kind::Delete),
];
/// What `api` is given to send.
const FIELDS: [&str; 4] = ["f", "F", "field", "raw-field"];

pub fn of(given: &[Word]) -> Option<Outward> {
    let given = Given::of(given, &ALONE);
    // `--web` only opens a page, for a person to go on with.
    if given.has(&["help", "dry-run", "web"]) {
        return None;
    }
    let (group, command) = (*given.rest.first()?, *given.rest.get(1)?);
    let (kind, there) = match group {
        "api" => (by_api(&given, command)?, repository_of_api(command)),
        _ => (by_command(&given, group, command)?, named(&given, group)),
    };
    let to = given.value(&["R", "repo"]).and_then(repository).or(there);
    Some(Outward::new(kind, to))
}

fn by_command(given: &Given, group: &str, command: &str) -> Option<Kind> {
    let does = |(groups, commands, _): &&(&[&str], &[&str], _)| {
        groups.contains(&group) && commands.contains(&command)
    };
    let (.., kind) = DOES.iter().find(does)?;
    let is_shown = matches!(group, "repo" | "project")
        && (given.has(&["public"])
            || given
                .value(&["visibility"])
                .is_some_and(|who| who.eq_ignore_ascii_case("public")));
    Some(if is_shown { Kind::MakePublic } else { *kind })
}

fn by_api(given: &Given, path: &str) -> Option<Kind> {
    let has_fields = given.has(&FIELDS) || given.has(&["input"]);
    let method = given.value(&["X", "method"]).unwrap_or(match has_fields {
        true => "POST",
        false => "GET",
    });
    if path == "graphql" {
        // Always a POST, and mostly a question.
        let words = |text: &'_ str| {
            text.split(|c: char| !c.is_alphanumeric())
                .any(|word| word == "mutation")
        };
        return given.values(&FIELDS).any(words).then_some(Kind::Change);
    }
    let shows = |field: &str| matches!(field, "private=false" | "visibility=public");
    match method.to_ascii_uppercase().as_str() {
        "GET" | "HEAD" => None,
        "DELETE" => Some(Kind::Delete),
        "PATCH" if given.values(&FIELDS).any(shows) => Some(Kind::MakePublic),
        _ => Some(Kind::Change),
    }
}

/// The repository a command names by itself: for `repo` as it is, for the
/// rest only by an address, since a branch may be named alike.
fn named(given: &Given, group: &str) -> Option<String> {
    let named = given.rest.get(2)?;
    let is_plain = matches!(group, "repo" | "project");
    (is_plain || named.contains("://"))
        .then(|| repository(named))
        .flatten()
}

/// `owner/repo` of itself, of `host/owner/repo` or of an address there.
fn repository(text: &str) -> Option<String> {
    let whole = match text.contains("://") {
        true => Place::of(text).whole(),
        false => text.to_owned(),
    };
    let parts: Vec<&str> = whole.split('/').collect();
    match parts[..] {
        [owner, repo] if !text.contains("://") => pair(owner, repo),
        [host, owner, repo, ..] if host.contains('.') => pair(owner, repo),
        _ => None,
    }
}

fn repository_of_api(path: &str) -> Option<String> {
    let path = path.split('?').next()?.trim_start_matches('/');
    if let Some(project) = path.strip_prefix("projects/") {
        // GitLab's are one part of the path; one told by its number is not
        // known by name.
        let whole = project.split('/').next()?.replace("%2f", "%2F");
        let (owner, repo) = whole.split_once("%2F")?;
        return pair(owner, repo);
    }
    let mut parts = path.strip_prefix("repos/")?.split('/');
    pair(parts.next()?, parts.next()?)
}

fn pair(owner: &str, repo: &str) -> Option<String> {
    let fits = |part: &str| is_name(part) && !part.contains(['@', '#', ':', '+']);
    (fits(owner) && fits(repo)).then(|| format!("{owner}/{repo}"))
}
