//! The quarantine as it is drawn: the watch's state and last run, one row
//! for each thing moved, what was found in the selected one, and the
//! question being asked over it. Everything read from a file is escaped
//! before it is shown.

use std::ops::Range;
use std::path::Path;
use std::time::SystemTime;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::footer::{Pair, hints};
use super::paint::Paint;
use super::panel::pointer;
use super::quarantine::{Ask, Item, Quarantine, Shelf, Watching};
use super::scroll::Scroll;
use super::sheet::Sheet;
use super::skin::Look;
use crate::core::fsutil::tilde;
use crate::core::local_time;
use crate::core::profile::Profile;
use crate::core::scan::{escaped, shown};
use crate::core::watch::quarantine::Manifest;
use crate::ui::ago::since;
use crate::ui::watch as said;

/// As wide as a row with its path usually is, where the screen allows.
const WIDTH: u16 = 110;
/// The question over the list.
const QUESTION_WIDTH: u16 = 72;
/// Of the screen's height, one part in so many is for the rows.
const ROWS: usize = 4;
/// Where the watch is turned on and off.
const SWITCH: &str = "   turn it on or off in the settings: ,";
const EMPTY: &str = "Nothing in quarantine";
const ANSWERS: [Pair; 2] = [("y", "yes"), ("any other key", "no")];
const BETWEEN_ANSWERS: &str = " · ";
const GONE: &str = "It is no longer in the quarantine.";

/// What the quarantine is drawn with.
pub(super) struct Around<'a> {
    pub shelf: &'a Shelf,
    pub profiles: &'a [Profile],
    pub home: &'a Path,
    pub look: &'a Look,
    pub now: SystemTime,
}

impl Around<'_> {
    pub(super) fn draw(&self, open: &Quarantine, frame: &mut Frame, body: Rect) {
        let shelf = self.shelf;
        let mut lines = header(shelf, self.now, &self.look.paint);
        lines.push(Line::raw(""));
        lines.extend(
            said::left_lines(&shelf.left, self.home)
                .into_iter()
                .map(Line::raw),
        );
        match open.current(shelf) {
            None => lines.extend(empty(shelf.watch, &self.look.paint)),
            Some(selected) => {
                lines.extend(self.rows(&selected.id, usize::from(body.height) / ROWS));
                lines.push(Line::raw(""));
                // Before what was found, which can be long: the end of the
                // box is not in sight on a low screen.
                let back = said::restore_with(&selected.id);
                lines.push(Line::raw(format!("Put it back and trust it: r, or {back}")));
                lines.push(Line::raw("Found in it:").bold());
                lines.extend(findings(&selected.manifest, self.home, &self.look.paint));
                lines.extend(again(&selected.manifest, &self.look.paint));
                let from = said::provenance(&selected.manifest, self.home);
                lines.extend(
                    from.map(|from| {
                        Line::raw(format!("It was {from}")).fg(self.look.paint.label())
                    }),
                );
            }
        }
        let title = Line::from(" Quarantine ").bold();
        // Under a question the keys scroll the question.
        let behind = Scroll::default();
        let scroll = match open.asking {
            Some(_) => &behind,
            None => &open.scroll,
        };
        let sheet = Sheet {
            title,
            colour: self.look.paint.accent(),
            paint: &self.look.paint,
            width: WIDTH,
        };
        let area = sheet.draw(lines, scroll, frame, body);
        self.draw_alone(open, frame, area);
    }

    /// The open question by itself.
    pub(super) fn draw_alone(&self, open: &Quarantine, frame: &mut Frame, over: Rect) {
        if let Some(ask) = &open.asking {
            self.draw_question(ask, &open.scroll, frame, over);
        }
    }

    /// No more than `most` of the rows, the selected one among them, and how
    /// many there are beside them: what was found stands under them.
    fn rows(&self, selected: &str, most: usize) -> Vec<Line<'static>> {
        let items = &self.shelf.items;
        let at = items.iter().position(|item| item.id == selected);
        let sight = in_sight(at.unwrap_or(0), items.len(), most.max(1));
        let (above, below) = (sight.start, items.len() - sight.end);
        let rows = items[sight].iter();
        let mut lines: Vec<_> = rows.map(|it| self.row(it, it.id == selected)).collect();
        if above + below > 0 {
            let beside = format!("  {above} more above, {below} more below");
            lines.push(Line::raw(beside).fg(self.look.paint.label()));
        }
        lines
    }

    /// When, where it was, whose it was, and why.
    fn row(&self, item: &Item, selected: bool) -> Line<'static> {
        let manifest = &item.manifest;
        let mut spans = vec![
            // Of one style on every row, so a row keeps its cells when it is
            // no longer the selected one.
            pointer(selected, self.look)
                .fg(self.look.paint.accent())
                .bold(),
            escaped(&item.when).fg(self.look.paint.label()),
            "  ".into(),
            path(&manifest.original, self.home).into(),
        ];
        if let Some(whose) = self.whose(manifest.profile.as_deref(), &manifest.original) {
            spans.extend(["  ".into(), whose.fg(self.look.paint.label())]);
        }
        spans.extend([
            "  ".into(),
            escaped(&said::rules(manifest)).fg(self.look.paint.clay()),
        ]);
        let line = Line::from(spans);
        match selected {
            true => line.bold(),
            false => line,
        }
    }

    /// The profile it was read in and its agent: the one its note names,
    /// else (an older envai's note, or a profile envai does not keep) the
    /// one that holds it.
    fn whose(&self, read_in: Option<&Path>, original: &Path) -> Option<String> {
        let profiles = self.profiles.iter();
        let named = read_in.and_then(|read_in| profiles.clone().find(|p| p.home == read_in));
        let profile = named.or_else(|| {
            let mut profiles = profiles;
            profiles.find(|p| original.starts_with(&p.home))
        })?;
        Some(format!(
            "{} · {}",
            profile.name,
            profile.agent.agent().title()
        ))
    }

    fn draw_question(&self, ask: &Ask, scroll: &Scroll, frame: &mut Frame, over: Rect) {
        let shelf = self.shelf;
        let (title, lines, colour) = match ask {
            Ask::Restore(id, changed) => {
                let mut lines = match shelf.item(id) {
                    Some(item) => self.restore_lines(item),
                    None => vec![Line::raw(GONE)],
                };
                if changed.is_none() {
                    lines.push(Line::raw("Looking at its files…").fg(self.look.paint.label()));
                }
                (" Put it back? ", lines, self.look.paint.accent())
            }
            Ask::Again(_, changed) => {
                let lines = vec![
                    Line::raw(said::changed(changed)),
                    Line::raw(said::CHANGED_QUESTION),
                ];
                (
                    " Changed since it was moved ",
                    lines,
                    self.look.paint.clay(),
                )
            }
            Ask::Forget(id) => {
                let lines = match shelf.item(id) {
                    Some(item) => vec![
                        Line::raw(said::forget_question(&item.manifest.original, self.home)),
                        Line::raw(said::NO_UNDO).fg(self.look.paint.clay()).bold(),
                    ],
                    None => vec![Line::raw(GONE)],
                };
                (" Delete for good? ", lines, self.look.paint.clay())
            }
            Ask::On(first_run) => (
                " Turn the watch on? ",
                turning_on(first_run, &self.look.paint),
                self.look.paint.accent(),
            ),
            Ask::Off => {
                let lines = vec![Line::raw(said::OFF_QUESTION)];
                (" Turn the watch off? ", lines, self.look.paint.accent())
            }
        };
        let mut lines = lines;
        lines.push(Line::raw(""));
        lines.push(hints(&ANSWERS, BETWEEN_ANSWERS, self.look));
        let sheet = Sheet {
            title: Line::from(title).bold(),
            colour,
            paint: &self.look.paint,
            width: QUESTION_WIDTH,
        };
        sheet.draw(lines, scroll, frame, over);
    }

    fn restore_lines(&self, item: &Item) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::raw(said::restore_question(&item.manifest.original, self.home)),
            Line::raw(format!("It was moved at {} for:", escaped(&item.when))),
        ];
        lines.extend(findings(&item.manifest, self.home, &self.look.paint));
        lines.extend(again(&item.manifest, &self.look.paint));
        lines
    }
}

/// Which `most` of `count` rows are shown, the one `at` in their middle
/// where there are as many on both sides.
fn in_sight(at: usize, count: usize, most: usize) -> Range<usize> {
    let start = at.saturating_sub(most / 2).min(count.saturating_sub(most));
    start..count.min(start + most)
}

/// The watch, its last run, and how many there are.
fn header(shelf: &Shelf, now: SystemTime, paint: &Paint) -> Vec<Line<'static>> {
    let watch = match shelf.watch {
        Watching::On => "on".fg(paint.moss()),
        Watching::Off => "off".fg(paint.label()),
        Watching::Outside => "turned off outside envai".fg(paint.clay()),
    };
    let count = match shelf.items.len() {
        0 => "empty".to_owned(),
        n => format!("{n} in it"),
    };
    let mut lines = vec![Line::from(vec![
        "The watch is ".into(),
        watch.bold(),
        SWITCH.fg(paint.label()),
    ])];
    lines.extend(last_run(shelf.last.as_deref(), now, paint));
    lines.push(Line::from(vec![
        "The quarantine: ".fg(paint.label()),
        count.into(),
    ]));
    lines
}

/// How long ago the last run was and what came of it, what went wrong first;
/// under that, what its line in the log names. A line that is not of such a
/// run, as that of one that failed, is said as it stands.
fn last_run(line: Option<&str>, now: SystemTime, paint: &Paint) -> Vec<Line<'static>> {
    let mut said = Line::from("Last run: ".fg(paint.label()));
    let Some(line) = line else {
        said.push_span("none yet");
        return vec![said];
    };
    let run = local_time::led_by(line).filter(|(at, _)| *at <= now);
    let run = run.and_then(|(at, rest)| Some((at, said::read(rest)?)));
    let Some((at, run)) = run else {
        said.push_span(escaped(line));
        return vec![said];
    };
    said.push_span(format!("{} ago", since(at, now)));
    if run.failed > 0 {
        said.push_span(format!(" · could not move {}", run.failed).fg(paint.clay()));
    }
    if run.moved > 0 {
        said.push_span(format!(" · moved {}", run.moved));
    }
    if run.told > 0 {
        said.push_span(format!(" · told of {}", run.told));
    }
    if run.failed + run.moved + run.told == 0 {
        said.push_span(" · no changes");
    }
    match run.cautions {
        0 => {}
        1 => said.push_span(" · 1 caution".fg(paint.label())),
        many => said.push_span(format!(" · {many} cautions").fg(paint.label())),
    }
    let named = run
        .named
        .map(|named| Line::raw(escaped(named)).fg(paint.label()));
    std::iter::once(said).chain(named).collect()
}

fn empty(watch: Watching, paint: &Paint) -> Vec<Line<'static>> {
    let how = match watch {
        Watching::On => "The watch moves here what holds a danger, and tells you.",
        Watching::Off | Watching::Outside => "Nothing is moved here until the watch is on.",
    };
    vec![Line::raw(EMPTY).bold(), Line::raw(how).fg(paint.label())]
}

/// That it is not the first time, where it is not.
fn again(manifest: &Manifest, paint: &Paint) -> Option<Line<'static>> {
    let again = said::again(manifest)?;
    Some(Line::raw(format!("It is {again}.")).fg(paint.clay()))
}

/// Each finding: where in what was moved, what the rule says, and the text
/// it was found in.
fn findings(manifest: &Manifest, home: &Path, paint: &Paint) -> Vec<Line<'static>> {
    let lines = manifest.findings.iter().flat_map(|noted| {
        [
            Line::from(vec![
                "  ".into(),
                said::listed_place(manifest, noted, home).into(),
                "  ".into(),
                said::why(noted).fg(paint.clay()),
            ]),
            Line::raw(format!("    {}", shown(&noted.excerpt))).fg(paint.label()),
        ]
    });
    lines.collect()
}

fn turning_on(
    first_run: &Option<Result<super::FirstRun, String>>,
    paint: &Paint,
) -> Vec<Line<'static>> {
    match first_run {
        None => vec![Line::raw("Looking at what a first run would move…").fg(paint.label())],
        Some(Err(why)) => vec![
            Line::raw(format!(
                "Cannot tell what a first run would do: {}",
                escaped(why)
            ))
            .fg(paint.clay()),
            Line::raw("Nothing can be turned on until it can.").fg(paint.label()),
        ],
        Some(Ok(first_run)) => vec![
            Line::raw(format!(
                "A first run moves {} to the quarantine and tells of {}.",
                first_run.moves, first_run.told
            )),
            Line::raw("`envai watch on` in a terminal lists each one.").fg(paint.label()),
            Line::raw("Turn the watch on?"),
        ],
    }
}

fn path(path: &Path, home: &Path) -> String {
    escaped(&tilde(path, home))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_selected_row_is_always_in_sight_and_no_room_is_left_empty() {
        assert_eq!(in_sight(0, 0, 5), 0..0);
        assert_eq!(in_sight(2, 3, 5), 0..3, "all of them");
        assert_eq!(in_sight(0, 100, 5), 0..5);
        assert_eq!(in_sight(50, 100, 5), 48..53);
        assert_eq!(in_sight(99, 100, 5), 95..100);
        for at in 0..100 {
            let sight = in_sight(at, 100, 5);
            assert!(sight.contains(&at) && sight.len() == 5, "{at}: {sight:?}");
        }
    }
}
