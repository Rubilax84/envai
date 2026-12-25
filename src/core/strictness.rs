//! How much has to hold before an agent starts in a folder.

use std::fmt;
use std::str::FromStr;

use anyhow::{Error, bail};
use serde::{Deserialize, Serialize};

/// From the loosest on: what one asks, the next asks too.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "Written", into = "Written")]
pub enum Strictness {
    #[default]
    Off,
    /// Every guarantee envai makes.
    On,
    /// And nothing the agent starts runs outside the walls.
    Whole,
}

impl Strictness {
    pub const NAMES: [&str; 3] = ["off", "on", "whole"];

    pub fn is_on(self) -> bool {
        self != Self::Off
    }

    pub fn is_off(&self) -> bool {
        *self == Self::Off
    }

    pub fn is_whole(self) -> bool {
        self == Self::Whole
    }
}

impl fmt::Display for Strictness {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(Self::NAMES[*self as usize])
    }
}

impl FromStr for Strictness {
    type Err = Error;

    fn from_str(raw: &str) -> Result<Self, Error> {
        Ok(match raw {
            "off" | "false" | "no" | "0" => Self::Off,
            "on" | "true" | "yes" | "1" => Self::On,
            "whole" => Self::Whole,
            _ => bail!("expected off, on or whole, got '{raw}'"),
        })
    }
}

/// As the list of profiles keeps it: what was there before stays a yes or a
/// no, which an older envai reads; one that knows no `whole` refuses the list
/// rather than start something with less.
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum Written {
    Plain(bool),
    Named(Named),
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Named {
    Whole,
}

impl From<Written> for Strictness {
    fn from(written: Written) -> Self {
        match written {
            Written::Plain(false) => Self::Off,
            Written::Plain(true) => Self::On,
            Written::Named(Named::Whole) => Self::Whole,
        }
    }
}

impl From<Strictness> for Written {
    fn from(strictness: Strictness) -> Self {
        match strictness {
            Strictness::Whole => Self::Named(Named::Whole),
            other => Self::Plain(other.is_on()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_typed_shown_and_kept() {
        for (name, kept) in [("off", "false"), ("on", "true"), ("whole", "\"whole\"")] {
            let strictness: Strictness = name.parse().unwrap();
            assert_eq!(strictness.to_string(), name);
            assert_eq!(serde_json::to_string(&strictness).unwrap(), kept);
            assert_eq!(
                serde_json::from_str::<Strictness>(kept).unwrap(),
                strictness
            );
        }
        assert_eq!("yes".parse::<Strictness>().unwrap(), Strictness::On);
        assert_eq!("0".parse::<Strictness>().unwrap(), Strictness::Off);
        assert!("maybe".parse::<Strictness>().is_err());
        for other in ["\"on\"", "\"Whole\"", "2", "null"] {
            assert!(
                serde_json::from_str::<Strictness>(other).is_err(),
                "{other}"
            );
        }
    }

    #[test]
    fn each_asks_more_than_the_one_before() {
        assert!(Strictness::Off < Strictness::On && Strictness::On < Strictness::Whole);
        assert!(Strictness::Off.is_off() && !Strictness::Off.is_on());
        assert!(Strictness::Whole.is_on() && Strictness::Whole.is_whole());
        assert!(!Strictness::On.is_whole());
    }
}
