//! What stands where in the list of rooms: a room and the reviews opened of it
//! are one chain, kept together in the group its newest room belongs to.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::time::SystemTime;

use crate::core::room::list::{Details, Phase, RoomSummary};
use crate::core::utc::unix_seconds;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Open,
    Awaiting,
    Today,
    Week,
    Older,
    Unreadable,
}

impl Group {
    fn of(row: &RoomSummary, now: SystemTime) -> Self {
        const DAY: u64 = 24 * 60 * 60;
        match row.phase() {
            Phase::Open => Self::Open,
            Phase::Awaiting => Self::Awaiting,
            Phase::Unreadable => Self::Unreadable,
            Phase::Closed => {
                let at = row
                    .details
                    .as_ref()
                    .ok()
                    .and_then(Details::moved_at)
                    .unwrap_or_default();
                let age = (unix_seconds(now) as u64).saturating_sub(at);
                if age < DAY {
                    Self::Today
                } else if age < 7 * DAY {
                    Self::Week
                } else {
                    Self::Older
                }
            }
        }
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Awaiting => "awaiting summary",
            Self::Today => "today",
            Self::Week => "this week",
            Self::Older => "older",
            Self::Unreadable => "unreadable",
        }
    }

    pub(super) fn folds(self) -> bool {
        matches!(self, Self::Week | Self::Older)
    }
}

/// One line a key can stand on.
pub(super) enum Item<'a> {
    /// A group that folds, how many rooms it has, and whether it is open.
    Fold(Group, usize, bool),
    Room {
        group: Group,
        room: &'a RoomSummary,
        /// It stands under the newest room of its chain.
        is_earlier: bool,
    },
}

/// The rooms by group, the newest chain of each first. `is_open` tells of a
/// group that folds, by the rooms in it.
pub(super) fn arranged(
    rows: &[RoomSummary],
    now: SystemTime,
    is_open: impl Fn(Group, &[&RoomSummary]) -> bool,
) -> Vec<Item<'_>> {
    let chains = chains(rows);
    let group = |chain: &Vec<&RoomSummary>| Group::of(chain[0], now);
    let mut items = Vec::new();
    for part in chains.chunk_by(|a, b| group(a) == group(b)) {
        let group = group(&part[0]);
        if group.folds() {
            let rooms = part.concat();
            let is_open = is_open(group, &rooms);
            items.push(Item::Fold(group, rooms.len(), is_open));
            if !is_open {
                continue;
            }
        }
        for chain in part {
            let rooms = chain.iter().enumerate();
            items.extend(rooms.map(|(n, room)| Item::Room {
                group,
                room,
                is_earlier: n > 0,
            }));
        }
    }
    items
}

/// Each chain with its newest room first. A room that cannot be read does not
/// say whose review it is and stands alone; the others of its chain, and those
/// of a chain with a room missing, still stand together.
fn chains(rows: &[RoomSummary]) -> Vec<Vec<&RoomSummary>> {
    let mut chains: BTreeMap<&str, Vec<(u32, &RoomSummary)>> = BTreeMap::new();
    let mut found = Vec::new();
    for row in rows {
        let Ok(details) = &row.details else {
            found.push(vec![row]);
            continue;
        };
        let (root, number) = match &details.review {
            Some(review) => (&review.root, review.number),
            None => (&row.name, 1),
        };
        chains.entry(root).or_default().push((number, row));
    }
    for mut chain in chains.into_values() {
        chain.sort_by_key(|(number, _)| Reverse(*number));
        found.push(chain.into_iter().map(|(_, row)| row).collect());
    }
    found.sort_by_key(|chain| chain[0].order());
    found
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, UNIX_EPOCH};

    use super::*;
    use crate::core::room::list::Link;
    use crate::core::room::turns::{Ending, State};

    const NOW: u64 = 1_800_000_000;
    const DAY: u64 = 86_400;

    fn over() -> State {
        State::Closed {
            scribe: 0,
            ending: Ending::Consensus,
            summary_due: false,
        }
    }

    fn row(name: &str, state: State, age: u64, review: Option<(&str, u32)>) -> RoomSummary {
        RoomSummary {
            name: name.into(),
            details: Ok(Details {
                topic: "t".into(),
                turn_limit: 5,
                members: vec!["a".into(), "b".into()],
                dropped: vec![],
                state,
                last_at: Some(NOW - age),
                left: None,
                from: None,
                has_summary: true,
                decision: None,
                count: 1,
                review: review.map(|(root, number)| Link {
                    root: root.into(),
                    number,
                    follows: String::new(),
                }),
                next: None,
            }),
        }
    }

    fn broken(name: &str) -> RoomSummary {
        RoomSummary {
            name: name.into(),
            details: Err("why".into()),
        }
    }

    /// `group`, then its rooms, an earlier one with a mark before it.
    fn shown(rows: &[RoomSummary], is_open: bool) -> Vec<String> {
        let now = UNIX_EPOCH + Duration::from_secs(NOW);
        let items = arranged(rows, now, |_, _| is_open);
        let said = items.iter().map(|item| match item {
            Item::Fold(group, count, _) => format!("{} {count}", group.label()),
            Item::Room {
                group,
                room,
                is_earlier,
            } => {
                let mark = if *is_earlier { "└" } else { "" };
                format!("{}: {mark}{}", group.label(), room.name)
            }
        });
        said.collect()
    }

    #[test]
    fn a_chain_stands_where_its_newest_room_does() {
        let turn = State::Turn {
            speaker: 0,
            round: 1,
        };
        let rows = [
            row("a", over(), 3 * DAY, None),
            // By its number, not by its name or its time.
            row("a.10", turn, 60, Some(("a", 10))),
            row("a.9", over(), 30, Some(("a", 9))),
            row("b", over(), 60, None),
            row("c", over(), 20 * DAY, None),
            row("c.2", over(), 120, Some(("c", 2))),
        ];
        assert_eq!(
            shown(&rows, false),
            [
                "open: a.10",
                "open: └a.9",
                "open: └a",
                "today: b",
                "today: c.2",
                "today: └c"
            ]
        );
    }

    #[test]
    fn a_folded_group_counts_the_rooms_of_its_chains() {
        let rows = [
            row("a", over(), 20 * DAY, None),
            row("a.2", over(), 3 * DAY, Some(("a", 2))),
            row("b", over(), 4 * DAY, None),
            row("c", over(), 20 * DAY, None),
        ];
        assert_eq!(shown(&rows, false), ["this week 3", "older 1"]);
        assert_eq!(
            shown(&rows, true),
            [
                "this week 3",
                "this week: a.2",
                "this week: └a",
                "this week: b",
                "older 1",
                "older: c"
            ]
        );
    }

    #[test]
    fn a_chain_with_a_room_missing_or_unreadable_hides_none() {
        let rows = [
            broken("a"),
            row("a.2", over(), 60, Some(("a", 2))),
            row("a.4", over(), 30, Some(("a", 4))),
            broken("b.2"),
            row("b", over(), 90, None),
            // Two rooms that both say they are the first review.
            row("c.2", over(), 100, Some(("c", 2))),
            row("d", over(), 100, Some(("c", 2))),
        ];
        let shown = shown(&rows, false);
        assert_eq!(
            shown,
            [
                "today: a.4",
                "today: └a.2",
                "today: b",
                "today: c.2",
                "today: └d",
                "unreadable: a",
                "unreadable: b.2"
            ]
        );
        assert_eq!(shown.len(), rows.len());
    }
}
