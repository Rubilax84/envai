//! How far a page of lines is scrolled, where they do not all fit.

use std::cell::Cell;

use ratatui::crossterm::event::KeyCode;

/// Lines a page key moves it by.
const PAGE: usize = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Scroll {
    /// The first line shown. Drawing brings it back to the last that leaves
    /// no empty line.
    top: Cell<usize>,
}

impl Scroll {
    pub(super) fn press(&self, key: KeyCode) {
        let top = self.top.get();
        self.top.set(match key {
            KeyCode::Up => top.saturating_sub(1),
            KeyCode::Down => top.saturating_add(1),
            KeyCode::PageUp => top.saturating_sub(PAGE),
            KeyCode::PageDown => top.saturating_add(PAGE),
            KeyCode::Home => 0,
            KeyCode::End => usize::MAX,
            _ => top,
        });
    }

    /// The first line of `lines` in a place for `shown` of them.
    pub(super) fn held_to(&self, lines: usize, shown: usize) -> usize {
        let top = self.top.get().min(lines.saturating_sub(shown));
        self.top.set(top);
        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_held_to_the_last_line_that_leaves_none_empty() {
        let scroll = Scroll::default();
        scroll.press(KeyCode::Up);
        assert_eq!(scroll.held_to(9, 4), 0);
        scroll.press(KeyCode::PageDown);
        assert_eq!(scroll.held_to(9, 4), 5);
        scroll.press(KeyCode::Down);
        assert_eq!(scroll.held_to(9, 4), 5);
        scroll.press(KeyCode::Up);
        assert_eq!(scroll.held_to(9, 4), 4, "from the end, not from past it");
        scroll.press(KeyCode::Enter);
        assert_eq!(scroll.held_to(9, 4), 4);
        scroll.press(KeyCode::PageUp);
        assert_eq!(scroll.held_to(9, 4), 0);
        scroll.press(KeyCode::Down);
        assert_eq!(scroll.held_to(3, 4), 0, "all of it is in sight");
    }

    #[test]
    fn home_and_end_go_to_its_ends_and_no_key_after_them_overflows() {
        let scroll = Scroll::default();
        for past in [KeyCode::End, KeyCode::Down, KeyCode::PageDown] {
            scroll.press(past);
        }
        assert_eq!(scroll.held_to(90, 4), 86);
        scroll.press(KeyCode::Home);
        assert_eq!(scroll.held_to(90, 4), 0);
    }
}
