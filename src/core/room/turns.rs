//! Whose turn it is in a room, and when the room is over: read from what was
//! said alone, so the rules hold the same for every agent that asks.

use super::entry::{Entry, Kind, Setup, Stance};

/// Where a room stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// The member at `speaker` (an index into the setup's members) speaks
    /// next, in `round`, counted from 1.
    Turn { speaker: usize, round: u32 },
    /// Nobody speaks any more. `scribe` still owes the summary while
    /// `summary_due` holds.
    Closed {
        ending: Ending,
        scribe: usize,
        summary_due: bool,
    },
}

impl State {
    /// The member whose turn it is, or who owes the summary; none once all
    /// is said.
    pub fn awaited(&self) -> Option<usize> {
        match *self {
            State::Turn { speaker, .. } => Some(speaker),
            State::Closed {
                scribe,
                summary_due: true,
                ..
            } => Some(scribe),
            State::Closed { .. } => None,
        }
    }
}

/// Why a room closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Every member agreed, one after another, for a whole round, on what
    /// all of them had read.
    Consensus,
    /// The rounds ran out first.
    OutOfRounds,
    TooFewLeft,
}

impl Ending {
    pub fn said(self) -> &'static str {
        match self {
            Ending::Consensus => "every member agreed",
            Ending::TooFewLeft => "too few members were left",
            Ending::OutOfRounds => "the rounds ran out without full agreement",
        }
    }
}

pub fn dropped(entries: &[Entry], name: &str) -> bool {
    entries
        .iter()
        .any(|e| e.kind == Kind::Dropped && e.from == name)
}

/// The room as `entries` leave it. A person's words take no turn, and a round
/// they came in the middle of settles nothing: who spoke before them agreed
/// without them. A room summed up already stays closed as it was.
pub fn state(setup: &Setup, entries: &[Entry]) -> State {
    // Project the rotation onto those still in it. Removing a member's
    // earlier turns also removes one slot per completed round.
    let active: Vec<usize> = setup
        .members
        .iter()
        .enumerate()
        .filter(|(_, m)| !dropped(entries, &m.name))
        .map(|(i, _)| i)
        .collect();
    let members = active.len();
    let summary_due = !entries.iter().any(|e| e.kind == Kind::Summary);
    let closed = |ending| State::Closed {
        ending,
        scribe: active.first().copied().unwrap_or_default(),
        summary_due: summary_due && members > 0,
    };
    if members < 2 {
        return closed(Ending::TooFewLeft);
    }
    let still_in = |e: &Entry| {
        e.kind == Kind::Say
            && (members == setup.members.len()
                || active.iter().any(|&i| setup.members[i].name == e.from))
    };
    let said: Vec<&Entry> = entries.iter().filter(|e| still_in(e)).collect();
    let settled = settled(&said, members);
    if settled && !interrupted(entries, members, still_in) {
        return closed(Ending::Consensus);
    }
    if said.len() >= members * setup.rounds as usize {
        return closed(Ending::OutOfRounds);
    }
    // An older envai, which did not mind the interruption, closed it.
    if settled && !summary_due {
        return closed(Ending::Consensus);
    }
    State::Turn {
        speaker: active[said.len() % members],
        round: (said.len() / members) as u32 + 1,
    }
}

/// Whether the last round settled it. The first of that round may have
/// changed something as it agreed, since all the others agreed after it; a
/// later one may not, since those before it never weighed the change.
fn settled(said: &[&Entry], members: usize) -> bool {
    let Some(at) = said.len().checked_sub(members) else {
        return false;
    };
    let (first, rest) = (said[at].stance, &said[at + 1..]);
    matches!(first, Some(Stance::Agree | Stance::Amend))
        && rest.iter().all(|e| e.stance == Some(Stance::Agree))
}

/// Whether the person spoke between the first and the last turn of the last
/// round. A program's words do not count: it is not asked to be agreed with.
fn interrupted(entries: &[Entry], members: usize, still_in: impl Fn(&Entry) -> bool) -> bool {
    let mut turns = 0;
    for entry in entries.iter().rev() {
        match entry.kind {
            Kind::Say if still_in(entry) => turns += 1,
            Kind::Human if turns > 0 => return true,
            _ => {}
        }
        if turns == members {
            break;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::Member;

    fn setup(rounds: u32) -> Setup {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Claude,
        };
        Setup {
            turn_limit: 5,
            review: None,
            topic: "t".into(),
            members: vec![member("a"), member("b"), member("c")],
            rounds,
        }
    }

    fn said(stances: &[Stance]) -> Vec<Entry> {
        stances
            .iter()
            .enumerate()
            .map(|(at, stance)| Entry {
                id: at as u64 + 1,
                at: 0,
                from: ["a", "b", "c"][at % 3].into(),
                kind: Kind::Say,
                stance: Some(*stance),
                text: "x".into(),
            })
            .collect()
    }

    fn entry(kind: Kind) -> Entry {
        Entry {
            id: 99,
            at: 0,
            from: "person".into(),
            kind,
            stance: None,
            text: "x".into(),
        }
    }

    use Stance::{Agree, Amend, Object, Open};

    #[test]
    fn a_room_waits_for_the_speaker_then_for_the_scribe_then_for_nobody() {
        let closed = |summary_due| State::Closed {
            ending: Ending::Consensus,
            scribe: 2,
            summary_due,
        };
        let turn = State::Turn {
            speaker: 1,
            round: 1,
        };
        assert_eq!(turn.awaited(), Some(1));
        assert_eq!(closed(true).awaited(), Some(2));
        assert_eq!(closed(false).awaited(), None);
    }

    #[test]
    fn the_first_member_opens_round_one() {
        let turn = state(&setup(3), &[]);
        assert_eq!(
            turn,
            State::Turn {
                speaker: 0,
                round: 1
            }
        );
    }

    #[test]
    fn turns_go_round_in_order() {
        let entries = said(&[Open, Object, Open, Open]);
        let turn = state(&setup(3), &entries);
        assert_eq!(
            turn,
            State::Turn {
                speaker: 1,
                round: 2
            }
        );
    }

    #[test]
    fn a_persons_words_take_no_turn() {
        let mut entries = said(&[Open]);
        entries.push(entry(Kind::Human));
        let turn = state(&setup(3), &entries);
        assert_eq!(
            turn,
            State::Turn {
                speaker: 1,
                round: 1
            }
        );
    }

    #[test]
    fn a_whole_round_of_agreement_closes_the_room() {
        let entries = said(&[Object, Agree, Agree, Agree]);
        let closed = state(&setup(5), &entries);
        let want = State::Closed {
            ending: Ending::Consensus,
            scribe: 0,
            summary_due: true,
        };
        assert_eq!(closed, want);
    }

    /// `stances` said in turn, with an entry of `kind` after the first `at`.
    fn with(stances: &[Stance], at: usize, kind: Kind) -> Vec<Entry> {
        let mut entries = said(stances);
        entries.insert(at, entry(kind));
        entries
    }

    fn consensus(summary_due: bool) -> State {
        State::Closed {
            ending: Ending::Consensus,
            scribe: 0,
            summary_due,
        }
    }

    #[test]
    fn a_round_the_person_spoke_in_the_middle_of_settles_nothing() {
        let agreed = [Object, Agree, Agree, Agree];
        for at in [2, 3] {
            let entries = with(&agreed, at, Kind::Human);
            let next = State::Turn {
                speaker: 1,
                round: 2,
            };
            assert_eq!(state(&setup(5), &entries), next, "{at}");
            let program = with(&agreed, at, Kind::Program);
            assert_eq!(state(&setup(5), &program), consensus(true), "{at}");
        }
        for at in [0, 1, 4] {
            let entries = with(&agreed, at, Kind::Human);
            assert_eq!(state(&setup(5), &entries), consensus(true), "{at}");
        }
    }

    #[test]
    fn once_every_member_agreed_after_the_persons_words_it_is_settled() {
        let turn = |more: &[Stance]| {
            let stances = [&[Agree, Agree, Agree], more].concat();
            state(&setup(5), &with(&stances, 1, Kind::Human))
        };
        assert!(matches!(turn(&[]), State::Turn { speaker: 0, .. }));
        assert_eq!(turn(&[Agree]), consensus(true));
        assert!(matches!(turn(&[Object]), State::Turn { speaker: 1, .. }));
    }

    #[test]
    fn the_rounds_run_out_whatever_the_person_says() {
        let entries = with(&[Agree, Agree, Agree], 1, Kind::Human);
        let closed = State::Closed {
            ending: Ending::OutOfRounds,
            scribe: 0,
            summary_due: true,
        };
        assert_eq!(state(&setup(1), &entries), closed);
        let summed_up = [entries, vec![entry(Kind::Summary)]].concat();
        let closed = State::Closed {
            ending: Ending::OutOfRounds,
            scribe: 0,
            summary_due: false,
        };
        assert_eq!(state(&setup(1), &summed_up), closed, "for the same reason");
    }

    #[test]
    fn a_room_summed_up_before_the_person_was_waited_for_stays_closed() {
        let mut entries = with(&[Agree, Agree, Agree], 2, Kind::Human);
        entries.push(entry(Kind::Summary));
        assert_eq!(state(&setup(5), &entries), consensus(false));
    }

    #[test]
    fn agreement_short_of_a_whole_round_does_not() {
        let entries = said(&[Object, Agree, Agree]);
        let turn = state(&setup(5), &entries);
        assert_eq!(
            turn,
            State::Turn {
                speaker: 0,
                round: 2
            }
        );
    }

    #[test]
    fn one_objection_in_the_last_round_keeps_it_open() {
        let entries = said(&[Agree, Object, Agree]);
        let turn = state(&setup(5), &entries);
        assert_eq!(
            turn,
            State::Turn {
                speaker: 0,
                round: 2
            }
        );
    }

    #[test]
    fn a_change_is_settled_only_once_every_other_member_agreed_after_it() {
        let turn = |stances: &[Stance]| state(&setup(5), &said(stances));
        let open = [
            vec![Agree, Agree, Amend],
            vec![Agree, Amend, Agree],
            vec![Agree, Amend, Amend, Agree],
            vec![Object, Agree, Agree, Amend, Agree],
        ];
        for stances in open {
            assert!(matches!(turn(&stances), State::Turn { .. }), "{stances:?}");
        }
        for stances in [
            vec![Amend, Agree, Agree],
            vec![Agree, Agree, Amend, Agree, Agree],
        ] {
            assert!(
                matches!(turn(&stances), State::Closed { .. }),
                "{stances:?}"
            );
        }
    }

    #[test]
    fn the_rounds_running_out_close_it_without_agreement() {
        let entries = said(&[Open, Object, Open, Object, Open, Object]);
        let closed = state(&setup(2), &entries);
        let want = State::Closed {
            ending: Ending::OutOfRounds,
            scribe: 0,
            summary_due: true,
        };
        assert_eq!(closed, want);
    }

    #[test]
    fn agreement_in_the_last_round_counts_as_consensus() {
        let entries = said(&[Open, Object, Open, Agree, Agree, Agree]);
        let closed = state(&setup(2), &entries);
        assert!(matches!(
            closed,
            State::Closed {
                ending: Ending::Consensus,
                ..
            }
        ));
    }

    #[test]
    fn the_summary_once_written_is_no_longer_due() {
        let mut entries = said(&[Agree, Agree, Agree]);
        entries.push(entry(Kind::Summary));
        let closed = state(&setup(2), &entries);
        let want = State::Closed {
            ending: Ending::Consensus,
            scribe: 0,
            summary_due: false,
        };
        assert_eq!(closed, want);
    }

    fn removed(name: &str) -> Entry {
        Entry {
            from: name.into(),
            ..entry(Kind::Dropped)
        }
    }

    #[test]
    fn mid_round_drop_skips_the_seat_and_earlier_votes() {
        let setup = setup(3);
        let mut log = said(&[Open, Object, Open, Agree]);
        log.push(removed("b"));
        assert_eq!(
            state(&setup, &log),
            State::Turn {
                speaker: 2,
                round: 2
            }
        );
        log.push(Entry {
            from: "c".into(),
            ..said(&[Agree]).remove(0)
        });
        assert_eq!(state(&setup, &log), consensus(true));
        log.insert(5, entry(Kind::Human));
        assert_eq!(
            state(&setup, &log),
            State::Turn {
                speaker: 0,
                round: 3
            }
        );
    }

    #[test]
    fn first_remaining_member_writes_even_an_overdue_summary() {
        let setup = setup(2);
        let mut log = vec![removed("a")];
        assert_eq!(
            state(&setup, &log),
            State::Turn {
                speaker: 1,
                round: 1
            }
        );
        log.extend(said(&[Open, Agree, Agree]).into_iter().skip(1));
        let due = State::Closed {
            ending: Ending::Consensus,
            scribe: 1,
            summary_due: true,
        };
        assert_eq!(state(&setup, &log), due);
        let mut agreed = said(&[Agree, Agree, Agree]);
        assert_eq!(state(&setup, &agreed), consensus(true));
        agreed.push(removed("a"));
        assert_eq!(state(&setup, &agreed), due);
        agreed.push(removed("b"));
        assert_eq!(
            state(&setup, &agreed),
            State::Closed {
                ending: Ending::TooFewLeft,
                scribe: 2,
                summary_due: true
            }
        );
        agreed.push(removed("c"));
        let over = state(&setup, &agreed);
        assert_eq!(over.awaited(), None);
        assert!(matches!(
            over,
            State::Closed {
                ending: Ending::TooFewLeft,
                ..
            }
        ));
    }
}
