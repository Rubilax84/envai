//! Which of envai's pages is open: what a skin that has them as tabs in its
//! header is told, in place of all that a mode holds.

use super::{Mode, Stands};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    /// The main screen.
    Profiles,
    Rooms,
    Limits,
    Quarantine,
}

impl Page {
    /// Also behind what is asked or chosen over it. None for a page that
    /// belongs to none of these, as the settings do.
    pub(super) fn of(mode: &Mode) -> Option<Self> {
        match mode {
            Mode::Browse
            | Mode::Skins(_)
            | Mode::Details(_)
            | Mode::Type(..)
            | Mode::Confirm(_)
            | Mode::Pick(_)
            | Mode::Talk(_)
            | Mode::Groups(_)
            | Mode::Board(_)
            | Mode::Watch(_)
            | Mode::Offer(_) => Some(Self::Profiles),
            Mode::Usage(_) => Some(Self::Limits),
            Mode::Quarantine(_) => Some(Self::Quarantine),
            Mode::Rooms(_) | Mode::Decision(_) | Mode::Reopen(_) => Some(Self::Rooms),
            Mode::Keys(_) => None,
            Mode::Settings(open) => {
                let over = open.over.as_deref()?;
                (over.stands() != Stands::Dialog)
                    .then(|| Self::of(over))
                    .flatten()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dashboard::skin::drawn::board;
    use crate::ui::dashboard::{Depth, SKINS, Settings};

    #[test]
    fn a_page_is_told_also_behind_what_stands_over_it() {
        let of = |name| Page::of(&board(name, SKINS[0], Depth::None).mode);
        for (page, names) in [
            (
                Some(Page::Profiles),
                &[
                    "browse",
                    "skins",
                    "details",
                    "type-name",
                    "confirm-remove",
                    "talks",
                    "board",
                    "offer",
                ][..],
            ),
            (Some(Page::Limits), &["usage"]),
            (Some(Page::Quarantine), &["quarantine"]),
            (
                Some(Page::Rooms),
                &["rooms", "room-decision", "room-reopen"],
            ),
            (
                None,
                &["keys", "settings", "settings-loosens", "pick", "groups"],
            ),
        ] {
            for name in names {
                assert_eq!(of(name), page, "{name}");
            }
        }
    }

    #[test]
    fn what_the_settings_open_in_their_own_place_is_told_by_itself() {
        let over = |mode| {
            let mut settings = Settings::default();
            settings.over = Some(Box::new(mode));
            Page::of(&Mode::Settings(settings))
        };
        assert_eq!(over(Mode::Usage(0)), Some(Page::Limits));
        assert_eq!(
            over(Mode::Type(super::super::Field::Name, "a".into())),
            None
        );
    }
}
