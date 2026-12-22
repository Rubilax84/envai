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
const QUARANTINE: [Pair; 5] = [
    ("↑↓", "move"),
    ("r", "put back"),
    ("x", "delete"),
    ("o", "show in folder"),
    ("esc", "close"),
];
/// Nothing in it to put back, delete or show.
const QUARANTINE_EMPTY: [Pair; 1] = [("esc", "close")];
const ASKED: [Pair; 2] = [("y", "yes"), ("any other key", "no")];
/// Beside the limits: what the watch moved.
const QUARANTINED: Pair = ("!", "quarantine");
/// Beside envai's own, where a newer codeglance is out.
const CODEGLANCE_NEWER: Pair = ("p", "upgrade codeglance");
const GROUPING: [Pair; 4] = [
    ("enter", "its folders"),
    ("n", "new group"),
    ("x", "forget"),
    ("esc", "close"),
];
/// The right group of the first line: not about the selected profile.
const GLOBAL: [Pair; 4] = [
    ("n", "new"),
    ("t", "board"),
    (",", "settings"),
    ("q", "quit"),
];
const SETTINGS: [Pair; 3] = [("↑↓", "move"), ("enter", "change"), ("esc", "close")];
/// Under a line being typed over another page than the main screen.
const TYPING: [Pair; 2] = [("enter", "done"), ("esc", "cancel")];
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
            Mode::Watch(_) => inner(&ASKED),
            Mode::Quarantine(open) if open.asking.is_some() => inner(&ASKED),
            Mode::Quarantine(_) if self.seen.quarantine.items.is_empty() => {
                inner(&QUARANTINE_EMPTY)
            }
            Mode::Quarantine(_) => inner(&QUARANTINE),
            // The main screen's keys are not those of what is asked here.
            Mode::Settings(open) => match open.over.as_deref() {
                None => inner(&SETTINGS),
                Some(Mode::Type(..)) => inner(&TYPING),
                Some(Mode::Confirm(_) | Mode::Offer(_)) => inner(&ASKED),
                Some(over) => {
                    return Screen {
                        mode: over,
                        ..*self
                    }
                    .keys(width, height);
                }
            },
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
        let newer = match (&self.seen.installed, &self.seen.newer) {
            (Some(_), _) => Some(("e", "restart envai")),
            (None, Some(_)) => Some(("e", "upgrade envai")),
            (None, None) => None,
        };
        let codeglance = self.seen.codeglance_newer().map(|_| CODEGLANCE_NEWER);
        let rest: Vec<Pair> = also
            .into_iter()
            .chain(newer)
            .chain(codeglance)
            .chain([QUARANTINED, ("L", "limits"), ("R", "rooms")])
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
        does.push(("r", "rename"));
        does
    }

    /// The second line: what is done less often.
    fn also_it_does(&self) -> Vec<Pair<'static>> {
        let mut does = Vec::new();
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
        if profile.kind.can_be_removed() {
            does.push(("x", "remove"));
        }
        does
    }
}
