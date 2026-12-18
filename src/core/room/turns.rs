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

/// Why a room closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// Every member agreed, one after another, for a whole round.
    Consensus,
    /// The rounds ran out first.
    OutOfRounds,
}

impl Ending {
    pub fn said(self) -> &'static str {
        match self {
            Ending::Consensus => "every member agreed",
            Ending::OutOfRounds => "the rounds ran out without full agreement",
        }
    }
}

/// The room as `entries` leave it. A person's words take no turn.
pub fn state(setup: &Setup, entries: &[Entry]) -> State {
    let members = setup.members.len().max(1);
    let said: Vec<&Entry> = entries.iter().filter(|e| e.kind == Kind::Say).collect();
    let summary_due = !entries.iter().any(|e| e.kind == Kind::Summary);
    let closed = |ending| State::Closed {
        ending,
        scribe: 0,
        summary_due,
    };
    let last_round = said.iter().rev().take(members);
    if said.len() >= members
        && last_round
            .into_iter()
            .all(|e| e.stance == Some(Stance::Agree))
    {
        return closed(Ending::Consensus);
    }
    if said.len() >= members * setup.rounds as usize {
        return closed(Ending::OutOfRounds);
    }
    State::Turn {
        speaker: said.len() % members,
        round: (said.len() / members) as u32 + 1,
    }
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

    use Stance::{Agree, Object, Open};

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
}
