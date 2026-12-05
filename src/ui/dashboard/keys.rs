//! The keys along the bottom, a line for each thing they work on: the
//! selected profile, how it is set up, and envai itself, each named at its
//! start. An inner screen has only its own keys.

use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span, Text};

use super::Mode;
use super::screen::Screen;
use super::view::{straw, tail, tint};
use crate::core::profile::Kind;
use crate::ui::keycap::keycap;
use crate::ui::palette;

type Pair<'a> = (&'a str, &'a str);

const PICKING: [Pair; 5] = [
    ("space", "edit, read or neither"),
    ("→", "look inside"),
    ("←", "go up"),
    ("enter", "save"),
    ("esc", "cancel"),
];
const TALKING: [Pair; 2] = [("enter", "resume"), ("esc", "close")];
const BOARD: [Pair; 1] = [("esc", "close")];
/// Any profile's agent can have it: with the settings of a managed one, on
/// the one line of the usual and the outside ones.
const CODEGLANCE: Pair = ("a", "codeglance");
/// Beside envai's own, where a newer codeglance is out.
const CODEGLANCE_NEWER: Pair = ("p", "upgrade codeglance");
const GROUPING: [Pair; 4] = [
    ("enter", "its folders"),
    ("n", "new group"),
    ("x", "forget"),
    ("esc", "close"),
];
const COMMON: [Pair; 4] = [
    ("n", "new profile"),
    ("o", "own login here"),
    ("t", "board"),
    ("q", "quit"),
];
const SETTINGS: [Pair; 6] = [
    ("b", "base"),
    ("c", "confine"),
    ("f", "folders"),
    ("g", "groups"),
    ("w", "sites"),
    ("m", "mcp"),
];

/// Between two keys of a line.
const BETWEEN: &str = "   ";
/// Between a line's name and its keys.
const AFTER_NAME: usize = 2;
/// A longer profile name keeps its end.
const NAME_WIDTH: usize = 12;

/// Keys that work on one thing, named, in its colour.
struct Row<'a> {
    name: Span<'static>,
    pairs: Vec<Pair<'a>>,
    colour: Color,
}

impl Screen<'_> {
    /// A key and its word stay together when the line is too narrow.
    pub(super) fn keys(&self, width: u16) -> Text<'static> {
        let colour = self.colour();
        let inner = |pairs: &[Pair<'static>]| Row {
            name: Span::default(),
            pairs: pairs.to_vec(),
            colour,
        };
        let rows = match self.mode {
            Mode::Pick(_) => vec![inner(&PICKING)],
            Mode::Groups(_) => vec![inner(&GROUPING)],
            Mode::Talk(_) => vec![inner(&TALKING)],
            Mode::Board(_) => vec![inner(&BOARD)],
            _ => return self.board_keys(width),
        };
        lay_out(&rows, width.into())
    }

    fn board_keys(&self, width: u16) -> Text<'static> {
        let colour = self.colour();
        let mut rows = Vec::new();
        if let Some(profile) = self.rows.current() {
            let name = tail(&profile.name, NAME_WIDTH).fg(colour).bold();
            let mut does = self.what_it_does();
            let managed = profile.kind != Kind::Usual && profile.agent.agent().is_managed();
            if !managed {
                does.push(CODEGLANCE);
            }
            rows.push(Row {
                name,
                pairs: does,
                colour,
            });
            if managed {
                rows.push(Row {
                    name: "setup".dim(),
                    pairs: SETTINGS.into_iter().chain([CODEGLANCE]).collect(),
                    colour,
                });
            }
        } else if let Some(kind) = self.rows.absent_selected() {
            rows.push(Row {
                name: tail(kind.agent().title(), NAME_WIDTH).bold(),
                pairs: vec![self.absent_key(kind)],
                colour: straw(),
            });
        }
        let ides = format!("set up {}", self.seen.ides.join(", "));
        let newer = match (&self.seen.installed, &self.seen.newer) {
            (Some(_), _) => Some(("e", "restart envai")),
            (None, Some(_)) => Some(("e", "upgrade envai")),
            (None, None) => None,
        };
        let ides = (!self.seen.ides.is_empty()).then_some(("i", ides.as_str()));
        let codeglance = self.seen.codeglance_newer().map(|_| CODEGLANCE_NEWER);
        rows.push(Row {
            name: "envai".fg(straw()).bold(),
            pairs: newer
                .into_iter()
                .chain(codeglance)
                .chain(ides)
                .chain(COMMON)
                .collect(),
            colour: straw(),
        });
        lay_out(&rows, width.into())
    }

    fn what_it_does(&self) -> Vec<Pair<'static>> {
        let mut does = vec![("enter", "open")];
        if self
            .rows
            .current()
            .is_some_and(|profile| profile.agent.is_claude())
        {
            does.push(("h", "history"));
        }
        if self.rows.is_told_here() {
            does.push(("u", "stop using here"));
        } else if self.rows.can_be_used_here() {
            does.push(("u", "use here"));
        }
        does.push(("r", "rename"));
        if self.rows.can_be_default() {
            does.push(("s", "use everywhere else"));
        }
        let Some(profile) = self.rows.current().filter(|p| p.kind != Kind::Usual) else {
            return does;
        };
        let login = match profile.identity.signed_in() {
            true => "sign out",
            false => "sign in",
        };
        does.push(("l", login));
        if profile.agent.agent().is_managed() {
            does.extend([("v", "update"), ("d", "doctor")]);
        }
        if matches!(profile.kind, Kind::Made | Kind::Own) {
            does.push(("x", "remove"));
        }
        does
    }
}

/// Every row starts a line, its keys after the names, and goes on under its
/// own keys where the width ends.
fn lay_out(rows: &[Row], width: usize) -> Text<'static> {
    let widest = rows.iter().map(|row| row.name.width()).max().unwrap_or(0);
    let indent = match widest {
        0 => 1,
        widest => 1 + widest + AFTER_NAME,
    };
    let mut lines = Vec::new();
    for row in rows {
        let pad = indent - 1 - row.name.width();
        let mut line = Line::from(vec![
            Span::raw(" "),
            row.name.clone(),
            " ".repeat(pad).into(),
        ]);
        let mut empty = true;
        for &pair in &row.pairs {
            let pair = key(pair, row.colour);
            let width_of: usize = pair.iter().map(Span::width).sum();
            let room = line.width() + BETWEEN.len() + width_of <= width;
            if !empty && !room {
                lines.push(std::mem::replace(&mut line, Line::raw(" ".repeat(indent))));
                empty = true;
            }
            if !empty {
                line.push_span(BETWEEN);
            }
            line.extend(pair);
            empty = false;
        }
        lines.push(line);
    }
    Text::from(lines)
}

/// The key on a block of its own where the colours allow, else in brackets,
/// and its word.
fn key((key, what): Pair, colour: Color) -> [Span<'static>; 2] {
    let cap = palette::current().cap.map(tint);
    [keycap(key, colour, cap), format!(" {what}").dim()]
}
