//! What makes a room a review of an earlier one: which chain of rooms it
//! belongs to, the room it follows, and why it was opened.

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use super::entry::{checked_name, checked_words};
use super::floor::Voice;
use crate::core::recall::mask::mask_discussion;
use crate::core::scan::sha256;

/// The number of a chain's first review: the room it began with is 1.
pub const FIRST: u32 = 2;
/// The letters a room's name may have, as `is_plain_name` counts them.
const MOST_NAME: usize = 24;

/// Kept in the setup of a room that reviews another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    /// The room the chain began with.
    pub root: String,
    pub number: u32,
    /// The room before it in the chain.
    pub follows: String,
    /// What is new since then.
    pub fact: String,
    /// What the person asked for, as whoever opened the review tells it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asked: Option<String>,
    pub by: By,
}

/// Who opened a review.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// The person, at a terminal.
    Person,
    /// Whatever ran envai without one.
    Program,
}

impl From<Voice> for By {
    fn from(voice: Voice) -> Self {
        match voice {
            Voice::Person => By::Person,
            Voice::Program => By::Program,
        }
    }
}

/// Why a decision is to be looked at again.
#[derive(Debug, Clone)]
pub struct Reason {
    pub fact: String,
    pub asked: Option<String>,
    pub by: By,
}

impl Reason {
    /// As it may be kept, its texts trimmed.
    pub fn checked(self) -> Result<Self> {
        if self.by == By::Program && self.asked.is_none() {
            bail!("without a terminal a review needs --asked: what the person asked for")
        }
        let asked = self.asked.as_deref();
        let asked = asked.map(|text| checked_words("text of --asked", text));
        Ok(Self {
            asked: asked.transpose()?.map(Into::into),
            fact: checked_words("fact", &self.fact)?.into(),
            by: self.by,
        })
    }
}

impl Review {
    /// Its two texts with what looks like a secret masked, as every member
    /// reads them.
    pub fn masked(self) -> Self {
        Self {
            fact: mask_discussion(&self.fact),
            asked: self.asked.as_deref().map(mask_discussion),
            ..self
        }
    }

    pub fn checked(self) -> Result<Self> {
        checked_name(&self.root)?;
        checked_name(&self.follows)?;
        if self.number < FIRST {
            bail!("a review's number is {FIRST} or more, not {}", self.number)
        }
        let reason = Reason {
            fact: self.fact,
            asked: self.asked,
            by: self.by,
        };
        let Reason { fact, asked, by } = reason.checked()?;
        Ok(Self {
            fact,
            asked,
            by,
            ..self
        })
    }

    /// The name a room with this review has.
    pub fn name(&self) -> String {
        name_of(&self.root, self.number)
    }
}

/// The topic of a review: envai's own words alone. Why it was opened is
/// somebody's text, and is shown as such.
pub fn topic(root: &str) -> String {
    format!("A review of the room {root}. Read what was decided there before you speak.")
}

/// The name of the review `number` of the room `root`. Where the two do not
/// fit in a name, digits that stand for the whole root take the place of its
/// end: digits, since a name does not mix Latin letters with others.
pub fn name_of(root: &str, number: u32) -> String {
    let whole = format!("{root}.{number}");
    if whole.chars().count() <= MOST_NAME {
        return whole;
    }
    let end = format!("-{}.{number}", digits_of(root));
    let kept = MOST_NAME.saturating_sub(end.chars().count());
    let cut: String = root.chars().take(kept).collect();
    format!("{cut}{end}")
}

/// Six digits, the same for the same `root` every time.
fn digits_of(root: &str) -> String {
    let hash = sha256(root.as_bytes());
    let start = u32::from_str_radix(&hash[..8], 16).unwrap_or_default();
    format!("{:06}", start % 1_000_000)
}

/// The number `name` has as a review of `root`, if it has the form of one.
pub fn number_in(name: &str, root: &str) -> Option<u32> {
    let (_, number) = name.rsplit_once('.')?;
    let number = number.parse().ok()?;
    (number >= FIRST && name_of(root, number) == name).then_some(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::text::is_plain_name;

    fn review(by: By, asked: Option<&str>) -> Review {
        Review {
            root: "naming".into(),
            number: 2,
            follows: "naming".into(),
            fact: " a fact\n".into(),
            asked: asked.map(Into::into),
            by,
        }
    }

    #[test]
    fn a_name_that_fits_is_the_root_and_the_number() {
        assert_eq!(name_of("naming", 2), "naming.2");
        assert_eq!(name_of("naming.2", 2), "naming.2.2");
        let longest = "x".repeat(MOST_NAME - 2);
        assert_eq!(name_of(&longest, 9), format!("{longest}.9"));
        assert_ne!(name_of(&longest, 10), format!("{longest}.10"));
        assert!(is_plain_name(&longest) && !is_plain_name(&"x".repeat(MOST_NAME + 1)));
    }

    #[test]
    fn a_long_root_is_cut_and_told_apart_by_digits_in_any_alphabet() {
        for start in ["discussion-of-the-names", "обговорення-назв-команд"] {
            let (one, other) = (format!("{start}1"), format!("{start}2"));
            assert!(is_plain_name(&one), "{one}");
            for number in [2, 10, u32::MAX] {
                let name = name_of(&one, number);
                assert!(is_plain_name(&name), "{name}");
                assert!(name.ends_with(&format!(".{number}")), "{name}");
                assert_eq!(name, name_of(&one, number));
                assert_ne!(name, name_of(&other, number));
                assert_eq!(number_in(&name, &one), Some(number));
                assert_eq!(number_in(&name, &other), None);
            }
        }
        // Kept on the disk: another digest would lose the reviews there are.
        assert_eq!(
            name_of("discussion-of-the-names1", 2),
            "discussion-of-t-905000.2"
        );
    }

    #[test]
    fn a_number_is_read_only_from_the_name_that_number_gives() {
        assert_eq!(number_in("naming.2", "naming"), Some(2));
        assert_eq!(number_in("naming.2.3", "naming.2"), Some(3));
        for other in [
            "naming",
            "naming.1",
            "naming.02",
            "naming.+2",
            "naming.x",
            "naming.2.3",
            "naming2.2",
        ] {
            assert_eq!(number_in(other, "naming"), None, "{other}");
        }
    }

    #[test]
    fn a_review_is_refused_for_each_fault() {
        let good = || review(By::Person, None);
        assert_eq!(good().checked().unwrap().fact, "a fact");
        let faults = [
            Review {
                root: "../x".into(),
                ..good()
            },
            Review {
                follows: "../x".into(),
                ..good()
            },
            Review {
                number: 1,
                ..good()
            },
            Review {
                fact: " \n".into(),
                ..good()
            },
            Review {
                fact: "x".repeat(16 * 1024 + 1),
                ..good()
            },
            review(By::Person, Some(" ")),
            review(By::Program, None),
        ];
        for fault in faults {
            assert!(fault.clone().checked().is_err(), "{fault:?}");
        }
        assert!(review(By::Program, Some("look again")).checked().is_ok());
    }

    #[test]
    fn only_a_voice_at_a_terminal_is_the_person() {
        assert_eq!(By::from(Voice::Person), By::Person);
        assert_eq!(By::from(Voice::Program), By::Program);
    }

    #[test]
    fn the_topic_stays_whole_for_a_room_named_as_a_secret_is() {
        let topic = topic("token");
        assert_eq!(mask_discussion(&topic), topic);
    }
}
