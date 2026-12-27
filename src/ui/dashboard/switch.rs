//! The pages one key away from each other: which key opens which, and where
//! those keys work. The key, the bottom line and a skin's tabs all ask here.

use std::mem::discriminant;

use ratatui::crossterm::event::KeyCode;

use super::footer::Pair;
use super::{Mode, Quarantine, RoomsView, Seen, Settings, quarantine, settings};

/// As the bottom line of a page has them.
pub(super) const PAIR: Pair = ("R L ! ,", "pages");

/// The page of that key, as it opens.
pub(super) fn page_of(key: KeyCode, seen: &Seen) -> Option<Mode> {
    match key {
        KeyCode::Char('R') => Some(Mode::Rooms(RoomsView::new(seen))),
        KeyCode::Char('L') => Some(Mode::Usage(0)),
        KeyCode::Char(quarantine::KEY) => Some(Mode::Quarantine(Quarantine::default())),
        KeyCode::Char(settings::KEY) => Some(Mode::Settings(Settings::default())),
        _ => None,
    }
}

/// Whether the keys work there: not while something is typed, asked or
/// chosen, where a key means that.
pub(super) fn works_in(mode: &Mode) -> bool {
    match mode {
        Mode::Browse | Mode::Rooms(_) | Mode::Usage(_) | Mode::Details(_) | Mode::Board(_) => true,
        Mode::Quarantine(open) => open.asking.is_none(),
        Mode::Settings(open) => open.over.is_none(),
        Mode::Type(..)
        | Mode::Confirm(_)
        | Mode::Pick(_)
        | Mode::Talk(_)
        | Mode::Groups(_)
        | Mode::Keys(_)
        | Mode::Offer(_)
        | Mode::Watch(_)
        | Mode::Decision(_)
        | Mode::Reopen(_)
        | Mode::Skins(_) => false,
    }
}

/// Where `key` leads from `mode`. The page one is on stays as it is.
pub(super) fn from(mode: &Mode, key: KeyCode, seen: &Seen) -> Option<Mode> {
    let page = page_of(key, seen).filter(|_| works_in(mode))?;
    (discriminant(&page) != discriminant(mode)).then_some(page)
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode::Char;

    use super::*;
    use crate::ui::dashboard::skin::drawn::{board, draw, rows};
    use crate::ui::dashboard::{Depth, SKINS};

    const KEYS: [char; 4] = ['R', 'L', '!', ','];
    const PAGES: [&str; 6] = ["browse", "rooms", "usage", "details", "board", "quarantine"];

    #[test]
    fn each_page_is_a_key_away_from_every_other_and_esc_goes_to_the_main_screen() {
        for name in PAGES.into_iter().chain(["settings"]) {
            for key in KEYS {
                let mut board = board(name, SKINS[0], Depth::None);
                board.message = Some(Ok("said before".into()));
                let page = page_of(Char(key), &board.seen).unwrap();
                let is_there = discriminant(&page) == discriminant(&board.mode);
                let before = board.mode.clone();
                assert_eq!(board.press(Char(key)), None);
                if is_there {
                    assert_eq!(board.mode, before, "{name} {key} stays");
                    continue;
                }
                assert_eq!(board.mode, page, "{name} {key}");
                assert_eq!(board.message, None, "{name} {key}");
                board.press(KeyCode::Esc);
                assert_eq!(board.mode, Mode::Browse, "{name} {key}");
            }
        }
    }

    #[test]
    fn they_mean_nothing_new_while_something_is_typed_asked_or_chosen() {
        for name in [
            "type-name",
            "confirm-remove",
            "talks",
            "pick",
            "groups",
            "keys",
            "offer",
            "watch-off",
            "quarantine-restore",
            "room-decision",
            "room-reopen",
            "skins",
            "settings-loosens",
        ] {
            for key in KEYS {
                let board = board(name, SKINS[0], Depth::None);
                assert_eq!(from(&board.mode, Char(key), &board.seen), None, "{name}");
            }
        }
    }

    #[test]
    fn the_bottom_line_tells_of_them_on_a_page_where_they_work() {
        let told = |name| {
            let board = board(name, SKINS[0], Depth::None);
            let shown = rows(&draw(&board, (160, 40))).join("\n");
            shown.contains("R L ! , pages")
        };
        for name in PAGES.into_iter().chain(["settings"]) {
            assert_eq!(told(name), name != "browse", "{name}");
        }
        for name in ["talks", "keys", "quarantine-restore", "settings-loosens"] {
            assert!(!told(name), "{name}");
        }
    }
}
