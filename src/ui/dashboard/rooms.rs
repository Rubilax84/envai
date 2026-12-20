//! The room list and reader keep their place across new snapshots.
use std::cell::{Cell, OnceCell};
use std::collections::BTreeSet;
use std::time::SystemTime;

use ratatui::crossterm::event::KeyCode;

use super::next::Next;
use super::{Mode, Seen};
use crate::core::room::entry::Kind;
use crate::core::room::list::{Phase, RoomSummary};
use crate::core::room::tail::Tail;
use crate::core::utc::unix_seconds;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Open,
    Awaiting,
    Today,
    Week,
    Older,
    Unreadable,
}

impl Group {
    fn of(row: &RoomSummary, now: SystemTime) -> Self {
        const DAY: u64 = 24 * 60 * 60;
        match row.phase() {
            Phase::Open => Self::Open,
            Phase::Awaiting => Self::Awaiting,
            Phase::Unreadable => Self::Unreadable,
            Phase::Closed => {
                let at = row
                    .details
                    .as_ref()
                    .ok()
                    .and_then(|d| d.last_at)
                    .unwrap_or_default();
                let age = (unix_seconds(now) as u64).saturating_sub(at);
                if age < DAY {
                    Self::Today
                } else if age < 7 * DAY {
                    Self::Week
                } else {
                    Self::Older
                }
            }
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Awaiting => "awaiting summary",
            Self::Today => "today",
            Self::Week => "this week",
            Self::Older => "older",
            Self::Unreadable => "unreadable",
        }
    }
    pub(super) fn folds(self) -> bool {
        matches!(self, Self::Week | Self::Older)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Choice {
    Room(String),
    Fold(Group),
}

pub(super) enum Item<'a> {
    Fold(Group, usize, bool),
    Room(Group, &'a RoomSummary),
}

impl Item<'_> {
    fn choice(&self) -> Choice {
        match self {
            Self::Fold(group, ..) => Choice::Fold(*group),
            Self::Room(_, room) => Choice::Room(room.name.clone()),
        }
    }

    fn matches(&self, choice: &Choice) -> bool {
        match (self, choice) {
            (Self::Fold(group, ..), Choice::Fold(g)) => group == g,
            (Self::Room(_, room), Choice::Room(name)) => room.name == *name,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RoomsView {
    // The first snapshot can arrive after R.
    choice: OnceCell<Choice>,
    expanded: BTreeSet<Group>,
    pub(super) reader: Option<Reader>,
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

    pub(super) fn items<'a>(&self, seen: &'a Seen) -> (Vec<Item<'a>>, usize) {
        let mut rows: Vec<_> = seen.rooms.rows.iter().flatten().collect();
        rows.sort_by_key(|row| row.order());
        let mut items = Vec::new();
        let group = |r: &&RoomSummary| Group::of(r, seen.now);
        for part in rows.chunk_by(|a, b| group(a) == group(b)) {
            let g = group(&part[0]);
            if g.folds() {
                // If the selected room just aged into this group, keep it visible.
                let expanded = self.expanded.contains(&g)
                    || matches!(self.choice.get(),Some(Choice::Room(name)) if part.iter().any(|r|r.name==*name));
                items.push(Item::Fold(g, part.len(), expanded));
                if !expanded {
                    continue;
                }
            }
            items.extend(part.iter().map(|row| Item::Room(g, row)));
        }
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

    pub(super) fn press(mut self, seen: &Seen, key: KeyCode) -> Next {
        if key == KeyCode::Char('q') {
            return Next::default();
        }
        if let Some(reader) = &mut self.reader {
            if key == KeyCode::Esc {
                self.reader = None
            } else if let Some(log) = &seen.rooms.transcript {
                reader.press(log, seen.now, key);
            }
        } else if key == KeyCode::Esc {
            return Next::default();
        } else {
            self.browse(seen, key);
        }
        Next::to(Mode::Rooms(self))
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
                Item::Room(_, room) => {
                    let Ok(details) = &room.details else { return };
                    self.reader = Some(Reader {
                        top: match room.phase() {
                            Phase::Open => Top::Bottom,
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
                    Item::Room(g, _) | Item::Fold(g, ..) => *g,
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
            Top::Bottom => return self.bottom(),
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
