//! The quarantine as it is drawn: the watch's state and last run, one row
//! for each thing moved, what was found in the selected one, and the
//! question being asked over it. Everything read from a file is escaped
//! before it is shown.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::footer::{Pair, hints};
use super::paint::Paint;
use super::panel::{centred, pointer};
use super::quarantine::{Ask, Item, Quarantine, Shelf, Watching};
use super::skin::Look;
use crate::core::fsutil::tilde;
use crate::core::profile::Profile;
use crate::core::scan::{escaped, shown};
use crate::core::watch::quarantine::Noted;
use crate::ui::watch as said;

/// As wide as a row with its path usually is, where the screen allows.
const WIDTH: u16 = 110;
/// The question over the list.
const QUESTION_WIDTH: u16 = 72;
/// The borders and the padding beside the text.
const AROUND: u16 = 4;
const BORDERS: u16 = 2;
/// Where the watch is turned on and off.
const SWITCH: &str = "   turn it on or off in the settings: esc, then ,";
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
}

impl Around<'_> {
    pub(super) fn draw(&self, open: &Quarantine, frame: &mut Frame, body: Rect) {
        let shelf = self.shelf;
        let mut lines = header(shelf, &self.look.paint);
        lines.push(Line::raw(""));
        lines.extend(
            said::left_lines(&shelf.left, self.home)
                .into_iter()
                .map(Line::raw),
        );
        match open.current(shelf) {
            None => lines.extend(empty(shelf.watch, &self.look.paint)),
            Some(selected) => {
                for item in &shelf.items {
                    lines.push(self.row(item, item.id == selected.id));
                }
                lines.push(Line::raw(""));
                lines.push(Line::raw("Found in it:").bold());
                lines.extend(findings(
                    &selected.manifest.findings,
                    self.home,
                    &self.look.paint,
                ));
                let from = said::provenance(&selected.manifest, self.home);
                lines.extend(
                    from.map(|from| {
                        Line::raw(format!("It was {from}")).fg(self.look.paint.label())
                    }),
                );
            }
        }
        let title = Line::from(" Quarantine ").bold();
        let area = boxed(
            frame,
            body,
            WIDTH,
            title,
            lines,
            self.look.paint.accent(),
            &self.look.paint,
        );
        self.draw_alone(open, frame, area);
    }

    /// The open question by itself.
    pub(super) fn draw_alone(&self, open: &Quarantine, frame: &mut Frame, over: Rect) {
        if let Some(ask) = &open.asking {
            self.draw_question(ask, frame, over);
        }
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

    fn draw_question(&self, ask: &Ask, frame: &mut Frame, over: Rect) {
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
        boxed(
            frame,
            over,
            QUESTION_WIDTH,
            Line::from(title).bold(),
            lines,
            colour,
            &self.look.paint,
        );
    }

    fn restore_lines(&self, item: &Item) -> Vec<Line<'static>> {
        let mut lines = vec![
            Line::raw(said::restore_question(&item.manifest.original, self.home)),
            Line::raw(format!("It was moved at {} for:", escaped(&item.when))),
        ];
        lines.extend(findings(
            &item.manifest.findings,
            self.home,
            &self.look.paint,
        ));
        lines
    }
}

/// The watch, its last run, and how many there are.
fn header(shelf: &Shelf, paint: &Paint) -> Vec<Line<'static>> {
    let watch = match shelf.watch {
        Watching::On => "on".fg(paint.moss()),
        Watching::Off => "off".fg(paint.label()),
        Watching::Outside => "turned off outside envai".fg(paint.clay()),
    };
    let last = shelf.last.as_deref().map_or("none yet".to_owned(), escaped);
    let count = match shelf.items.len() {
        0 => "empty".to_owned(),
        n => format!("{n} in it"),
    };
    vec![
        Line::from(vec![
            "The watch is ".into(),
            watch.bold(),
            SWITCH.fg(paint.label()),
        ]),
        Line::from(vec!["Last run: ".fg(paint.label()), last.into()]),
        Line::from(vec!["The quarantine: ".fg(paint.label()), count.into()]),
    ]
}

fn empty(watch: Watching, paint: &Paint) -> Vec<Line<'static>> {
    let how = match watch {
        Watching::On => "The watch moves here what holds a danger, and tells you.",
        Watching::Off | Watching::Outside => "Nothing is moved here until the watch is on.",
    };
    vec![Line::raw(EMPTY).bold(), Line::raw(how).fg(paint.label())]
}

/// Each finding: where, which rule, and the text it was found in.
fn findings(found: &[Noted], home: &Path, paint: &Paint) -> Vec<Line<'static>> {
    let place = |noted: &Noted| match noted.line {
        0 => path(&noted.file, home),
        n => format!("{}:{n}", path(&noted.file, home)),
    };
    let lines = found.iter().flat_map(|noted| {
        [
            Line::from(vec![
                "  ".into(),
                place(noted).into(),
                "  ".into(),
                escaped(&noted.rule).fg(paint.clay()),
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

/// `lines` in a box over `body`, as tall as they need; the box's place.
fn boxed(
    frame: &mut Frame,
    body: Rect,
    width: u16,
    title: Line<'static>,
    lines: Vec<Line<'static>>,
    colour: Color,
    paint: &Paint,
) -> Rect {
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(colour))
        .padding(Padding::horizontal(1))
        .title(title);
    let text = Paragraph::new(lines).wrap(Wrap { trim: false });
    let width = width.min(body.width.saturating_sub(2));
    let inside = width.saturating_sub(AROUND);
    let height = (text.line_count(inside) as u16).saturating_add(BORDERS);
    let area = centred(body, width, height.min(body.height));
    super::view::clear(frame, area, paint);
    frame.render_widget(text.block(block), area);
    area
}
