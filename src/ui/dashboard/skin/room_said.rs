//! What a skin that shows the rooms on its main screen says of each: whose
//! turn it is where one is open, and what was decided where it is over.

use std::time::SystemTime;

use ratatui::text::Line;

use super::shapes::capitalised;
use crate::core::room::list::RoomSummary;
use crate::ui::ago;
use crate::ui::dashboard::rooms::waits;

pub(super) const TITLE: &str = "rooms";
const UNREADABLE: &str = "cannot be read";

/// What a line under a room's name is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Somebody is waited for.
    Waits,
    Decision,
    Quiet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RoomSaid<'a> {
    pub name: &'a str,
    pub waits: bool,
    /// When it was last written in; nothing where that cannot be read.
    pub last: String,
    pub lines: Vec<(Kind, String)>,
}

impl<'a> RoomSaid<'a> {
    pub(super) fn of(room: &'a RoomSummary, now: SystemTime) -> Self {
        let waits = waits(room);
        let (last, lines) = match &room.details {
            Err(_) => (String::new(), vec![(Kind::Quiet, UNREADABLE.to_owned())]),
            Ok(details) => {
                let status = capitalised(&details.status());
                let lines = match &details.decision {
                    _ if waits => vec![(Kind::Waits, status)],
                    Some(decision) => {
                        vec![(Kind::Decision, decision.clone()), (Kind::Quiet, status)]
                    }
                    None => vec![(Kind::Quiet, status)],
                };
                (ago::last_message(details.moved_at(), now), lines)
            }
        };
        Self {
            name: &room.name,
            waits,
            last,
            lines,
        }
    }
}

/// In the order of the rooms page.
pub(super) fn newest_first(rooms: &[RoomSummary]) -> Vec<&RoomSummary> {
    let mut rooms: Vec<_> = rooms.iter().collect();
    rooms.sort_by_key(|room| room.order());
    rooms
}

/// The `lines` of as many of them as `height` holds whole, in the order of
/// their page, with a line of air between two.
pub(super) fn whole_ones(
    rooms: &[RoomSummary],
    now: SystemTime,
    height: usize,
    lines: impl Fn(RoomSaid) -> Vec<Line<'static>>,
) -> Vec<Line<'static>> {
    let mut all = Vec::new();
    for room in newest_first(rooms) {
        let own = lines(RoomSaid::of(room, now));
        let air = usize::from(!all.is_empty());
        if all.len() + air + own.len() > height {
            break;
        }
        all.extend(std::iter::repeat_n(Line::default(), air));
        all.extend(own);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::super::SKINS;
    use super::super::drawn::board;
    use super::*;
    use crate::ui::dashboard::Depth;

    #[test]
    fn a_room_says_whom_it_waits_for_or_what_it_decided_and_how_it_ended() {
        let board = board("at-work", SKINS[0], Depth::None);
        let rooms = board.seen.rooms.rows.clone().unwrap();
        let find = |name| rooms.iter().find(|room| room.name == name).unwrap();
        let said = |room: &RoomSummary| {
            let said = RoomSaid::of(room, board.seen.now);
            (said.waits, said.lines)
        };
        let waiting = "Waiting on Lin · round 2".to_owned();
        let mut open = find("search").clone();
        assert_eq!(said(&open), (true, vec![(Kind::Waits, waiting.clone())]));
        // A room gone on with has the decision it had: not what it waits for.
        open.details.as_mut().unwrap().decision = Some("Exact first".into());
        assert_eq!(said(&open), (true, vec![(Kind::Waits, waiting)]));

        let mut over = find("naming.2").clone();
        let ended = (Kind::Quiet, "Everyone agreed".to_owned());
        let decided = "Call it perch, as nest is taken.".to_owned();
        let both = vec![(Kind::Decision, decided), ended.clone()];
        assert_eq!(said(&over), (false, both));
        assert_eq!(RoomSaid::of(&over, board.seen.now).last, "1 h ago");
        over.details.as_mut().unwrap().decision = None;
        assert_eq!(said(&over), (false, vec![ended]));

        over.details = Err("broken".into());
        let unreadable = (Kind::Quiet, UNREADABLE.to_owned());
        assert_eq!(said(&over), (false, vec![unreadable]));
        assert_eq!(RoomSaid::of(&over, board.seen.now).last, "");
    }

    #[test]
    fn the_rooms_that_wait_come_first() {
        let board = board("at-work", SKINS[0], Depth::None);
        let rooms = board.seen.rooms.rows.clone().unwrap();
        let order = newest_first(&rooms);
        assert_eq!(order.len(), rooms.len());
        let waits: Vec<_> = order
            .iter()
            .map(|room| RoomSaid::of(room, board.seen.now).waits)
            .collect();
        assert_eq!(&waits[..3], [true, true, false]);
    }

    #[test]
    fn as_many_rooms_are_said_as_the_lines_hold_whole() {
        let board = board("at-work", SKINS[0], Depth::None);
        let rooms = board.seen.rooms.rows.clone().unwrap();
        let first = newest_first(&rooms)[0].name.clone();
        let of = |height| {
            let two = |said: RoomSaid| vec![Line::from(said.name.to_owned()), "more".into()];
            let lines = whole_ones(&rooms, board.seen.now, height, two);
            lines.iter().map(Line::to_string).collect::<Vec<_>>()
        };
        assert!(of(0).is_empty());
        assert!(of(1).is_empty(), "none is cut");
        assert_eq!(of(2), [first.as_str(), "more"]);
        assert_eq!(of(4).len(), 2, "with the air there are five");
        let two = of(5);
        assert_eq!((two.len(), two[2].as_str()), (5, ""), "air between two");
        assert_eq!(of(100).len(), rooms.len() * 3 - 1, "and none at the end");
    }
}
