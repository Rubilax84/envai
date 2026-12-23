//! The selected profile's details as a page of their own, opened with `i`:
//! what stands beside the list in a skin that has them there, whole, and
//! scrolled where the screen is lower than it.

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Constraint, Layout, Rect};

use super::Mode;
use super::details::{self, more_lines};
use super::next::Next;
use super::screen::Screen;
use super::scroll::Scroll;
use super::view::clear;

/// The key that opens the page, and closes it.
pub(super) const KEY: char = 'i';

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetailsPage {
    scroll: Scroll,
}

impl DetailsPage {
    pub(super) fn press(self, key: KeyCode) -> Next {
        if matches!(key, KeyCode::Esc | KeyCode::Char('q' | KEY)) {
            return Next::default();
        }
        self.scroll.press(key);
        Next::to(Mode::Details(self))
    }

    pub(super) fn draw(&self, screen: &Screen, frame: &mut Frame, body: Rect) {
        clear(frame, body, &screen.look.paint);
        let height = details::height(screen, body.width);
        if height <= body.height {
            self.scroll.held_to(height.into(), body.height.into());
            return details::draw(screen, frame, body);
        }
        let parts = [Constraint::Min(0), Constraint::Length(1)];
        let [shown, last] = Layout::vertical(parts).areas(body);
        let top = self.scroll.held_to(height.into(), shown.height.into()) as u16;
        let whole = drawn_whole(screen, frame, Rect { height, ..body });
        for position in shown.positions() {
            let from = (position.x, position.y + top);
            frame.buffer_mut()[position] = whole[from].clone();
        }
        let hidden = height - shown.height - top;
        frame.render_widget(more_lines(hidden, &screen.look.paint), last);
    }
}

/// The details as they are where nothing of them is left out: drawn beside
/// the screen, which has fewer rows, and nothing of the screen is changed.
fn drawn_whole(screen: &Screen, frame: &mut Frame, area: Rect) -> Buffer {
    let mut beside = Buffer::empty(area);
    beside.set_style(area, screen.look.paint.ground());
    std::mem::swap(frame.buffer_mut(), &mut beside);
    details::draw(screen, frame, area);
    std::mem::swap(frame.buffer_mut(), &mut beside);
    beside
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode::{self, *};

    use super::*;
    use crate::ui::dashboard::skin::drawn::{board, draw, every_skin, rows};
    use crate::ui::dashboard::{Dashboard, Depth, SKINS};

    const SMALL: (u16, u16) = (80, 14);
    const TALL: (u16, u16) = (100, 60);

    fn opened(name: &str) -> Dashboard {
        let mut board = board(name, SKINS[0], Depth::None);
        assert_eq!(board.press(Char(KEY)), None);
        board
    }

    fn shown(board: &Dashboard, size: (u16, u16)) -> String {
        rows(&draw(board, size)).join("\n")
    }

    fn after(board: &mut Dashboard, key: KeyCode, times: usize) -> String {
        for _ in 0..times {
            assert_eq!(board.press(key), None, "{key:?}");
            shown(board, SMALL);
        }
        shown(board, SMALL)
    }

    #[test]
    fn its_key_opens_it_of_a_profile_and_of_nothing_else() {
        assert!(matches!(opened("browse").mode, Mode::Details(_)));
        for without in ["no-profiles", "never-started"] {
            assert_eq!(opened(without).mode, Mode::Browse, "{without}");
        }
    }

    #[test]
    fn esc_q_and_its_key_close_it_and_no_other_key_acts() {
        for key in [Esc, Char('q'), Char(KEY)] {
            let mut board = opened("browse");
            assert_eq!(board.press(key), None, "{key:?} leaves the page, not envai");
            assert_eq!(board.mode, Mode::Browse, "{key:?}");
        }
        for key in [Enter, Char('x'), Char('u'), Left, Home, Tab] {
            let mut board = opened("browse");
            let selected = board.rows.selected;
            assert_eq!(board.press(key), None, "{key:?}");
            assert_eq!(board.mode, Mode::Details(DetailsPage::default()), "{key:?}");
            assert_eq!(board.rows.selected, selected);
        }
    }

    #[test]
    fn it_has_the_details_whole_in_every_skin() {
        for skin in every_skin() {
            let mut board = board("running", skin, Depth::None);
            board.press(Char(KEY));
            let page = shown(&board, TALL).to_lowercase();
            for part in ["limits", "sessions", "where it applies", "setup", "add the"] {
                assert!(page.contains(part), "{skin:?} {part}\n{page}");
            }
            assert!(!page.contains("more line"), "{skin:?}\n{page}");
        }
    }

    #[test]
    fn a_page_that_says_there_is_no_more_has_its_last_line_in_every_skin() {
        for skin in every_skin() {
            let mut board = board("browse", skin, Depth::None);
            board.mode = Mode::Details(DetailsPage::default());
            let whole = |height| !shown(&board, (100, height)).contains("more line");
            let least = (20..60).find(|height| whole(*height)).unwrap();
            let last = "  Parents  ";
            let page = shown(&board, (100, least));
            assert!(shown(&board, TALL).contains(last));
            let after = page.lines().skip_while(|line| !line.contains(last));
            // What it means is under it.
            let meant = after.skip(1).any(|line| line.contains("CLAUDE.md"));
            assert!(meant, "{skin:?} {least}\n{page}");
        }
    }

    #[test]
    fn where_the_screen_is_low_it_scrolls_to_its_end_and_no_further() {
        let mut board = opened("running");
        let first = shown(&board, SMALL);
        assert!(first.contains("more line"), "{first}");
        assert_eq!(after(&mut board, Up, 1), first, "it is at its top");
        let next = after(&mut board, Down, 1);
        let line = |page: &str, n: usize| page.lines().nth(n).unwrap().to_owned();
        assert_eq!(line(&next, 3), line(&first, 4), "by one line");
        assert_eq!(after(&mut board, PageUp, 1), first);
        let last = after(&mut board, PageDown, 20);
        assert!(!last.contains("more line"), "{last}");
        let whole = shown(&opened("running"), TALL);
        let end = whole.lines().rev().find(|line| {
            let line = line.trim();
            !line.is_empty() && !line.contains("esc")
        });
        assert!(last.contains(end.unwrap().trim_end()), "{end:?}\n{last}");
        assert_eq!(after(&mut board, Down, 3), last, "it is at its end");
        assert_ne!(after(&mut board, Up, 1), last, "and goes back at once");
        assert_eq!(shown(&board, TALL), whole);
        assert_eq!(shown(&board, SMALL), first, "with room it went to its top");
    }

    #[test]
    fn what_stands_round_the_page_is_not_drawn_over() {
        let mut board = opened("running");
        let before = shown(&board, SMALL);
        let after = after(&mut board, PageDown, 2);
        let ends = |page: &str| {
            let lines: Vec<_> = page.lines().map(str::to_owned).collect();
            (lines[0].clone(), lines[lines.len() - 1].clone())
        };
        assert_eq!(ends(&before), ends(&after));
    }

    #[test]
    fn it_is_drawn_at_any_size() {
        for size in [(1, 1), (4, 3), (10, 4), (39, 9), (200, 60)] {
            shown(&opened("news"), size);
        }
    }
}
