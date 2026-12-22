//! The page of every key of the main screen, opened with `?`: what each does
//! now, in the words of `key_table`, under the selected profile, envai and
//! the screens. The three stand side by side where there is room for them.

use std::cell::Cell;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

use super::Mode;
use super::key_table::{self, Section};
use super::next::{Facts, Next};
use super::panel::Panel;
use super::screen::Screen;
use super::tones::Role;

/// The key that opens the page, and closes it.
pub(super) const KEY: char = '?';
/// Between two sections that stand side by side.
const APART: usize = 4;
/// Before a line, and after it, where the scroll bar may stand.
const EDGES: usize = 2;
const BORDERS: u16 = 2;
/// The columns of the screen a panel leaves free.
const FREE: u16 = 2;
/// Lines a page key moves it by.
const PAGE: usize = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AllKeys {
    /// The first line shown, where they do not all fit. Drawing brings it
    /// back to the last that leaves no empty line.
    top: Cell<usize>,
}

impl AllKeys {
    /// No key does here what it does on the main screen.
    pub(super) fn press(self, key: KeyCode) -> Next {
        let top = self.top.get();
        let top = match key {
            KeyCode::Esc | KeyCode::Char('q' | KEY) => return Next::default(),
            KeyCode::Up => top.saturating_sub(1),
            KeyCode::Down => top.saturating_add(1),
            KeyCode::PageUp => top.saturating_sub(PAGE),
            KeyCode::PageDown => top.saturating_add(PAGE),
            _ => top,
        };
        Next::to(Mode::Keys(Self {
            top: Cell::new(top),
        }))
    }
}

pub(super) fn draw(open: &AllKeys, screen: &Screen, frame: &mut Frame, body: Rect) {
    let width = usize::from(body.width.saturating_sub(FREE + BORDERS));
    let lines = page(screen, width.saturating_sub(EDGES));
    let shown = usize::from(body.height.saturating_sub(BORDERS));
    let top = open.top.get().min(lines.len().saturating_sub(shown));
    open.top.set(top);
    // A list is moved no further than its selected row needs.
    let last_shown = match top {
        0 => 0,
        top => top + shown - 1,
    };
    let widest = lines.iter().map(Line::width).max().unwrap_or(0) + EDGES;
    let panel = Panel {
        title: " Keys ".into(),
        colour: screen.look.paint.role(Role::Accent),
        paint: &screen.look.paint,
        width: u16::try_from(widest).unwrap_or(u16::MAX) + BORDERS,
        head: Vec::new(),
        rows: lines.len(),
        selected: last_shown,
    };
    panel.draw(frame, body, |n, _| {
        let mut line = lines[n].clone();
        line.spans.insert(0, Span::raw(" "));
        vec![line]
    });
}

/// The sections beside one another in `width`, else one under another.
fn page(screen: &Screen, width: usize) -> Vec<Line<'static>> {
    let facts = Facts::shown_on(screen);
    let sections = Section::ALL.map(|section| column(section, &facts));
    let columns = || sections.iter().filter(|(_, lines)| !lines.is_empty());
    let wide = columns().map(|(wide, _)| wide + APART).sum::<usize>();
    if wide.saturating_sub(APART) <= width {
        let highest = columns().map(|(_, lines)| lines.len()).max().unwrap_or(0);
        return (0..highest)
            .map(|n| beside(columns().map(|(wide, lines)| (*wide, lines.get(n)))))
            .collect();
    }
    let mut under = Vec::new();
    for (_, lines) in columns() {
        if !under.is_empty() {
            under.push(Line::raw(""));
        }
        under.extend(lines.iter().cloned());
    }
    under
}

/// One line of the page from the same line of each section.
fn beside<'a>(cells: impl Iterator<Item = (usize, Option<&'a Line<'static>>)>) -> Line<'static> {
    let mut whole = Line::default();
    let mut starts = 0;
    for (wide, line) in cells {
        whole.push_span(Span::raw(" ".repeat(starts - whole.width())));
        whole.extend(line.cloned().unwrap_or_default());
        starts += wide + APART;
    }
    whole
}

/// A section's heading and keys, and how wide they are; nothing where none
/// of its keys does anything.
fn column(section: Section, facts: &Facts) -> (usize, Vec<Line<'static>>) {
    let pairs = key_table::of(section, facts);
    let longest = |of: fn(&(&'static str, &'static str)) -> usize| pairs.iter().map(of).max();
    let Some(names) = longest(|(name, _)| name.chars().count()) else {
        return (0, Vec::new());
    };
    let (ornament, paint) = (facts.look.skin.ornament, &facts.look.paint);
    let keys: Vec<Line> = pairs
        .iter()
        .map(|(name, word)| Line::from(ornament.cap(&format!("{name:<names$}"), word, paint)))
        .collect();
    let heading = heading(section, facts);
    let wide = keys.iter().map(Line::width).max().unwrap_or(0);
    let wide = wide.max(heading.chars().count());
    let head = ornament.heading(&heading, u16::try_from(wide).unwrap_or(u16::MAX), paint);
    let lines: Vec<_> = head.into_iter().chain(keys).collect();
    let wide = lines.iter().map(Line::width).max().unwrap_or(0);
    (wide, lines)
}

fn heading(section: Section, facts: &Facts) -> String {
    match section {
        Section::Profile => match (facts.rows.current(), facts.rows.absent_selected()) {
            (Some(profile), _) => profile.name.clone(),
            (None, Some(kind)) => kind.agent().title().into(),
            (None, None) => String::new(),
        },
        Section::Envai => "envai".into(),
        Section::Screens => "screens".into(),
    }
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode::{self, *};

    use super::*;
    use crate::ui::dashboard::skin::drawn::{board, draw, every_skin, rows};
    use crate::ui::dashboard::{Dashboard, Depth, SKINS};

    fn opened(name: &str) -> Dashboard {
        let mut board = board(name, SKINS[0], Depth::None);
        assert_eq!(board.press(Char(KEY)), None);
        board
    }

    fn shown(board: &Dashboard, size: (u16, u16)) -> String {
        rows(&draw(board, size)).join("\n")
    }

    /// Each key a space before its word.
    fn said(board: &Dashboard, size: (u16, u16)) -> String {
        let page = shown(board, size);
        page.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    fn press(board: &mut Dashboard, key: KeyCode, size: (u16, u16)) -> String {
        assert_eq!(board.press(key), None, "{key:?}");
        shown(board, size)
    }

    #[test]
    fn only_esc_q_and_the_key_itself_close_it() {
        for key in [Esc, Char('q'), Char(KEY)] {
            let mut board = opened("browse");
            assert_eq!(board.press(key), None, "{key:?} leaves the page, not envai");
            assert_eq!(board.mode, Mode::Browse, "{key:?}");
        }
        let others = (' '..='~').filter(|c| !['q', KEY].contains(c)).map(Char);
        for key in others.chain([Enter, Tab, Backspace, Left, Right, Home, End]) {
            let mut board = opened("news");
            let selected = board.rows.selected;
            assert_eq!(board.press(key), None, "{key:?}");
            assert_eq!(board.mode, Mode::Keys(AllKeys::default()), "{key:?}");
            assert_eq!(board.rows.selected, selected, "{key:?}");
        }
    }

    #[test]
    fn the_sections_stand_beside_one_another_where_they_fit_and_else_under() {
        for skin in every_skin() {
            let mut board = opened("browse");
            board.wear(crate::ui::dashboard::Look::new(SKINS, skin, Depth::None));
            let heads = |width| {
                let rows = rows(&draw(&board, (width, 60)));
                let row = |part: &str| rows.iter().position(|row| row.contains(part));
                ["rename", "own login", "quarantine"].map(|part| row(part).unwrap())
            };
            let wide = heads(110);
            assert!(
                wide.iter().all(|row| row.abs_diff(wide[0]) < 5),
                "{skin:?} {wide:?}"
            );
            let narrow = heads(44);
            assert!(
                narrow[0] + 5 < narrow[1] && narrow[1] + 3 < narrow[2],
                "{skin:?} {narrow:?}"
            );
        }
    }

    #[test]
    fn on_a_small_screen_it_scrolls_and_no_further_than_its_end() {
        let size = (40, 12);
        let mut board = opened("browse");
        let first = shown(&board, size);
        assert!(
            first.contains("enter open") && !first.contains("rooms"),
            "{first}"
        );
        assert_eq!(press(&mut board, Up, size), first, "it is at its top");
        assert_ne!(press(&mut board, Down, size), first);
        assert_eq!(press(&mut board, Up, size), first);
        for _ in 0..9 {
            press(&mut board, PageDown, size);
        }
        let last = shown(&board, size);
        assert!(
            last.contains("rooms") && !last.contains("enter open"),
            "{last}"
        );
        assert_eq!(press(&mut board, PageDown, size), last, "it is at its end");
        assert_ne!(press(&mut board, PageUp, size), last);
        for _ in 0..9 {
            press(&mut board, PageUp, size);
        }
        assert_eq!(shown(&board, size), first);
        assert_eq!(
            press(&mut board, PageDown, (110, 40)),
            shown(&opened("browse"), (110, 40))
        );
    }

    #[test]
    fn it_names_whose_keys_they_are() {
        let page = said(&opened("browse"), (110, 40));
        for part in ["x remove", "o own login", "t board", ", settings", "q quit"] {
            assert!(page.contains(part), "{part}\n{page}");
        }
        assert!(!page.contains("upgrade"), "nothing is offered\n{page}");
        let none = said(&opened("no-profiles"), (110, 40));
        assert!(!none.contains("enter") && none.contains("n new"), "{none}");
        let absent = said(&opened("never-started"), (110, 40)).to_lowercase();
        assert!(
            absent.contains("enter start") && absent.contains("codex ─"),
            "{absent}"
        );
    }

    #[test]
    fn its_key_and_the_way_out_are_in_the_footer_of_every_skin_and_size() {
        for skin in every_skin() {
            for name in ["browse", "news", "failure", "no-profiles"] {
                for size in [(40, 12), (60, 14), (80, 24), (100, 30), (200, 60)] {
                    // One with wider keys than these has two lines of envai's.
                    if size.0 < 60 && !SKINS.contains(&skin) {
                        continue;
                    }
                    let board = board(name, skin, Depth::None);
                    let shown = said(&board, size);
                    let has = shown.contains("all keys") && shown.ends_with("quit");
                    assert!(has, "{skin:?} {name} at {size:?}\n{shown}");
                }
            }
        }
    }

    #[test]
    fn it_is_drawn_at_any_size() {
        for size in [(1, 1), (4, 3), (10, 4), (39, 9), (200, 60)] {
            shown(&opened("news"), size);
        }
    }
}
