//! The skins to choose from. The whole screen is drawn in the one the
//! selection is on, scrolled by a count of its own: what the dashboard wears
//! and shows is not touched, so there is nothing to put back when the person
//! leaves it as it was.

use std::cell::Cell;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::next::Next;
use super::panel::{Panel, WIDTH, bar};
use super::skin::Look;
use super::tones::Role;
use super::{Action, Mode};

pub(super) const KEY: char = ',';

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinPicker {
    /// The dashboard's own, in the selected skin.
    pub(super) look: Look,
    pub(super) scroll: Cell<u16>,
}

impl SkinPicker {
    /// Opens on the skin that is worn, with the details where they stand.
    pub(super) fn of(worn: Look, scroll: u16) -> Self {
        Self {
            look: worn,
            scroll: Cell::new(scroll),
        }
    }

    pub(super) fn press(self, key: KeyCode) -> Next {
        let (at, last) = (self.look.at(), self.look.skins().len() - 1);
        match key {
            KeyCode::Esc | KeyCode::Char('q') => Next::default(),
            KeyCode::Enter => Next::act(Action::Wear(self.look.skin)),
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') => self.on(at.saturating_sub(1)),
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') => self.on((at + 1).min(last)),
            _ => Next::to(Mode::Skins(self)),
        }
    }

    fn on(self, at: usize) -> Next {
        let look = self.look.wearing(self.look.skins()[at]);
        Next::to(Mode::Skins(Self { look, ..self }))
    }

    pub(super) fn draw(&self, frame: &mut Frame, body: Rect) {
        let (look, at) = (&self.look, self.look.at());
        let paint = &look.paint;
        let accent = paint.role(Role::Accent);
        let skins = look.skins();
        let names = skins.iter().map(|skin| skin.name.chars().count());
        let widest = names.max().unwrap_or(0);
        let panel = Panel {
            title: " Skins ".into(),
            colour: accent,
            paint,
            width: WIDTH,
            head: Vec::new(),
            each: 1,
            rows: skins.len(),
            selected: at,
        };
        panel.draw(frame, body, |n, _| {
            let name = format!(" {:widest$}  ", skins[n].name);
            let name = match n == at {
                true => name.fg(paint.role(Role::Bright)).bold(),
                false => name.into(),
            };
            let about = skins[n].about.fg(paint.label());
            vec![Line::from(vec![bar(n == at, accent, look), name, about])]
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dashboard::skin::drawn::{BOTH, board, draw, rows};
    use crate::ui::dashboard::{Dashboard, Depth};

    const SIZE: (u16, u16) = (100, 30);

    /// The main screen in the first skin, after these keys.
    fn after(keys: &[KeyCode]) -> Dashboard {
        let mut board = board("browse", BOTH[0], Depth::True);
        for key in keys {
            assert_eq!(board.press(*key), None, "{key:?}");
        }
        board
    }

    const OPEN: KeyCode = KeyCode::Char(KEY);

    fn on(board: &Dashboard) -> &'static str {
        match &board.mode {
            Mode::Skins(open) => open.look.skin.name,
            mode => panic!("{mode:?}"),
        }
    }

    #[test]
    fn it_opens_on_the_worn_skin_and_moves_no_further_than_the_ends() {
        use KeyCode::{Char, Down, Left, Right, Up};
        let (first, last) = (BOTH[0].name, BOTH[1].name);
        assert_eq!(on(&after(&[OPEN])), first);
        for key in [Down, Right, Char('j')] {
            assert_eq!(on(&after(&[OPEN, key])), last, "{key:?}");
            assert_eq!(on(&after(&[OPEN, key, key])), last, "{key:?}");
        }
        for key in [Up, Left, Char('k')] {
            assert_eq!(on(&after(&[OPEN, key])), first, "{key:?}");
            assert_eq!(on(&after(&[OPEN, Down, key])), first, "{key:?}");
        }
        for key in [Char('x'), Char(KEY), KeyCode::PageDown] {
            assert_eq!(on(&after(&[OPEN, Down, key])), last, "{key:?}");
        }
        let mut worn = board("browse", BOTH[1], Depth::True);
        worn.press(OPEN);
        assert_eq!(on(&worn), last);
    }

    /// All but the dialog itself and the keys is as it would be worn.
    #[test]
    fn the_whole_screen_is_drawn_in_the_selected_skin() {
        for (keys, skin) in [(&[OPEN][..], BOTH[0]), (&[OPEN, KeyCode::Down], BOTH[1])] {
            let shown = draw(&after(keys), SIZE);
            let worn = draw(&board("browse", skin, Depth::True), SIZE);
            for y in 0..6 {
                for x in 0..SIZE.0 {
                    assert_eq!(shown[(x, y)], worn[(x, y)], "{skin:?} {x},{y}");
                }
            }
            let rows = rows(&shown).join("\n");
            for listed in BOTH {
                let bar = if *listed == skin {
                    skin.ornament.bar()
                } else {
                    " "
                };
                let line = format!("{bar} {}", listed.name);
                assert!(rows.contains(&line) && rows.contains(listed.about));
            }
        }
    }

    /// The details of the two are not equally long, so drawing one holds the
    /// scroll to another end.
    #[test]
    fn left_with_no_choice_everything_is_as_it_was() {
        for key in [KeyCode::Esc, KeyCode::Char('q')] {
            let mut board = after(&[KeyCode::PageDown; 9]);
            let before = draw(&board, SIZE);
            let scroll = board.rows.scroll.get();
            assert!(scroll > 0);
            for pressed in [OPEN, KeyCode::Down] {
                board.press(pressed);
                draw(&board, SIZE);
            }
            let Mode::Skins(open) = &board.mode else {
                panic!("{:?}", board.mode)
            };
            assert_ne!(open.scroll.get(), scroll);
            assert_eq!(board.press(key), None);
            assert_eq!(board.mode, Mode::Browse);
            assert_eq!(board.rows.scroll.get(), scroll);
            assert_eq!(draw(&board, SIZE), before);
        }
    }

    /// One that could not be kept is worn all the same, and that is said.
    #[test]
    fn the_chosen_skin_is_worn_and_is_to_be_kept() {
        for outcome in [Ok("kept".to_owned()), Err("not kept".to_owned())] {
            let mut board = board("browse", BOTH[0], Depth::Indexed);
            board.press(OPEN);
            board.press(KeyCode::Down);
            let action = board.press(KeyCode::Enter).unwrap();
            assert_eq!(action, Action::Wear(BOTH[1]));
            assert_eq!(board.look.skin, BOTH[0], "until it is carried out");
            board.answer(&action, outcome.clone());
            assert_eq!(board.mode, Mode::Browse);
            assert_eq!(board.look, Look::new(BOTH, BOTH[1], Depth::Indexed));
            assert_eq!(board.message, Some(outcome));
        }
    }

    #[test]
    fn what_was_asked_for_otherwise_changes_no_skin() {
        let mut board = after(&[]);
        let look = board.look;
        board.answer(&Action::Unuse, Ok(String::new()));
        assert_eq!(board.look, look);
    }

    #[test]
    fn a_look_put_on_while_the_skins_are_open_is_the_one_they_show() {
        let mut board = after(&[OPEN]);
        board.wear(Look::new(BOTH, BOTH[1], Depth::Indexed));
        assert_eq!(on(&board), BOTH[1].name);
        assert_eq!(board.look.paint.depth(), Depth::Indexed);
    }

    #[test]
    fn its_key_is_named_only_where_there_is_a_choice() {
        static ONE: &[&crate::ui::dashboard::Skin] = &[BOTH[0]];
        let mut board = after(&[]);
        let named = |board: &Dashboard| {
            let rows = rows(&draw(board, (200, 60))).join("\n");
            rows.contains(&format!("{KEY} skins"))
        };
        assert!(named(&board));
        board.wear(Look::new(ONE, ONE[0], Depth::True));
        assert!(!named(&board));
        board.press(OPEN);
        assert_eq!(on(&board), ONE[0].name, "it opens all the same");
    }
}
