//! Which entries of a list are in sight where it has only so many lines. It
//! is told by the selection alone: nothing is kept from one draw to the next.

use std::ops::Range;

/// Entries of one height, with a line of air between them where all of them
/// fit even so. Where they do not all fit, a last line is kept to say how many
/// are left out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct InSight {
    /// Lines of an entry.
    lines: u16,
    count: usize,
    air: u16,
    shown: Range<usize>,
}

/// Which `fit` of `count` entries are in sight, no more than there are: the
/// selected one is in the middle of them, but where the list begins or ends.
pub(super) fn in_the_middle(fit: usize, count: usize, selected: usize) -> Range<usize> {
    let before = selected.saturating_sub(fit / 2);
    let first = before.min(count - fit);
    first..first + fit
}

impl InSight {
    /// Of `count` entries as many as `room` lines hold, one at the least, as
    /// `in_the_middle` has them.
    pub(super) fn fitting(lines: u16, room: u16, count: usize, selected: usize) -> Self {
        let all_fit = |air| count * usize::from(lines + air) <= usize::from(room + air);
        let fit = match all_fit(0) {
            true => count,
            false => usize::from(room.saturating_sub(1) / lines).max(1),
        };
        Self {
            lines,
            count,
            air: u16::from(all_fit(1)),
            shown: in_the_middle(fit, count, selected),
        }
    }

    pub(super) fn shown(&self) -> Range<usize> {
        self.shown.clone()
    }

    pub(super) fn hides_some(&self) -> bool {
        self.shown.len() < self.count
    }

    /// The lines of the entries, and of the last one that tells of the rest.
    pub(super) fn height(&self) -> u16 {
        let entries = self.shown.len() as u16 * (self.lines + self.air);
        entries.saturating_sub(self.air) + u16::from(self.hides_some())
    }

    /// Each entry in sight with the line it begins on, the first on 0.
    pub(super) fn rows(&self) -> impl Iterator<Item = (usize, u16)> {
        let step = self.lines + self.air;
        self.shown().zip((0..).map(move |n| n * step))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_stand_with_air_then_without_and_then_some_are_left_out() {
        // Four entries of three lines take 15 with air and 12 without.
        for (room, shown, air, height) in [
            (16, 4, 1, 15),
            (15, 4, 1, 15),
            (14, 4, 0, 12),
            (12, 4, 0, 12),
            (11, 3, 0, 10),
            (10, 3, 0, 10),
            (9, 2, 0, 7),
        ] {
            let sight = InSight::fitting(3, room, 4, 0);
            assert_eq!(sight.shown(), 0..shown, "{room}");
            assert_eq!((sight.air, sight.height()), (air, height), "{room}");
            assert_eq!(sight.hides_some(), shown < 4, "{room}");
            assert!(sight.height() <= room);
        }
    }

    #[test]
    fn the_selected_one_is_in_the_middle_but_at_the_ends() {
        let first = |room, selected| InSight::fitting(2, room, 40, selected).shown().start;
        for (selected, of_four, of_five) in [
            (0, 0, 0),
            (2, 0, 0),
            (3, 1, 1),
            (20, 18, 18),
            (37, 35, 35),
            (38, 36, 35),
            (39, 36, 35),
        ] {
            assert_eq!(first(9, selected), of_four, "{selected}");
            assert_eq!(first(11, selected), of_five, "{selected}");
        }
    }

    #[test]
    fn with_no_room_the_selected_one_is_still_there() {
        for room in [0, 1, 3, 4] {
            for selected in [0, 3, 6] {
                let sight = InSight::fitting(3, room, 7, selected);
                assert_eq!(sight.shown(), selected..selected + 1, "{room}");
            }
        }
    }

    #[test]
    fn a_list_of_nothing_takes_no_line() {
        let sight = InSight::fitting(3, 9, 0, 0);
        assert_eq!((sight.height(), sight.hides_some()), (0, false));
        assert_eq!(sight.rows().count(), 0);
    }

    #[test]
    fn an_entry_begins_where_the_one_over_it_ends() {
        let rows = |room| InSight::fitting(3, room, 3, 1).rows().collect::<Vec<_>>();
        assert_eq!(rows(11), [(0, 0), (1, 4), (2, 8)], "with air");
        assert_eq!(rows(9), [(0, 0), (1, 3), (2, 6)]);
        let cut = InSight::fitting(3, 7, 9, 5);
        assert_eq!(cut.rows().collect::<Vec<_>>(), [(4, 0), (5, 3)]);
    }

    #[test]
    fn those_in_the_middle_end_with_the_list() {
        assert_eq!(in_the_middle(4, 10, 0), 0..4);
        assert_eq!(in_the_middle(4, 10, 2), 0..4);
        assert_eq!(in_the_middle(4, 10, 3), 1..5);
        assert_eq!(in_the_middle(4, 10, 7), 5..9);
        assert_eq!(in_the_middle(4, 10, 9), 6..10);
        assert_eq!(in_the_middle(4, 4, 3), 0..4);
        assert_eq!(in_the_middle(1, 3, 1), 1..2);
        assert_eq!(in_the_middle(0, 0, 0), 0..0);
    }
}
