//! Whom a person lets be sent a folder's files for the second opinion, as a
//! profile keeps it. It only narrows what the computer's own setting asks.

use std::fmt;

use anyhow::{Error, Result, bail};
use serde::{Deserialize, Serialize};

use super::settings::Choice;

/// What a profile that sets nothing is shown with. Not `none`, which would
/// read as nobody.
pub const UNSET: &str = "unset";

/// The one judge that may be sent the files, or nobody. Never `auto`: that
/// would name none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "Choice", into = "Choice")]
pub struct Only(Choice);

impl Only {
    pub const NAMES: [&str; 6] = ["off", "local", "claude", "codex", "antigravity", UNSET];

    /// What a person typed: none takes the setting away.
    pub fn typed(raw: &str) -> Result<Option<Self>> {
        if matches!(raw, "" | "none" | UNSET) {
            return Ok(None);
        }
        let named = raw.parse::<Choice>().and_then(Self::try_from);
        match named {
            Ok(only) => Ok(Some(only)),
            Err(_) => bail!("expected one of {}, got '{raw}'", Self::NAMES.join(", ")),
        }
    }

    pub fn shown(only: Option<Self>) -> String {
        only.map_or_else(|| UNSET.into(), |only| only.to_string())
    }

    pub fn choice(self) -> Choice {
        self.0
    }
}

impl TryFrom<Choice> for Only {
    type Error = Error;

    fn try_from(choice: Choice) -> Result<Self> {
        match choice {
            Choice::Auto => bail!("auto names no judge"),
            named => Ok(Self(named)),
        }
    }
}

impl From<Only> for Choice {
    fn from(only: Only) -> Self {
        only.0
    }
}

impl fmt::Display for Only {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// Whether `after` lets somebody be sent the files whom `before` kept from
/// them: one judge for another does, as the files then go elsewhere.
pub fn opens(before: Option<Only>, after: Option<Only>) -> bool {
    match (before, after) {
        (None, _) => false,
        (Some(_), None) => true,
        (Some(before), Some(after)) => after != before && after.0 != Choice::Off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_typed_shown_and_kept_and_auto_is_no_answer() {
        for name in ["off", "local", "claude", "codex", "antigravity"] {
            let only = Only::typed(name).unwrap();
            assert_eq!(Only::shown(only), name);
            let kept = serde_json::to_string(&only.unwrap()).unwrap();
            assert_eq!(kept, format!("\"{name}\""));
            assert_eq!(serde_json::from_str::<Only>(&kept).unwrap(), only.unwrap());
        }
        for nothing in ["", "none", "unset"] {
            assert_eq!(Only::typed(nothing).unwrap(), None);
        }
        assert_eq!(Only::shown(None), "unset");
        for other in ["auto", "gpt", "Local"] {
            let error = Only::typed(other).unwrap_err().to_string();
            assert!(error.contains("off, local, claude"), "{error}");
            assert!(serde_json::from_str::<Only>(&format!("\"{other}\"")).is_err());
        }
    }

    #[test]
    fn it_opens_where_somebody_new_may_be_sent_the_files() {
        let only = |name| Only::typed(name).unwrap();
        for (before, after) in [
            ("off", "unset"),
            ("local", "unset"),
            ("codex", "unset"),
            ("off", "codex"),
            ("local", "claude"),
            ("off", "local"),
            ("claude", "codex"),
            ("codex", "local"),
        ] {
            assert!(opens(only(before), only(after)), "{before} to {after}");
        }
        for (before, after) in [
            ("unset", "unset"),
            ("unset", "codex"),
            ("unset", "off"),
            ("local", "off"),
            ("codex", "off"),
            ("off", "off"),
            ("local", "local"),
        ] {
            assert!(!opens(only(before), only(after)), "{before} to {after}");
        }
    }
}
