//! Codeglance currently exposes its board as text. Interpret only active
//! claim rows, never history or free-form notes. No command uses board data.
//!
//! The asking sessions are the ones the agents' variables name
//! (`CLAUDE_CODE_SESSION_ID`, `CODEX_THREAD_ID`: the id an agent gives the
//! programs it starts; an agent run from another's shell has both); the
//! board writes the first eight characters of a session id after
//! `session`, so a claim is the asker's when any of the ids begins with
//! them. A shell outside any session has no `me` and every claim is
//! someone else's.
use super::coordination_repo::Repo;
use super::{app::App, codeglance};
use crate::core::{codeglance as board, recall::mask::mask, text::printable};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// One writer of a claim, as the board names it (`claude-code 111 · session
/// abc`). `session` is the head of the session id the board shows (eight
/// characters of it), when the writer's hook told one.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Owner {
    label: String,
    session: Option<String>,
}

impl Owner {
    /// Whether this writer is the session `id`. The board shows only the
    /// head of an id, so `id` must begin with it. A head can only hide a
    /// warning, never raise one, so no minimum length is asked of it.
    fn is(&self, id: &str) -> bool {
        self.session
            .as_deref()
            .is_some_and(|head| !head.is_empty() && id.starts_with(head))
    }
}

type Claims = BTreeMap<String, BTreeSet<Owner>>;

/// What the board says about the paths asked, apart by whose claim it is.
/// `me` are the sessions asking (`envai conflicts`: the ones running it; a
/// handoff: the one handed on), and a claim of its own is no overlap.
#[derive(Default)]
struct Found {
    /// Claimed by someone other than `me`, or by more than one owner when
    /// no path was asked.
    overlaps: Claims,
    /// Claimed by `me` alone.
    own: Claims,
}

fn file(path: &str) -> &str {
    path.split_once('#')
        .map_or(path, |(file, _)| file)
        .trim_start_matches("./")
}

fn claims(text: &str) -> Claims {
    let mut held = Claims::new();
    let mut rows = text.lines().skip_while(|line| *line != "Claimed:").skip(1);
    for row in rows.by_ref().map_while(|line| line.strip_prefix("- ")) {
        let mut fields = row.split(" · ");
        let (Some(files), Some(label)) = (fields.next(), fields.next()) else {
            continue;
        };
        let mut owner = Owner {
            label: label.to_owned(),
            session: None,
        };
        if let Some(session) = fields.next().and_then(|s| s.strip_prefix("session ")) {
            owner.label = format!("{label} · session {session}");
            owner.session = Some(session.to_owned());
        }
        for item in files.split(", ") {
            let path = file(item);
            if !path.is_empty() {
                held.entry(path.to_owned())
                    .or_default()
                    .insert(owner.clone());
            }
        }
    }
    held
}

/// The claims under `paths` (repository-relative; a claim is under a path
/// when it names it or lies inside it, by whole components: `src/a` is not
/// `src/ab.rs`), or with no path the files claimed by more than one owner.
fn found(text: &str, paths: &[String], me: &[String]) -> Found {
    let mut report = Found::default();
    for (path, owners) in claims(text) {
        if paths.is_empty() {
            if owners.len() > 1 {
                report.overlaps.insert(path, owners);
            }
            continue;
        }
        if !paths.iter().any(|p| Path::new(&path).starts_with(file(p))) {
            continue;
        }
        let others: BTreeSet<_> = owners
            .iter()
            .filter(|owner| !me.iter().any(|id| owner.is(id)))
            .cloned()
            .collect();
        match others.is_empty() {
            true => report.own.insert(path, owners),
            false => report.overlaps.insert(path, others),
        };
    }
    report
}

fn listed(claims: &Claims) -> impl Iterator<Item = String> + '_ {
    claims.iter().map(|(path, owners)| {
        let names: Vec<_> = owners.iter().map(|o| o.label.as_str()).collect();
        format!(
            "  {} · {}",
            printable(&mask(path)),
            printable(&mask(&names.join(", ")))
        )
    })
}

fn hint(repo: &Repo) -> String {
    format!(
        "For independent edits, run from the repository root in a new folder: git worktree add --detach {} HEAD",
        printable(&repo.parallel_folder())
    )
}

fn describe(found: &Found, repo: &Repo) -> String {
    let mut lines = Vec::new();
    if !found.overlaps.is_empty() {
        lines.push("Possible overlapping edits".to_owned());
        lines.extend(listed(&found.overlaps));
        lines.push(hint(repo));
    }
    if !found.own.is_empty() {
        lines.push("Claimed by this session".to_owned());
        lines.extend(listed(&found.own));
    }
    lines.join("\n")
}

/// The board with the overlaps of `changed` (paths as the session wrote
/// them) put above it. A claim of any session in `me` is not one.
pub fn annotated(text: String, repo: &Repo, changed: &[String], me: &[String]) -> String {
    let paths = repo_paths(repo, changed.iter().map(Path::new));
    let found = found(&text, &paths, me);
    if found.overlaps.is_empty() {
        text
    } else {
        format!(
            "{}\n{text}",
            describe(
                &Found {
                    own: Claims::new(),
                    ..found
                },
                repo
            )
        )
    }
}

fn repo_paths<'a>(repo: &Repo, typed: impl Iterator<Item = &'a Path>) -> Vec<String> {
    typed.filter_map(|path| repo.relative(path)).collect()
}

/// Codeglance cuts what it shows: a line past its length ends ` … N more`,
/// and an answer past its size ends with `… N more lines past B bytes`.
/// A note that merely holds an ellipsis is not a cut.
/// Whether the board may hide an active claim: the answer itself was cut
/// (which can drop the `Claimed:` rows), or one of those rows was. A cut
/// line of the history (`New:`) hides no claim and does not count.
fn truncated(text: &str) -> bool {
    let count_then = |tail: &str, end: &str| {
        tail.strip_suffix(end)
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let answer_cut = text.lines().any(|line| {
        line.strip_prefix("… ").is_some_and(|rest| {
            rest.split_once(" more lines past ")
                .is_some_and(|(n, _)| count_then(n, ""))
        })
    });
    let row_cut = text
        .lines()
        .skip_while(|line| *line != "Claimed:")
        .skip(1)
        .map_while(|line| line.strip_prefix("- "))
        .any(|row| {
            row.rsplit_once(" … ")
                .is_some_and(|(_, tail)| count_then(tail, " more"))
        });
    answer_cut || row_cut
}

pub fn run(app: &App, paths: &[PathBuf], json: bool) -> Result<()> {
    let program = codeglance::program(app).context("envai conflicts needs codeglance")?;
    let text = board::board(&program, &app.cwd)?;
    let repo = Repo::locate(&app.cwd);
    let asked = repo_paths(&repo, paths.iter().map(PathBuf::as_path));
    let found = found(&text, &asked, &app.sessions());
    let partial = truncated(&text);
    if json {
        let rows = |claims: &Claims| -> Vec<_> {
            claims.iter().map(|(path, owners)| serde_json::json!({
                "path": printable(&mask(path)),
                "owners": owners.iter().map(|o| printable(&mask(&o.label))).collect::<Vec<_>>()
            })).collect()
        };
        println!(
            "{}",
            serde_json::json!({
                "overlaps": rows(&found.overlaps), "own": rows(&found.own), "partial": partial,
                "suggestion": (!found.overlaps.is_empty()).then(|| hint(&repo))
            })
        );
    } else {
        if found.overlaps.is_empty() && found.own.is_empty() {
            println!("No overlap in the visible active claims.");
        } else {
            println!("{}", describe(&found, &repo));
        }
        if partial {
            println!("The board is truncated. Some claims may be missing.");
        }
    }
    Ok(())
}
