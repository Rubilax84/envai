//! The one notice of a run. A notice is cut where it is too long, so this
//! one is made to fit: what was moved or left and why stand first, and what
//! there is no room for is left out whole, never in the middle of a word.
//! Of what an author wrote it holds a name and a file, each made safe and
//! shortened by itself.

use std::path::Path;

use crate::core::watch::left_for::LeftFor;
use crate::core::watch::quarantine::Manifest;
use crate::core::watch::sweep::{Done, Survey};

use super::kept::place;
use super::names::Named;
use super::reasons::plain;

/// As much as `notify` shows.
const MOST: usize = 120;
/// How much of a name, and of a file, is shown where there is room; and
/// where there is less.
const NAMED: [usize; 3] = [28, 20, 14];

/// None where a run found nothing `new` (a unit left in place is told of
/// once, until what is found in it changes).
pub fn notice(
    survey: &Survey,
    done: &Done,
    home: &Path,
    new: impl Fn(&Path) -> bool,
) -> Option<String> {
    let held = survey.told.keys().map(|unit| (unit, survey.held.get(unit)));
    let failed = done.failed.iter().map(|(unit, why)| (unit, Some(why)));
    let mut left = held.chain(failed).filter(|(unit, _)| new(unit));
    if let Some(((_, first), more)) = done.moved.split_first() {
        return Some(moved(first, more.len(), left.count(), home));
    }
    let (first, why) = left.next()?;
    let why = LeftFor::of(why.map(String::as_str));
    Some(in_place(&Named::of(first, home), why, left.count()))
}

/// The first of `candidates` that is shown whole; the last is short enough
/// for any name.
fn fitted(candidates: impl IntoIterator<Item = String>) -> String {
    let mut last = String::new();
    for each in candidates {
        last = each;
        if last.chars().count() <= MOST {
            break;
        }
    }
    last
}

fn and_more(more: usize) -> String {
    match more {
        0 => String::new(),
        more => format!(" and {more} more"),
    }
}

fn moved(first: &Manifest, more: usize, left: usize, home: &Path) -> String {
    let name = Named::of(&first.original, home);
    let head = |most: usize| match first.repeats {
        0 => format!("quarantined {}{}", name.shown(most), and_more(more)),
        before => format!(
            "{} reinstalled unchanged, moved again ({} times){}",
            name.shown(most),
            before + 1,
            and_more(more)
        ),
    };
    let noted = first.first();
    let why = noted.map_or(String::new(), |it| format!(": {}", plain(&it.rule)));
    let found = |most: usize| {
        noted.map_or(String::new(), |it| {
            let place = place(first, it, most, home);
            format!(": {place} {}", plain(&it.rule))
        })
    };
    let shows = match (first.repeats, more, left) {
        (0, 0, 0) => "envai watch shows it and puts it back",
        (0, _, 0) => "envai watch shows them and puts them back",
        (0, ..) => "envai watch shows them all",
        _ => "to keep it: envai watch",
    };
    let left = match left {
        0 => String::new(),
        left => format!("; {left} left in place"),
    };
    let [most, less, least] = NAMED;
    fitted([
        format!("{}{}{left}; {shows}", head(most), found(most)),
        format!("{}{}{left}; envai watch", head(most), found(most)),
        format!("{}{}{left}; envai watch", head(less), found(less)),
        format!("{}{}{left}; envai watch", head(least), found(least)),
        format!("{}{why}{left}; envai watch", head(least)),
        format!("{}{left}; envai watch", head(least)),
    ])
}

/// Why it stays, and what to do about it where there is something to do.
fn in_place(name: &Named, why: LeftFor, more: usize) -> String {
    let more = and_more(more);
    let [most, _, least] = NAMED;
    if why == LeftFor::OnlyReadme {
        const WHY: &str = "only its README shows a dangerous command";
        let steps = [
            "; read it, then trust or delete it: envai watch",
            "; to trust or delete it: envai watch",
            "; envai watch",
        ];
        let said = |most: usize, step: &str| {
            format!("left {}{more} in place: {WHY}{step}", name.shown(most))
        };
        let short = said(least, steps[2]);
        return fitted(
            steps
                .map(|step| said(most, step))
                .into_iter()
                .chain([short]),
        );
    }
    let why = match why {
        LeftFor::Setup | LeftFor::OnlyReadme => "it is part of the agent's setup",
        LeftFor::Referenced => "a settings file uses it",
        LeftFor::Outside => "it lies outside the profile",
        LeftFor::Linked => "a folder above it is a link",
        LeftFor::Judged => "only the judge finds it so",
        LeftFor::Waits => "it changed, and is judged again next",
        LeftFor::Changed => "it changed, and cannot be read now",
        LeftFor::Failed => "it could not be moved",
    };
    let said = |most: usize, step: &str| {
        format!(
            "left {}{more} in place, dangerous: {why}; {step}",
            name.shown(most)
        )
    };
    fitted([
        said(most, "envai watch shows it"),
        said(most, "envai watch"),
        said(least, "envai watch"),
    ])
}

#[cfg(test)]
mod tests;
