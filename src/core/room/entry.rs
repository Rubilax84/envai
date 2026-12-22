//! What a room is set up with, and each thing said in it.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use super::review::Review;
use crate::core::agent::AgentKind;
use crate::core::text::is_plain_name;

/// Who the person is in a room's log.
pub const PERSON: &str = "person";
/// Who is named for words said outside a terminal, as by an agent that runs
/// envai: no member can have this name.
pub const PROGRAM: &str = "a program, not the person";
/// The most one message holds, in bytes.
pub const MOST_TEXT: usize = 16 * 1024;
/// The fewest and most rounds a room may be given.
pub const ROUNDS: std::ops::RangeInclusive<u32> = 1..=20;
/// The fewest and most members a room may have.
pub const MEMBERS: std::ops::RangeInclusive<usize> = 2..=6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// What the others call it.
    pub name: String,
    /// The agent that speaks as it.
    pub agent: AgentKind,
}

/// What a room is opened with. It does not change afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    pub topic: String,
    /// In the order they speak in. The first writes the summary.
    pub members: Vec<Member>,
    pub rounds: u32,
    /// Minutes per turn, including the summary.
    #[serde(default = "default_turn_limit", deserialize_with = "read_minutes")]
    pub turn_limit: u32,
    /// Set where the room looks again at what an earlier one decided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
}

pub fn default_turn_limit() -> u32 {
    5
}

const LIMIT_ERROR: &str = "turn limit must be 1 to 20 minutes";

// Give negative or oversized numbers the same range error as 0 and 21.
fn read_minutes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    u32::deserialize(d).map_err(|_| serde::de::Error::custom(LIMIT_ERROR))
}

pub fn checked_turn_limit(minutes: u32) -> Result<u32, &'static str> {
    match minutes {
        1..=20 => Ok(minutes),
        _ => Err(LIMIT_ERROR),
    }
}

impl Setup {
    pub fn checked(self) -> Result<Self> {
        if self.topic.trim().is_empty() {
            bail!("a room needs a topic")
        }
        checked_size("topic", &self.topic)?;
        if !MEMBERS.contains(&self.members.len()) {
            bail!(
                "a room has {} to {} members",
                MEMBERS.start(),
                MEMBERS.end()
            )
        }
        if !ROUNDS.contains(&self.rounds) {
            bail!("a room has {} to {} rounds", ROUNDS.start(), ROUNDS.end())
        }
        checked_turn_limit(self.turn_limit).map_err(anyhow::Error::msg)?;
        for (at, member) in self.members.iter().enumerate() {
            checked_name(&member.name)?;
            // Files named after members must differ on a disk that ignores case.
            let name = member.name.to_lowercase();
            if name == PERSON {
                bail!("{PERSON} is the person's name in a room, not a member's")
            }
            if self.members[..at]
                .iter()
                .any(|m| m.name.to_lowercase() == name)
            {
                bail!("two members are called {}", member.name)
            }
        }
        let review = self.review.map(Review::checked).transpose()?;
        Ok(Self { review, ..self })
    }

    pub fn member(&self, name: &str) -> Option<usize> {
        self.members.iter().position(|m| m.name == name)
    }
}

/// A name a room or a member may have: one word that cannot pass for another.
pub fn checked_name(name: &str) -> Result<&str> {
    match is_plain_name(name) {
        true => Ok(name),
        false => bail!(
            "'{name}' cannot be a name here: up to 24 letters, digits, '-', '_' or '.', \
             Latin and other letters not mixed"
        ),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A member's turn.
    Say,
    /// The person's words, between turns.
    Human,
    /// Words between turns that no terminal was seen for.
    Program,
    /// What the room came to, written once it closed.
    Summary,
    /// A member removed by the watcher, with the reason in text.
    Dropped,
}

/// Where a member stands after its turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stance {
    /// It would settle on what the room has come to.
    Agree,
    /// It would settle on it with what it adds now, which the others have
    /// not weighed yet.
    Amend,
    /// It holds something against it.
    Object,
    /// It is still thinking or adds an idea.
    Open,
}

impl Stance {
    pub fn parse(said: &str) -> Result<Self> {
        match said {
            "agree" => Ok(Stance::Agree),
            "amend" => Ok(Stance::Amend),
            "object" => Ok(Stance::Object),
            "open" => Ok(Stance::Open),
            _ => bail!("stance is agree, amend, object or open, not '{said}'"),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Stance::Agree => "agrees",
            Stance::Amend => "agrees with a change",
            Stance::Object => "objects",
            Stance::Open => "open",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// From 1, one more for each entry.
    pub id: u64,
    /// Unix seconds.
    pub at: u64,
    pub from: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stance: Option<Stance>,
    pub text: String,
}

/// A message's text as a room keeps it: not empty, not too long.
pub fn checked_text(text: &str) -> Result<&str> {
    checked_words("message", text)
}

/// The same for the text called `what`.
pub fn checked_words<'a>(what: &str, text: &'a str) -> Result<&'a str> {
    let text = text.trim();
    if text.is_empty() {
        bail!("the {what} is empty")
    }
    checked_size(what, text)?;
    Ok(text)
}

fn checked_size(what: &str, text: &str) -> Result<()> {
    if text.len() > MOST_TEXT {
        bail!(
            "the {what} is longer than it may be: it has {} bytes and may have {MOST_TEXT}",
            text.len()
        )
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(name: &str) -> Member {
        Member {
            name: name.into(),
            agent: AgentKind::Codex,
        }
    }

    fn setup(members: Vec<Member>, rounds: u32) -> Setup {
        Setup {
            turn_limit: 5,
            review: None,
            topic: "topic".into(),
            members,
            rounds,
        }
    }

    #[test]
    fn turn_limit_includes_both_endpoints() {
        assert!(checked_turn_limit(0).is_err());
        assert_eq!(checked_turn_limit(1), Ok(1));
        assert_eq!(checked_turn_limit(20), Ok(20));
        assert!(checked_turn_limit(21).is_err());
    }

    #[test]
    fn a_good_setup_passes() {
        let good = setup(vec![member("Клод"), member("Кодекс")], 6);
        assert!(good.checked().is_ok());
    }

    #[test]
    fn a_setup_is_refused_for_each_fault() {
        let two = || vec![member("a"), member("b")];
        let faults = [
            Setup {
                topic: " ".into(),
                ..setup(two(), 3)
            },
            Setup {
                topic: "x".repeat(MOST_TEXT + 1),
                ..setup(two(), 3)
            },
            setup(vec![member("a")], 3),
            setup((0..7).map(|n| member(&format!("m{n}"))).collect(), 3),
            setup(two(), 0),
            setup(two(), 21),
            setup(vec![member("a"), member("a")], 3),
            setup(vec![member("Клод"), member("клод")], 3),
            setup(vec![member("a"), member("Person")], 3),
            setup(vec![member("a"), member("../b")], 3),
            setup(vec![member("a"), member("wоrk")], 3),
            setup(vec![member("a"), member(PERSON)], 3),
        ];
        for fault in faults {
            assert!(fault.clone().checked().is_err(), "{fault:?}");
        }
    }

    #[test]
    fn a_message_is_trimmed_and_bounded() {
        assert_eq!(checked_text("  hi \n").unwrap(), "hi");
        assert!(checked_text(" \n ").is_err());
        assert!(checked_text(&"x".repeat(MOST_TEXT + 1)).is_err());
        assert!(checked_text(&"x".repeat(MOST_TEXT)).is_ok());
    }

    #[test]
    fn a_text_too_long_is_told_its_size_and_the_most_it_may_have() {
        let long = "ї".repeat(MOST_TEXT / 2 + 1);
        let topic = Setup {
            topic: long.clone(),
            ..setup(vec![member("a"), member("b")], 3)
        };
        let errors = [
            ("message", checked_text(&long).unwrap_err()),
            ("topic", topic.checked().unwrap_err()),
        ];
        for (what, error) in errors {
            let expected = format!(
                "the {what} is longer than it may be: it has 16386 bytes and may have 16384"
            );
            assert_eq!(error.to_string(), expected);
        }
    }

    #[test]
    fn a_setup_without_a_review_is_written_and_read_as_before_there_were_any() {
        let plain = setup(vec![member("a"), member("b")], 3);
        let before = concat!(
            r#"{"topic":"topic","members":[{"name":"a","agent":"codex"},"#,
            r#"{"name":"b","agent":"codex"}],"rounds":3,"turn_limit":5}"#
        );
        assert_eq!(serde_json::to_string(&plain).unwrap(), before);
        assert_eq!(serde_json::from_str::<Setup>(before).unwrap(), plain);
    }

    #[test]
    fn a_setup_is_refused_for_a_fault_in_its_review() {
        let of = |root: &str| Setup {
            review: Some(Review {
                root: root.into(),
                number: 2,
                follows: "r".into(),
                fact: "new".into(),
                asked: None,
                by: crate::core::room::review::By::Person,
            }),
            ..setup(vec![member("a"), member("b")], 3)
        };
        assert!(of("r").checked().is_ok());
        assert!(of("../r").checked().is_err());
    }

    #[test]
    fn stances_are_read_by_their_word_only() {
        assert_eq!(Stance::parse("agree").unwrap(), Stance::Agree);
        assert_eq!(Stance::parse("amend").unwrap(), Stance::Amend);
        assert_eq!(Stance::parse("object").unwrap(), Stance::Object);
        assert_eq!(Stance::parse("open").unwrap(), Stance::Open);
        assert!(Stance::parse("Agree").is_err());
    }
}
