//! What each key is called along the bottom. The selected profile's own
//! keys stand at the left of the first line, envai's at the right; the keys
//! that need it less often are under them. An inner screen has only its own.

use ratatui::style::Stylize;
use ratatui::text::Text;

use super::Mode;
use super::footer::{Pair, Row, groups, lay_out, rows_of};
use super::screen::Screen;
use crate::core::profile::Kind;
use crate::core::talks::has_history;

const PICKING: [Pair; 5] = [
    ("space", "edit, read or neither"),
    ("→", "look inside"),
    ("←", "go up"),
    ("enter", "save"),
    ("esc", "cancel"),
];
const TALKING: [Pair; 2] = [("enter", "resume"), ("esc", "close")];
const BOARD: [Pair; 1] = [("esc", "close")];
const QUARANTINE: [Pair; 6] = [
    ("↑↓", "move"),
    ("r", "put back"),
    ("x", "delete"),
    ("o", "show in folder"),
    ("w", "watch on or off"),
    ("esc", "close"),
];
/// Nothing in it to put back, delete or show.
const QUARANTINE_EMPTY: [Pair; 2] = [("w", "watch on or off"), ("esc", "close")];
const ASKED: [Pair; 2] = [("y", "yes"), ("any other key", "no")];
/// Beside the limits: what the watch moved.
const QUARANTINED: Pair = ("!", "quarantine");
const CODEGLANCE: Pair = ("a", "codeglance");
/// Beside envai's own, where a newer codeglance is out.
const CODEGLANCE_NEWER: Pair = ("p", "upgrade codeglance");
const GROUPING: [Pair; 4] = [
    ("enter", "its folders"),
    ("n", "new group"),
    ("x", "forget"),
    ("esc", "close"),
];
/// The right group of the first line: not about the selected profile.
const GLOBAL: [Pair; 3] = [("n", "new"), ("t", "board"), ("q", "quit")];
const SETTINGS: [Pair; 6] = [
    ("b", "base"),
    ("c", "confine"),
    ("f", "folders"),
    ("g", "groups"),
    ("w", "sites"),
    ("m", "mcp"),
];
/// Said where there is more than one to choose from.
const ANOTHER_SKIN: Pair = (",", "skins");
const DRESSING: [Pair; 3] = [("↑↓", "see it"), ("enter", "wear it"), ("esc", "cancel")];
/// The name of the second row, for what is done less often.
const ALSO: &str = "also";

impl Screen<'_> {
    /// A key and its word stay together when the line is too narrow.
    pub(super) fn keys(&self, width: u16, height: u16) -> Text<'static> {
        let inner = |pairs: &[Pair<'static>]| {
            vec![Row {
                name: ratatui::text::Span::default(),
                pairs: pairs.to_vec(),
            }]
        };
        let rows = match self.mode {
            Mode::Pick(_) => inner(&PICKING),
            Mode::Groups(_) => inner(&GROUPING),
            Mode::Talk(_) => inner(&TALKING),
            Mode::Board(_) => inner(&BOARD),
            Mode::Rooms(view) if view.reading() => inner(&[
                ("↑↓", "scroll"),
                ("PgUp/PgDn", "page"),
                ("Home/End", "jump"),
                ("s", "summary"),
                ("esc", "list"),
            ]),
            Mode::Rooms(_) => inner(&[
                ("↑↓", "move"),
                ("enter", "read"),
                ("→", "expand"),
                ("←", "collapse"),
                ("esc", "close"),
            ]),
            Mode::Usage(_) => inner(&[("↑↓", "profiles"), ("esc", "close")]),
            Mode::Skins(_) => inner(&DRESSING),
            Mode::Quarantine(open) if open.asking.is_some() => inner(&ASKED),
            Mode::Quarantine(_) if self.seen.quarantine.items.is_empty() => {
                inner(&QUARANTINE_EMPTY)
            }
            Mode::Quarantine(_) => inner(&QUARANTINE),
            Mode::Browse | Mode::Type(..) | Mode::Confirm(_) | Mode::Offer(_) => {
                return self.board_keys(width, height);
            }
        };
        lay_out(&rows, width.into(), self.look)
    }

    fn board_keys(&self, width: u16, height: u16) -> Text<'static> {
        let arrangement = self.look.skin.arrangement;
        let also_lines = arrangement.lines_of_more_keys(height);
        let (main, also) = match (self.rows.current(), self.rows.absent_selected()) {
            (Some(_), _) => (self.what_it_does(), self.also_it_does()),
            (None, Some(kind)) => (vec![self.absent_key(kind)], Vec::new()),
            (None, None) => (Vec::new(), Vec::new()),
        };
        let mut lines = groups(&main, &GLOBAL, width.into(), self.look);
        let ides = format!("set up {}", self.seen.ides.join(", "));
        let newer = match (&self.seen.installed, &self.seen.newer) {
            (Some(_), _) => Some(("e", "restart envai")),
            (None, Some(_)) => Some(("e", "upgrade envai")),
            (None, None) => None,
        };
        let ides = (!self.seen.ides.is_empty()).then_some(("i", ides.as_str()));
        let codeglance = self.seen.codeglance_newer().map(|_| CODEGLANCE_NEWER);
        let envai: Vec<Pair> = newer.into_iter().chain(codeglance).chain(ides).collect();
        let is_a_choice = self.look.skins().len() > 1;
        let rest: Vec<Pair> = also
            .into_iter()
            .chain(envai)
            .chain([QUARANTINED, ("L", "limits"), ("R", "rooms")])
            .chain(is_a_choice.then_some(ANOTHER_SKIN))
            .collect();
        if !rest.is_empty() {
            let row = Row {
                name: ALSO.fg(self.look.paint.label()),
                pairs: rest,
            };
            lines.extend(rows_of(&[row], width.into(), Some(also_lines), self.look));
        }
        Text::from(lines)
    }

    /// The first line: what the selected profile does at once.
    fn what_it_does(&self) -> Vec<Pair<'static>> {
        let mut does = vec![("enter", "open")];
        if self.rows.is_told_here() {
            does.push(("u", "stop using here"));
        } else if self.rows.can_be_used_here() {
            does.push(("u", "use here"));
        }
        does.push(("o", "own login"));
        if self
            .rows
            .current()
            .is_some_and(|profile| has_history(profile.agent))
        {
            does.push(("h", "history"));
        }
        does.extend([("r", "rename"), CODEGLANCE]);
        does
    }

    /// The second line: what is done less often.
    fn also_it_does(&self) -> Vec<Pair<'static>> {
        let mut does = Vec::new();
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
            does.extend(SETTINGS);
        }
        if profile.kind.can_be_removed() {
            does.push(("x", "remove"));
        }
        does
    }
}
