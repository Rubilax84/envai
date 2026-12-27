//! The skins to choose from. The whole screen is drawn in the one the
//! selection is on: what the dashboard wears and shows is not touched, so there is nothing to put back when the person
//! leaves it as it was.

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkinPicker {
    /// The dashboard's own, in the selected skin.
    pub(super) look: Look,
}

impl SkinPicker {
    /// Opens on the skin that is worn.
    pub(super) fn of(worn: Look) -> Self {
        Self { look: worn }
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
        Next::to(Mode::Skins(Self { look }))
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
            keeps: 0,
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
    use crate::ui::dashboard::{Dashboard, Depth, Settings};

    const SIZE: (u16, u16) = (100, 30);

    /// The main screen in the first skin, after these keys.
    fn after(keys: &[KeyCode]) -> Dashboard {
        let mut board = board("browse", BOTH[0], Depth::True);
        for key in keys {
            assert_eq!(board.press(*key), None, "{key:?}");
        }
        board
    }

    /// The settings, which open on the skin, then the skins.
    const OPEN: [KeyCode; 2] = [KeyCode::Char(','), KeyCode::Enter];

    fn opened(keys: &[KeyCode]) -> Dashboard {
        after(&[&OPEN, keys].concat())
    }

    fn on(board: &Dashboard) -> &'static str {
        match board.mode.front() {
            Mode::Skins(open) => open.look.skin.name,
            mode => panic!("{mode:?}"),
        }
    }

    #[test]
    fn it_opens_on_the_worn_skin_and_moves_no_further_than_the_ends() {
        use KeyCode::{Char, Down, Left, Right, Up};
        let (first, last) = (BOTH[0].name, BOTH[1].name);
        assert_eq!(on(&opened(&[])), first);
        for key in [Down, Right, Char('j')] {
            assert_eq!(on(&opened(&[key])), last, "{key:?}");
            assert_eq!(on(&opened(&[key, key])), last, "{key:?}");
        }
        for key in [Up, Left, Char('k')] {
            assert_eq!(on(&opened(&[key])), first, "{key:?}");
            assert_eq!(on(&opened(&[Down, key])), first, "{key:?}");
        }
        for key in [Char('x'), Char(','), KeyCode::PageDown] {
            assert_eq!(on(&opened(&[Down, key])), last, "{key:?}");
        }
        let mut worn = board("browse", BOTH[1], Depth::True);
        for key in OPEN {
            worn.press(key);
        }
        assert_eq!(on(&worn), last);
    }

    /// All but the dialog itself and the keys is as it would be worn.
    #[test]
    fn the_whole_screen_is_drawn_in_the_selected_skin() {
        for (keys, skin) in [(&[][..], BOTH[0]), (&[KeyCode::Down], BOTH[1])] {
            let shown = draw(&opened(keys), SIZE);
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

    /// The details of the two are not equally long, and there is more room for
    /// them under the settings: the end of the scroll is another each time.
    #[test]
    fn left_with_no_choice_everything_is_as_it_was() {
        for key in [KeyCode::Esc, KeyCode::Char('q')] {
            let mut board = after(&[KeyCode::PageDown; 9]);
            let before = draw(&board, SIZE);
            let scroll = board.rows.scroll.get();
            assert!(scroll > 0);
            for pressed in [OPEN[0], OPEN[1], KeyCode::Down] {
                board.press(pressed);
                draw(&board, SIZE);
            }
            assert_eq!(board.press(key), None);
            assert_eq!(board.mode, Mode::Settings(Settings::default()));
            board.press(KeyCode::Esc);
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
            for key in OPEN {
                board.press(key);
            }
            board.press(KeyCode::Down);
            let action = board.press(KeyCode::Enter).unwrap();
            assert_eq!(action, Action::Wear(BOTH[1]));
            assert_eq!(board.look.skin, BOTH[0], "until it is carried out");
            board.answer(&action, outcome.clone());
            assert_eq!(board.mode, Mode::Settings(Settings::default()));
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
        let mut board = opened(&[]);
        board.wear(Look::new(BOTH, BOTH[1], Depth::Indexed));
        assert_eq!(on(&board), BOTH[1].name);
        assert_eq!(board.look.paint.depth(), Depth::Indexed);
    }

    #[test]
    fn where_there_is_one_skin_it_opens_all_the_same() {
        static ONE: &[&crate::ui::dashboard::Skin] = &[BOTH[0]];
        let mut board = after(&[]);
        board.wear(Look::new(ONE, ONE[0], Depth::True));
        for key in [OPEN[0], OPEN[1], KeyCode::Down] {
            board.press(key);
        }
        assert_eq!(on(&board), ONE[0].name);
    }
}
