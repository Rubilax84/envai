//! The header, one line of words: envai, its pages as tabs, and at the right
//! the folder with what starts there. What there is least need of goes first
//! where they do not all fit; the folder is what stays.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use super::ornament::on_cap;
use crate::ui::dashboard::header;
use crate::ui::dashboard::key_table;
use crate::ui::dashboard::next::Facts;
use crate::ui::dashboard::page::Page;
use crate::ui::dashboard::quarantine::Watching;
use crate::ui::dashboard::rooms::waits;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::shapes::{after, capitalised};
use crate::ui::dashboard::tones::Role;
use crate::ui::dashboard::{Seen, header::folder};

/// Free at both ends of the line.
const EDGE: u16 = 2;
/// Between the left part and the right one, at the least.
const APART: usize = 3;
const BEFORE_TABS: &str = "     ";
/// Between two tabs that keep room for their keys, and two that do not.
const BETWEEN_KEYED: &str = " ";
const BETWEEN: &str = "   ";
/// At both ends of a tab, on its own ground.
const PAD: &str = "  ";
/// The folder's name is still told by so much of it.
const LEAST_FOLDER: usize = 12;

/// What the line holds beside envai and the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Held {
    time: bool,
    /// Room for the key beside each page's word.
    keys: bool,
    newer: bool,
    tabs: Tabs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tabs {
    All,
    /// The open one, and those with something to look at.
    Telling,
    None,
}

/// From the fullest line to the shortest.
const HELD: [Held; 6] = {
    let all = Held {
        time: true,
        keys: true,
        newer: true,
        tabs: Tabs::All,
    };
    let no_time = Held { time: false, ..all };
    let no_keys = Held {
        keys: false,
        ..no_time
    };
    let only_pages = Held {
        newer: false,
        ..no_keys
    };
    let telling = Held {
        tabs: Tabs::Telling,
        ..only_pages
    };
    let nothing = Held {
        tabs: Tabs::None,
        ..telling
    };
    [all, no_time, no_keys, only_pages, telling, nothing]
};

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let area = after(area, EDGE);
    let area = Rect {
        width: area.width.saturating_sub(EDGE),
        ..area
    };
    let width = usize::from(area.width);
    let whole = folder(screen, usize::MAX);
    let lines = HELD.map(|held| (left(screen, held), right(screen, &whole, held.time)));
    let fits = |(left, right): &(Line, Line)| left.width() + APART + right.width() <= width;
    let [.., (last, _)] = &lines;
    let last = last.clone();
    let (left, right) = lines.into_iter().find(fits).unwrap_or_else(|| {
        let starts = right(screen, "", false).width();
        let room = width.saturating_sub(last.width() + APART + starts);
        let folder = folder(screen, room.max(LEAST_FOLDER));
        (last, right(screen, &folder, false))
    });
    let beside = after(area, (left.width() + 1) as u16);
    frame.render_widget(left, area);
    frame.render_widget(right.right_aligned(), beside);
}

fn left(screen: &Screen, held: Held) -> Line<'static> {
    let paint = &screen.look.paint;
    let mut line = Line::from("envai".fg(paint.role(Role::Bright)).bold());
    if let Some(newer) = header::newer(screen.seen).filter(|_| held.newer) {
        line.push_span(format!("  {newer}").fg(paint.straw()));
    }
    let mut before = BEFORE_TABS;
    for tab in tabs(screen) {
        let is_shown = match held.tabs {
            Tabs::All => true,
            Tabs::Telling => tab.is_open || tab.note.is_some(),
            Tabs::None => false,
        };
        if is_shown {
            line.push_span(before);
            line.extend(tab.drawn(screen, held.keys));
            before = match held.keys {
                true => BETWEEN_KEYED,
                false => BETWEEN,
            };
        }
    }
    line
}

/// The folder whole or what is left of it, what starts in it, and the time.
fn right(screen: &Screen, folder: &str, with_time: bool) -> Line<'static> {
    let paint = &screen.look.paint;
    let mut line = Line::from(folder.to_owned().fg(paint.role(Role::Bright)));
    let starting = header::starting(screen);
    if !starting.is_empty() {
        line.push_span("  starts".fg(paint.label()));
    }
    for name in starting {
        line.extend([Span::raw("  "), name]);
    }
    if let Some(time) = header::time(screen.seen).filter(|_| with_time) {
        line.push_span(format!("   {time}").fg(paint.label()));
    }
    line
}

struct Tab {
    word: String,
    /// The key that opens it from where one is; none where none does.
    key: Option<&'static str>,
    is_open: bool,
    /// What waits on it, and the colour that is said in.
    note: Option<(String, Role)>,
    /// Nothing of it is there to be looked at.
    is_quiet: bool,
}

/// The pages there are. They only show where one is: a key opens one, and the
/// main screen is what one comes back to from the others.
fn tabs(screen: &Screen) -> Vec<Tab> {
    let facts = Facts::shown_on(screen);
    let open = screen.page();
    let tab = |page, word: &str, note: Option<(String, Role)>| Tab {
        word: capitalised(word),
        key: key_table::called(word, &facts),
        is_open: open == Some(page),
        is_quiet: page == Page::Quarantine && note.is_none(),
        note,
    };
    vec![
        tab(Page::Profiles, "profiles", None),
        tab(Page::Rooms, "rooms", rooms_waiting(screen.seen)),
        tab(Page::Limits, "limits", None),
        tab(Page::Quarantine, "quarantine", in_quarantine(screen.seen)),
    ]
}

/// How many rooms wait for somebody, or that this is not known.
fn rooms_waiting(seen: &Seen) -> Option<(String, Role)> {
    let count = seen.rooms.rows.as_deref();
    let count = count.map(|rooms| rooms.iter().filter(|room| waits(room)).count());
    let said = match count {
        None => "?".to_owned(),
        Some(0) => return None,
        Some(count) => count.to_string(),
    };
    Some((said, Role::Amber))
}

/// Something in it is there because it was moved away, and a watch turned off
/// from outside keeps nothing out: neither is to be missed.
fn in_quarantine(seen: &Seen) -> Option<(String, Role)> {
    let shelf = &seen.quarantine;
    let said = match (shelf.watch, shelf.items.len()) {
        (Watching::Outside, _) => "watch off".to_owned(),
        (_, 0) => return None,
        (_, count) => count.to_string(),
    };
    Some((said, Role::Red))
}

impl Tab {
    /// With a key of its own the word stands on the same place whichever page
    /// is open, the key, where it opens the page now, in the air before it.
    fn drawn(self, screen: &Screen, with_key: bool) -> Vec<Span<'static>> {
        let paint = &screen.look.paint;
        let note = self.note.map(|(said, role)| (format!(" {said}"), role));
        if self.is_open {
            let note = note.map_or_else(String::new, |(said, _)| said);
            let said = format!("{PAD}{}{note}{PAD}", self.word);
            return vec![Span::styled(said, on_cap(paint))];
        }
        let word = match self.is_quiet {
            true => self.word.fg(paint.label()),
            false => self.word.fg(paint.role(Role::Text)),
        };
        let word = [word].into_iter();
        let word = word.chain(note.map(|(said, role)| said.fg(paint.role(role))));
        if !with_key {
            return word.collect();
        }
        let works = screen.page() == Some(Page::Profiles);
        let key = self.key.filter(|_| works).unwrap_or_default();
        let before = format!("{key:<width$}", width = PAD.len()).fg(paint.label());
        [before]
            .into_iter()
            .chain(word)
            .chain([PAD.into()])
            .collect()
    }
}
