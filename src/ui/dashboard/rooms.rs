//! The room list and reader keep their place across new snapshots.
use std::cell::{Cell, OnceCell};
use std::collections::BTreeSet;
use std::time::SystemTime;

use ratatui::crossterm::event::KeyCode;

use super::next::Next;
use super::rooms_asked::asked;
use super::rooms_list::{Group, Item, arranged};
use super::{Action, Mode, Seen};
use crate::core::room::entry::Kind;
use crate::core::room::list::{Phase, RoomSummary};
use crate::core::room::tail::Tail;

/// Whether somebody is waited for in it: a turn or the summary is due.
pub(super) fn waits(room: &RoomSummary) -> bool {
    matches!(room.phase(), Phase::Open | Phase::Awaiting)
}

pub(super) fn badge(rows: Option<&[RoomSummary]>) -> Option<String> {
    let Some(rows) = rows else {
        return Some("rooms: ?".into());
    };
    let count = |phase| rows.iter().filter(|r| r.phase() == phase).count();
    let (open, due) = (count(Phase::Open), count(Phase::Awaiting));
    match (open, due) {
        (0, 0) => None,
        (_, 0) => Some(format!("rooms: {open} open")),
        _ => Some(format!("rooms: {open} open · {due} awaiting summary")),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    Room(String),
    Fold(Group),
}

impl Item<'_> {
    fn choice(&self) -> Choice {
        match self {
            Self::Fold(group, ..) => Choice::Fold(*group),
            Self::Room { room, .. } => Choice::Room(room.name.clone()),
        }
    }

    fn matches(&self, choice: &Choice) -> bool {
        match (self, choice) {
            (Self::Fold(group, ..), Choice::Fold(g)) => group == g,
            (Self::Room { room, .. }, Choice::Room(name)) => room.name == *name,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomsView {
    // The first snapshot can arrive after R.
    choice: OnceCell<Choice>,
    expanded: BTreeSet<Group>,
    pub(super) reader: Option<Reader>,
}

/// The last days are open to look through, what is older is folded.
impl Default for RoomsView {
    fn default() -> Self {
        Self {
            choice: OnceCell::new(),
            expanded: BTreeSet::from([Group::Week]),
            reader: None,
        }
    }
}

impl RoomsView {
    pub(super) fn new(seen: &Seen) -> Self {
        let view = Self::default();
        view.items(seen);
        view
    }

    pub(super) fn reading(&self) -> bool {
        self.reader.is_some()
    }

    pub(super) fn open_room(&self) -> Option<String> {
        match self.choice.get() {
            Some(Choice::Room(name)) if self.reading() => Some(name.clone()),
            _ => None,
        }
    }

    /// What the list has, and which of it is selected.
    pub(super) fn items<'a>(&self, seen: &'a Seen) -> (Vec<Item<'a>>, usize) {
        // A selected room that just aged into a folded group stays visible.
        let is_open = |group: Group, rooms: &[&RoomSummary]| {
            let mut names = rooms.iter().map(|room| &room.name);
            self.expanded.contains(&group)
                || matches!(self.choice.get(), Some(Choice::Room(it)) if names.any(|name| name == it))
        };
        let rows = seen.rooms.rows.as_deref().unwrap_or_default();
        let items = arranged(rows, seen.now, is_open);
        let selected = if let Some(first) = items.first() {
            let choice = self.choice.get_or_init(|| first.choice());
            items
                .iter()
                .position(|item| item.matches(choice))
                .unwrap_or(0)
        } else {
            0
        };
        (items, selected)
    }

    /// The room the person is on or reads, where it can be read.
    pub(super) fn room<'a>(&self, seen: &'a Seen) -> Option<&'a RoomSummary> {
        let (items, at) = self.items(seen);
        let Some(Item::Room { room, .. }) = items.get(at) else {
            return None;
        };
        // The one that is read may be gone, and another selected instead.
        let is_it = self.open_room().is_none_or(|name| name == room.name);
        (is_it && room.details.is_ok()).then_some(room)
    }

    /// The list with the room `name` selected, also before it is known.
    pub(super) fn on(self, name: &str) -> Self {
        Self {
            choice: OnceCell::from(Choice::Room(name.into())),
            reader: None,
            ..self
        }
    }

    pub(super) fn press(mut self, seen: &Seen, key: KeyCode) -> Next {
        if key == KeyCode::Char('q') {
            return Next::default().or_cleared();
        }
        if let Some(asked) = self.room(seen).and_then(|room| asked(key, &room.name)) {
            return Next {
                action: Some(Action::Room(asked)),
                ..Next::to(Mode::Rooms(self))
            };
        }
        if let Some(reader) = &mut self.reader {
            if key == KeyCode::Esc {
                self.reader = None
            } else if let Some(log) = &seen.rooms.transcript {
                reader.press(log, seen.now, key);
            }
        } else if key == KeyCode::Esc {
            return Next::default().or_cleared();
        } else {
            self.browse(seen, key);
        }
        Next::to(Mode::Rooms(self)).or_cleared()
    }

    fn browse(&mut self, seen: &Seen, key: KeyCode) {
        let (items, at) = self.items(seen);
        let Some(item) = items.get(at) else { return };
        let mut choice = item.choice();
        match key {
            KeyCode::Up | KeyCode::Char('k') => choice = items[at.saturating_sub(1)].choice(),
            KeyCode::Down | KeyCode::Char('j') => {
                choice = items[(at + 1).min(items.len() - 1)].choice()
            }
            KeyCode::Home => choice = items[0].choice(),
            KeyCode::End => choice = items[items.len() - 1].choice(),
            KeyCode::Enter | KeyCode::Right => match item {
                Item::Fold(g, _, true) if key == KeyCode::Enter => {
                    self.expanded.remove(g);
                }
                Item::Fold(g, ..) => {
                    self.expanded.insert(*g);
                }
                Item::Room { room, .. } => {
                    let Ok(details) = &room.details else { return };
                    self.reader = Some(Reader {
                        top: match room.phase() {
                            Phase::Open => Top::Newest,
                            _ if details.has_summary => Top::SummaryOrStart,
                            _ => Top::Fixed(Anchor {
                                entry: None,
                                line: 0,
                            }),
                        },
                        size: Cell::default(),
                    })
                }
            },
            KeyCode::Left => {
                let g = match item {
                    Item::Room { group, .. } | Item::Fold(group, ..) => *group,
                };
                if g.folds() {
                    self.expanded.remove(&g);
                    choice = Choice::Fold(g)
                }
            }
            _ => {}
        }
        self.choice = OnceCell::from(choice);
    }
}

/// None for the topic, otherwise the stable id in the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Anchor {
    entry: Option<u64>,
    line: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Top {
    /// Where an open room is entered: its newest entry, followed, or its topic
    /// from the first line while nobody has spoken.
    Newest,
    Bottom,
    SummaryOrStart,
    Fixed(Anchor),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Reader {
    top: Top,
    size: Cell<(u16, u16)>,
}

/// Index zero is the topic. Entry indices are local to one snapshot.
#[derive(Clone, Copy, Debug, Default, PartialOrd, Ord, PartialEq, Eq)]
pub(super) struct Position {
    pub block: usize,
    pub line: usize,
}

pub(super) struct Page<'a> {
    pub log: &'a Tail,
    pub now: SystemTime,
    pub width: u16,
    height: usize,
    bottom: OnceCell<Position>,
}

impl Page<'_> {
    fn back(&self, mut pos: Position, mut lines: usize) -> Position {
        while lines > pos.line && pos.block > 0 {
            lines -= pos.line + 1;
            pos.block -= 1;
            pos.line = self.lines(pos.block) - 1;
        }
        pos.line = pos.line.saturating_sub(lines);
        pos
    }

    fn forward(&self, start: Position, lines: usize) -> Position {
        let mut pos = start;
        pos.line += lines;
        while pos.block < self.log.entries.len() {
            let height = self.lines(pos.block);
            if pos.line < height {
                break;
            }
            pos.line -= height;
            pos.block += 1;
        }
        // A short summary can put its heading below the last full page.
        // Allow moving back to that heading after scrolling up a line.
        let bottom = self.bottom();
        let end = if start > bottom {
            self.summary().unwrap_or(start).max(start)
        } else {
            bottom
        };
        pos.min(end)
    }

    fn bottom(&self) -> Position {
        *self.bottom.get_or_init(|| {
            self.back(
                Position {
                    block: self.log.entries.len() + 1,
                    line: 0,
                },
                self.height,
            )
        })
    }

    fn summary(&self) -> Option<Position> {
        self.log
            .entries
            .iter()
            .position(|e| e.kind == Kind::Summary)
            .map(|i| Position {
                block: i + 1,
                line: 0,
            })
    }

    pub(super) fn first(&self, reader: &Reader) -> Position {
        let anchor = match reader.top {
            Top::Newest if self.log.entries.is_empty() => return Position::default(),
            Top::Newest | Top::Bottom => return self.bottom(),
            Top::SummaryOrStart => return self.summary().unwrap_or_default(),
            Top::Fixed(anchor) => anchor,
        };
        let block = anchor
            .entry
            .and_then(|id| self.log.entries.iter().position(|e| e.id == id))
            .map_or(0, |i| i + 1);
        Position {
            block,
            line: anchor.line.min(self.lines(block) - 1),
        }
    }

    /// Progress by entry, including the fraction scrolled within a long
    /// entry. Measuring every intervening paragraph would reflow the log.
    pub(super) fn percent(&self, first: Position) -> u8 {
        let bottom = self.bottom();
        if first >= bottom {
            return 100;
        }
        let part = |p: Position| p.block as f64 + p.line as f64 / self.lines(p.block) as f64;
        (100.0 * part(first) / part(bottom)) as u8
    }
}

impl Reader {
    pub(super) fn page<'a>(&self, log: &'a Tail, now: SystemTime, size: (u16, u16)) -> Page<'a> {
        self.size.set(size);
        Page {
            log,
            now,
            width: size.0.max(1),
            height: usize::from(size.1.max(1)),
            bottom: OnceCell::new(),
        }
    }

    fn press(&mut self, log: &Tail, now: SystemTime, key: KeyCode) {
        let page = self.page(log, now, self.size.get());
        let first = page.first(self);
        let target = match key {
            KeyCode::Home => Position::default(),
            KeyCode::End => page.bottom(),
            KeyCode::Up => page.back(first, 1),
            KeyCode::Down => page.forward(first, 1),
            KeyCode::PageUp => page.back(first, page.height),
            KeyCode::PageDown => page.forward(first, page.height),
            KeyCode::Char('s') => match page.summary() {
                Some(pos) => pos,
                None => return,
            },
            _ => return,
        };
        self.top = if target == page.bottom() {
            Top::Bottom
        } else {
            Top::Fixed(Anchor {
                entry: target.block.checked_sub(1).map(|i| log.entries[i].id),
                line: target.line,
            })
        };
    }
}
