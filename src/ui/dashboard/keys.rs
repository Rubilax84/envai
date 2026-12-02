//! The keys along the bottom: what works on the selected profile, a line of
//! what it does and a line of how it is set up, and at the right edge what
//! always works.

use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span, Text};

use super::view::straw;
use super::{Dashboard, Mode};
use crate::core::profile::Kind;

type Pair<'a> = (&'a str, &'a str);

const PICKING: [Pair; 5] = [
    ("space", "edit, read or neither"),
    ("→", "look inside"),
    ("←", "go up"),
    ("enter", "save"),
    ("esc", "cancel"),
];
const TALKING: [Pair; 2] = [("enter", "resume"), ("esc", "close")];
const GROUPING: [Pair; 4] = [
    ("enter", "its folders"),
    ("n", "new group"),
    ("x", "forget"),
    ("esc", "close"),
];
const COMMON: [Pair; 3] = [("n", "new profile"), ("o", "own login here"), ("q", "quit")];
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
/// At least this much between a line's keys and those that always work.
const APART: usize = 6;

/// Keys that belong together, in their colour.
struct Row<'a> {
    pairs: Vec<Pair<'a>>,
    colour: Color,
}

impl Dashboard {
    /// A key and its word stay together when the line is too narrow.
    pub(super) fn keys(&self, width: u16) -> Text<'static> {
        let colour = self.colour();
        let row = |pairs: Vec<Pair<'static>>| Row { pairs, colour };
        let ides = format!("set up {}", self.ides.join(", "));
        let (rows, always) = match self.mode {
            Mode::Pick(_) => (vec![row(PICKING.into())], Vec::new()),
            Mode::Groups(_) => (vec![row(GROUPING.into())], Vec::new()),
            Mode::Talk(_) => (vec![row(TALKING.into())], Vec::new()),
            _ => {
                let newer = self.newer.as_ref().map(|_| ("e", "upgrade envai"));
                let ides = (!self.ides.is_empty()).then_some(("i", ides.as_str()));
                let always = newer.into_iter().chain(ides).chain(COMMON).collect();
                (self.profile_rows().into_iter().map(row).collect(), always)
            }
        };
        let always = Row {
            pairs: always,
            colour: straw(),
        };
        lay_out(&rows, &always, width.into())
    }

    /// What the selected profile does, then how it is set up.
    fn profile_rows(&self) -> Vec<Vec<Pair<'static>>> {
        let Some(profile) = self.current() else {
            return Vec::new();
        };
        let mut does = vec![("enter", "open"), ("h", "history")];
        if self.is_told_here() {
            does.push(("u", "stop using here"));
        } else if self.can_be_used_here() {
            does.push(("u", "use here"));
        }
        does.push(("r", "rename"));
        if self.can_be_default() {
            does.push(("s", "use everywhere else"));
        }
        if profile.kind == Kind::Usual {
            return vec![does];
        }
        let login = match profile.identity.signed_in() {
            true => "sign out",
            false => "sign in",
        };
        does.extend([("l", login), ("v", "update"), ("d", "doctor")]);
        if matches!(profile.kind, Kind::Made | Kind::Own) {
            does.push(("x", "remove"));
        }
        vec![does, SETTINGS.into()]
    }
}

/// Each row on lines of its own; the keys that always work at the right
/// edge of the last line, or of a line of their own when it has no room.
fn lay_out(rows: &[Row], always: &Row, width: usize) -> Text<'static> {
    let mut lines = Vec::new();
    for row in rows {
        lines.extend(wrapped(row, width));
    }
    if always.pairs.is_empty() {
        return Text::from(lines);
    }
    let right = one_line(always);
    let wanted = right.width() + 1;
    match lines.last_mut() {
        Some(last) if last.width() + APART + wanted <= width => {
            let pad = width - last.width() - wanted;
            last.push_span(" ".repeat(pad));
            last.extend(right.spans);
        }
        _ if wanted <= width => {
            let mut line = Line::raw(" ".repeat(width - wanted));
            line.extend(right.spans);
            lines.push(line);
        }
        _ => lines.extend(wrapped(always, width)),
    }
    Text::from(lines)
}

/// A row's keys, broken onto further lines where the width ends.
fn wrapped(row: &Row, width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    for &pair in &row.pairs {
        let [key, what] = spans(pair, row.colour);
        let needed = BETWEEN.len() + key.width() + what.width();
        match lines.last_mut() {
            Some(line) if line.width() + needed <= width => {
                line.push_span(BETWEEN);
                line.extend([key, what]);
            }
            _ => lines.push(Line::from(vec![Span::raw(" "), key, what])),
        }
    }
    lines
}

fn one_line(row: &Row) -> Line<'static> {
    let mut line = Line::default();
    for (n, &pair) in row.pairs.iter().enumerate() {
        if n > 0 {
            line.push_span(BETWEEN);
        }
        line.extend(spans(pair, row.colour));
    }
    line
}

fn spans((key, what): Pair, colour: Color) -> [Span<'static>; 2] {
    [key.to_string().fg(colour).bold(), format!(" {what}").dim()]
}
