//! What envai says of the working copies. Names and texts in one are its
//! agent's, so none is printed as it is.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::Error;

use super::ago;
use super::autorun::runs;
use crate::core::copies::base::Change;
use crate::core::copies::making::Tidied;
use crate::core::copies::marks::{Mark, mark_of};
use crate::core::copies::take::{Verdict, Why};
use crate::core::copies::{Changes, Copy, Left, Listed};
use crate::core::fsutil::tilde;
use crate::core::scan::escaped;
use crate::core::utc;

/// How many names are written out of a list that is only a hint.
const NAMED: usize = 5;

fn shown(path: &Path) -> String {
    escaped(&path.to_string_lossy())
}

fn files(count: usize) -> String {
    match count {
        1 => "1 file".into(),
        count => format!("{count} files"),
    }
}

/// The first few of `paths`, and how many more.
fn some(paths: &[PathBuf]) -> String {
    let names: Vec<_> = paths.iter().take(NAMED).map(|path| shown(path)).collect();
    let more = match paths.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    format!("{}{more}", names.join(", "))
}

pub fn made(copy: &Copy, left: &Left, home: &Path) -> String {
    let mut said = format!(
        "envai: the copy {} is in {}. Files git ignores are not in it, so it may need an install \
         or a build of its own.",
        copy.name,
        shown(Path::new(&tilde(&copy.work, home)))
    );
    if !left.repositories.is_empty() {
        let names = some(&left.repositories);
        said += &format!("\nenvai: repositories inside the project are not in it: {names}");
    }
    said
}

/// What earlier starts left, before a new copy is made; none where nothing.
pub fn tidied(tidied: &Tidied, home: &Path) -> Option<String> {
    let removed = tidied.removed.iter().map(|name| {
        format!("envai: removed the copy {name}, which an earlier start left half made")
    });
    let stuck = tidied.stuck.iter().map(|(name, error)| {
        let why = escaped(&format!("{error:#}"));
        format!("envai: the copy {name} was left half made and could not be removed: {why}")
    });
    let strays = tidied.strays.iter();
    let strays = strays.map(|dir| format!("envai: {}", stray(dir, home)));
    let lines: Vec<String> = removed.chain(stuck).chain(strays).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

pub fn opened(what: &str) -> String {
    format!(
        "envai: the project's or the profile's settings open more: {}",
        escaped(what)
    )
}

/// Before the agent of a sealed copy starts.
pub fn sealed() -> &'static str {
    "envai: the copy is sealed: Claude and its commands change files only in the copy and cannot \
     open those of your project; its MCP servers and hooks are off."
}

/// Once its agent ended.
pub fn after(copy: &Copy, changes: &Changes) -> String {
    let name = &copy.name;
    match changes.list.len() {
        0 => format!(
            "envai: nothing changed in the copy {name}. Go on: envai copy open {name}. \
             Drop it: envai copy drop {name}"
        ),
        count => format!(
            "envai: {} changed in the copy {name}. Nothing of it is in your project yet.\n  \
             Look:  envai copy diff {name}\n  \
             Take:  envai copy take {name}\n  \
             Go on: envai copy open {name}\n  \
             Drop:  envai copy drop {name}",
            files(count)
        ),
    }
}

pub fn list(listed: &Listed, home: &Path, now: SystemTime) -> String {
    let Listed {
        copies,
        unread,
        strays,
    } = listed;
    if copies.is_empty() && unread.is_empty() && strays.is_empty() {
        return "There are no copies. Make one in a project with envai copy start".into();
    }
    let line = |copy: &Copy| {
        let about = &copy.about;
        let made = utc::parse(&about.made).map_or(String::new(), |made| {
            format!(", made {}", ago::since(made, now))
        });
        let gone = match copy.is_there() {
            true => "",
            false => ", its folder is gone",
        };
        let sealed = match about.sealed {
            true => ", sealed",
            false => "",
        };
        format!(
            "{}  of {}  {} as {}{sealed}{made}{gone}",
            copy.name,
            shown(Path::new(&tilde(&about.project, home))),
            about.agent.agent().title(),
            escaped(&about.profile)
        )
    };
    let spoilt = |(name, error): &(String, Error)| {
        format!("{}  {}", escaped(name), escaped(&format!("{error:#}")))
    };
    let lines = copies.iter().map(line).chain(unread.iter().map(spoilt));
    let lines = lines.chain(strays.iter().map(|dir| stray(dir, home)));
    lines.collect::<Vec<_>>().join("\n")
}

fn stray(dir: &Path, home: &Path) -> String {
    format!(
        "{} is no copy envai knows of. If you do not need it, delete it yourself",
        shown(Path::new(&tilde(dir, home)))
    )
}

/// Every change, what is special about it, and what keeps it from the project.
pub fn changes(rows: &[(&Change, Verdict)], all: &Changes) -> String {
    let mut lines: Vec<String> = rows
        .iter()
        .map(|(one, verdict)| row(one, *verdict))
        .collect();
    if lines.is_empty() {
        lines.push("Nothing changed in the copy".into());
    }
    let aside = [
        ("as git ignores them", &all.ignored),
        ("as they are repositories of their own", &all.repositories),
    ];
    for (why, paths) in aside.into_iter().filter(|(_, paths)| !paths.is_empty()) {
        lines.push(format!("Not listed and not taken, {why}: {}", some(paths)));
    }
    lines.join("\n")
}

fn row(change: &Change, verdict: Verdict) -> String {
    let is = match (&change.before, &change.after) {
        (None, _) => "new    ",
        (_, None) => "deleted",
        _ => "changed",
    };
    let mut notes = Vec::new();
    match mark_of(&change.path) {
        Some(Mark::Runs(role)) => notes.push(format!("runs by itself: {}", runs(role))),
        Some(Mark::Obeyed) => notes.push("an agent or an editor starts from it".into()),
        None => {}
    }
    notes.extend(standing(verdict).map(str::to_owned));
    let notes = match notes.is_empty() {
        true => String::new(),
        false => format!("  ({})", notes.join("; ")),
    };
    format!("{is}  {}{notes}", shown(&change.path))
}

fn standing(verdict: Verdict) -> Option<&'static str> {
    match verdict {
        Verdict::Ready => None,
        Verdict::There => Some("your project has it already"),
        Verdict::Differs => Some("changed in your project too"),
        Verdict::Refused(Why::Repository) => Some("a repository of its own, not taken"),
        Verdict::Refused(Why::LinkOut) => {
            Some("a link out of the project or through another link, not taken")
        }
        Verdict::Refused(Why::Outside) => Some("not a file of the project, not taken"),
    }
}

/// Why the changes cannot be taken as they were named, and what can be done.
pub fn untakeable(rows: &[(&Change, Verdict)]) -> Option<String> {
    let of = |is: fn(Verdict) -> bool| -> Vec<PathBuf> {
        let held = rows.iter().filter(|(_, verdict)| is(*verdict));
        held.map(|(change, _)| change.path.clone()).collect()
    };
    let differs = of(|verdict| verdict == Verdict::Differs);
    let refused = of(|verdict| matches!(verdict, Verdict::Refused(_)));
    let mut why = Vec::new();
    if !differs.is_empty() {
        why.push(format!(
            "Changed in your project too since the copy: {}.",
            some(&differs)
        ));
    }
    if !refused.is_empty() {
        why.push(format!("envai does not take: {}.", some(&refused)));
    }
    (!why.is_empty()).then(|| {
        why.push("Name the files to take with --only, and bring these over by hand.".into());
        why.join(" ")
    })
}

/// The text of a change with nothing in it that hides: only its lines and
/// tabs are kept.
pub fn diff(text: &str) -> String {
    let line = |line: &str| line.split('\t').map(escaped).collect::<Vec<_>>().join("\t");
    text.lines().map(line).collect::<Vec<_>>().join("\n")
}

pub fn unseen(copy: &Copy) -> String {
    format!(
        "You have not looked at this in full as it is now: envai copy diff {}",
        copy.name
    )
}

pub fn question(copy: &Copy, count: usize, home: &Path) -> String {
    let project = shown(Path::new(&tilde(&copy.about.project, home)));
    format!("Take {} into {project}?", files(count))
}

pub fn taken(copy: &Copy, count: usize, home: &Path) -> String {
    format!(
        "✓ {} taken into {}. Nothing was committed. The copy is still there: envai copy drop {}",
        files(count),
        shown(Path::new(&tilde(&copy.about.project, home))),
        copy.name
    )
}

/// `untaken` where it could be told.
pub fn drop_question(copy: &Copy, untaken: Option<usize>) -> String {
    let name = &copy.name;
    match untaken {
        Some(0) => format!("Move the copy {name} to the Trash?"),
        Some(count) => format!(
            "Move the copy {name} to the Trash, with {} changed in it and not taken?",
            files(count)
        ),
        None => format!("Move the copy {name} to the Trash? What changed in it cannot be told"),
    }
}

pub fn dropped(name: &str, moved: Option<&Path>, home: &Path) -> String {
    match moved {
        Some(to) => format!(
            "The copy {name} is in the Trash: {}",
            shown(Path::new(&tilde(to, home)))
        ),
        None => format!("The copy {name} is forgotten; its folder was already gone"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_earlier_starts_left_is_told_line_by_line_or_not_at_all() {
        let home = Path::new("/h");
        assert_eq!(tidied(&Tidied::default(), home), None);
        let left = Tidied {
            removed: vec!["app".into()],
            stuck: vec![("web".into(), Error::msg("no \u{1b}[1m way"))],
            strays: vec!["/h/copies/mine".into()],
        };
        let told = tidied(&left, home).unwrap();
        let lines: Vec<&str> = told.lines().collect();
        assert_eq!(lines.len(), 3, "{told}");
        assert!(lines[0].contains("removed the copy app"));
        assert!(lines[1].contains("the copy web was left half made") && lines[1].contains("way"));
        assert!(!told.contains('\u{1b}'), "escaped");
        assert!(lines[2].contains("~/copies/mine is no copy envai knows of"));
    }
}
