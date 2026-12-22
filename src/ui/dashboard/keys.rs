//! What each key is called along the bottom. On the main screen the selected
//! profile's own stand at the left and envai's at the right, as `key_table`
//! has them; an inner screen has only its own.

use ratatui::text::Text;

use super::footer::{Pair, groups, lay_out};
use super::key_table::{Section, in_the_footer};
use super::next::Facts;
use super::rooms_list::Item;
use super::screen::Screen;
use super::{Mode, RoomsView, Seen};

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
const GROUPING: [Pair; 4] = [
    ("enter", "its folders"),
    ("n", "new group"),
    ("x", "forget"),
    ("esc", "close"),
];
const ALL_KEYS: [Pair; 1] = [("esc", "close")];
const SETTINGS: [Pair; 3] = [("↑↓", "move"), ("enter", "change"), ("esc", "close")];
/// Under a line being typed over another page than the main screen.
const TYPING: [Pair; 2] = [("enter", "done"), ("esc", "cancel")];
const DECISION: [Pair; 4] = [
    ("↑↓", "scroll"),
    ("PgUp/PgDn", "page"),
    ("Home/End", "jump"),
    ("esc", "back"),
];
const DETAILS: [Pair; 3] = [("↑↓", "scroll"), ("PgUp/PgDn", "page"), ("esc", "back")];
const DRESSING: [Pair; 3] = [("↑↓", "see it"), ("enter", "wear it"), ("esc", "cancel")];

/// Those that do something where the person is in the rooms.
fn rooms_keys(view: &RoomsView, seen: &Seen) -> Vec<Pair<'static>> {
    let mut keys = Vec::new();
    let (items, at) = view.items(seen);
    match items.get(at) {
        _ if view.reading() => keys.extend([
            ("↑↓", "scroll"),
            ("PgUp/PgDn", "page"),
            ("Home/End", "jump"),
            ("s", "summary"),
        ]),
        None => {}
        Some(Item::Fold(_, _, is_open)) => {
            let word = if *is_open { "collapse" } else { "expand" };
            keys.extend([("↑↓", "move"), ("enter", word)]);
        }
        Some(Item::Room { group, room, .. }) => {
            keys.push(("↑↓", "move"));
            keys.extend(room.details.is_ok().then_some(("enter", "read")));
            keys.extend(group.folds().then_some(("←", "collapse")));
        }
    }
    if view.room(seen).is_some() {
        keys.extend([("d", "decision"), ("o", "reopen")]);
    }
    keys.push(("esc", if view.reading() { "list" } else { "close" }));
    keys
}

impl Screen<'_> {
    /// A key and its word stay together when the line is too narrow.
    pub(super) fn keys(&self, width: u16) -> Text<'static> {
        let inner = |pairs: &[Pair]| lay_out(pairs, width.into(), self.look);
        match self.mode {
            Mode::Pick(_) => inner(&PICKING),
            Mode::Groups(_) => inner(&GROUPING),
            Mode::Talk(_) => inner(&TALKING),
            Mode::Board(_) => inner(&BOARD),
            Mode::Rooms(view) => inner(&rooms_keys(view, self.seen)),
            Mode::Decision(_) => inner(&DECISION),
            Mode::Reopen(_) => inner(&TYPING),
            Mode::Details(_) => inner(&DETAILS),
            Mode::Keys(_) => inner(&ALL_KEYS),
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
                    let over = Screen {
                        mode: over,
                        ..*self
                    };
                    over.keys(width)
                }
            },
            Mode::Browse | Mode::Type(..) | Mode::Confirm(_) | Mode::Offer(_) => {
                self.board_keys(width)
            }
        }
    }

    fn board_keys(&self, width: u16) -> Text<'static> {
        let shown = in_the_footer(&Facts::shown_on(self));
        let (own, envais): (Vec<_>, Vec<_>) = shown
            .into_iter()
            .partition(|(section, _)| *section == Section::Profile);
        let pairs = |of: Vec<(Section, Pair<'static>)>| -> Vec<_> {
            of.into_iter().map(|(_, pair)| pair).collect()
        };
        Text::from(groups(&pairs(own), &pairs(envais), width.into(), self.look))
    }
}
