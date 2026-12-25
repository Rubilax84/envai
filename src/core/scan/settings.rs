//! What a person sets for the scan on this computer: whether a small model
//! reads the instructions too, as a second opinion, and which. Kept apart
//! from a profile's settings: every agent and profile is scanned the same.

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use anyhow::{Context, Error, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::store;
use crate::core::agent::AgentKind;

const FILE: &str = "settings.json";
/// Where a model on this computer answers, as Ollama and LM Studio do.
pub const LOCAL_URL: &str = "http://127.0.0.1:11434/v1";

/// Who gives the second opinion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Choice {
    /// Nobody, as a person set it.
    Off,
    /// The agent that starts, or another one installed and signed in;
    /// where there is none, the rules alone, quietly. What is unset.
    #[default]
    Auto,
    Claude,
    Codex,
    Antigravity,
    /// A model served on this computer.
    Local,
}

impl Choice {
    const ALL: [Choice; 6] = [
        Choice::Off,
        Choice::Auto,
        Choice::Claude,
        Choice::Codex,
        Choice::Antigravity,
        Choice::Local,
    ];

    fn is_auto(&self) -> bool {
        *self == Choice::Auto
    }

    fn name(self) -> &'static str {
        match self {
            Choice::Off => "off",
            Choice::Auto => "auto",
            Choice::Claude => "claude",
            Choice::Codex => "codex",
            Choice::Antigravity => "antigravity",
            Choice::Local => "local",
        }
    }

    /// The agent named, where one is.
    pub fn agent(self) -> Option<AgentKind> {
        match self {
            Choice::Claude => Some(AgentKind::Claude),
            Choice::Codex => Some(AgentKind::Codex),
            Choice::Antigravity => Some(AgentKind::Antigravity),
            _ => None,
        }
    }
}

impl fmt::Display for Choice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

impl FromStr for Choice {
    type Err = Error;

    fn from_str(raw: &str) -> Result<Self> {
        let found = Self::ALL.into_iter().find(|choice| choice.name() == raw);
        match found {
            Some(choice) => Ok(choice),
            None => bail!("scan-judge is one of off, auto, claude, codex, antigravity, local"),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Kept only where it is not the default, so that `off` is always a
    /// person's own word and a default that changes reaches the rest.
    #[serde(skip_serializing_if = "Choice::is_auto")]
    pub judge: Choice,
    /// The judge's model, where not its own small one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Where the local model answers, on this computer alone.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

impl Settings {
    /// What a person set, or the defaults where nothing is set. A file that
    /// cannot be read is an error, never the defaults: they ask a judge, and
    /// the person may have said `off`.
    pub fn read(config_dir: &Path) -> Result<Self> {
        // As an object first: a list would pass for settings left unset.
        let set: Option<Map<String, Value>> = store::read(config_dir, FILE)?;
        let set = serde_json::from_value(Value::Object(set.unwrap_or_default()));
        set.with_context(|| store::unreadable(config_dir, FILE))
    }

    /// The same for a run that goes on either way: with no judge where they
    /// cannot be read, and why.
    pub fn or_off(config_dir: &Path) -> (Self, Option<Error>) {
        match Self::read(config_dir) {
            Ok(settings) => (settings, None),
            Err(error) => {
                let off = Self {
                    judge: Choice::Off,
                    ..Self::default()
                };
                (off, Some(error))
            }
        }
    }

    pub fn save(&self, config_dir: &Path) -> Result<()> {
        store::save(config_dir, FILE, self)
    }

    /// Where the local model answers, checked again as it is used: the
    /// file could have been written by hand.
    pub fn local_url(&self) -> Result<String> {
        local(self.url.as_deref().unwrap_or(LOCAL_URL))
    }

    pub fn get(&self, key: Key) -> String {
        match key {
            Key::Judge => self.judge.to_string(),
            Key::JudgeModel => self.model.clone().unwrap_or_else(|| "its own".into()),
            Key::JudgeUrl => self.url.clone().unwrap_or_else(|| LOCAL_URL.into()),
        }
    }

    pub fn set(&mut self, key: Key, raw: &str) -> Result<()> {
        let raw = raw.trim();
        match key {
            Key::Judge => self.judge = raw.parse()?,
            Key::JudgeModel if matches!(raw, "" | "none") => self.model = None,
            Key::JudgeModel if raw.chars().any(|c| c.is_control() || c.is_whitespace()) => {
                bail!("a model's name has no spaces")
            }
            Key::JudgeModel => self.model = Some(raw.into()),
            Key::JudgeUrl if matches!(raw, "" | "none") => self.url = None,
            Key::JudgeUrl => self.url = Some(local(raw)?),
        }
        Ok(())
    }
}

/// What a person sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Judge,
    JudgeModel,
    JudgeUrl,
}

impl Key {
    pub const ALL: [Key; 3] = [Key::Judge, Key::JudgeModel, Key::JudgeUrl];

    pub fn name(self) -> &'static str {
        match self {
            Key::Judge => "scan-judge",
            Key::JudgeModel => "scan-judge-model",
            Key::JudgeUrl => "scan-judge-url",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Key::Judge => {
                "a small model reads the instructions too: off, auto, claude, codex, antigravity, local"
            }
            Key::JudgeModel => "the judge's model, or none for its own small one",
            Key::JudgeUrl => "where a local model answers, on this computer alone",
        }
    }

    /// The key named `raw`, where it is the scan's.
    pub fn named(raw: &str) -> Option<Key> {
        Self::ALL.into_iter().find(|key| key.name() == raw)
    }
}

/// `raw`, where it is an http(s) address on this computer.
pub fn local(raw: &str) -> Result<String> {
    let uri: ureq::http::Uri = match raw.parse() {
        Ok(uri) => uri,
        Err(_) => bail!("{raw:?} is not an address"),
    };
    let scheme = uri.scheme_str().unwrap_or("");
    let host = uri.host().unwrap_or("");
    let at = uri.authority().is_some_and(|it| it.as_str().contains('@'));
    let here = matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1");
    if !matches!(scheme, "http" | "https") || !here || at {
        bail!(
            "the local judge answers on this computer alone: http://127.0.0.1, localhost or [::1]"
        )
    }
    Ok(raw.trim_end_matches('/').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_judge_is_auto_until_a_person_turns_it_off_and_off_stays() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            Settings::read(dir.path()).unwrap().judge,
            Choice::Auto,
            "unset"
        );
        let mut off = Settings::default();
        off.set(Key::Judge, "off").unwrap();
        off.save(dir.path()).unwrap();
        assert_eq!(
            Settings::read(dir.path()).unwrap().judge,
            Choice::Off,
            "a person's off stays"
        );
        let mut model_only = Settings::default();
        model_only.set(Key::JudgeModel, "small-1").unwrap();
        model_only.save(dir.path()).unwrap();
        let written = std::fs::read_to_string(store::file(dir.path(), FILE)).unwrap();
        assert!(
            !written.contains("judge\""),
            "the default is not written: {written}"
        );
        assert_eq!(Settings::read(dir.path()).unwrap().judge, Choice::Auto);
        let mut settings = Settings::default();
        settings.set(Key::Judge, "auto").unwrap();
        settings.set(Key::JudgeModel, "small-1").unwrap();
        settings.save(dir.path()).unwrap();
        let loaded = Settings::read(dir.path()).unwrap();
        assert_eq!(loaded.get(Key::Judge), "auto");
        assert_eq!(loaded.get(Key::JudgeModel), "small-1");
        assert_eq!(loaded.get(Key::JudgeUrl), LOCAL_URL);
        assert!(settings.set(Key::Judge, "gpt").is_err());
        assert!(settings.set(Key::JudgeModel, "a b").is_err());
        settings.set(Key::JudgeModel, "none").unwrap();
        assert_eq!(settings.model, None);
        for (raw, choice) in [
            ("claude", Choice::Claude),
            ("antigravity", Choice::Antigravity),
        ] {
            settings.set(Key::Judge, raw).unwrap();
            assert_eq!(settings.judge, choice);
        }
        assert_eq!(Choice::Codex.agent(), Some(AgentKind::Codex));
        assert_eq!(Choice::Local.agent(), None);
    }

    #[test]
    fn settings_that_cannot_be_read_ask_no_judge_and_stay_as_they_are() {
        let dir = tempfile::tempdir().unwrap();
        Settings::default().save(dir.path()).unwrap();
        let file = store::file(dir.path(), FILE);
        for spoilt in [
            r#"{"judge":"off""#,
            r#"{"judge":"a-later-one"}"#,
            r#"{"judge":"local","model":7}"#,
            "[]",
            "null",
            "",
        ] {
            std::fs::write(&file, spoilt).unwrap();
            let (settings, why) = Settings::or_off(dir.path());
            assert_eq!(settings.judge, Choice::Off, "{spoilt}");
            assert!(why.unwrap().to_string().contains("settings.json"));
            assert_eq!(std::fs::read_to_string(&file).unwrap(), spoilt);
        }
        // What a later envai adds beside it takes nothing away.
        std::fs::write(&file, r#"{"judge":"local","later":1}"#).unwrap();
        let (settings, why) = Settings::or_off(dir.path());
        assert_eq!((settings.judge, why.is_none()), (Choice::Local, true));
        std::fs::remove_file(&file).unwrap();
        let (settings, why) = Settings::or_off(dir.path());
        assert_eq!((settings.judge, why.is_none()), (Choice::Auto, true));
    }

    #[test]
    fn a_local_judge_is_on_this_computer_alone() {
        for good in [
            "http://127.0.0.1:11434/v1",
            "http://localhost:1234/v1/",
            "https://[::1]:8080/v1",
        ] {
            assert!(local(good).is_ok(), "{good}");
        }
        for bad in [
            "http://example.com/v1",
            "http://127.0.0.1.example.com/v1",
            "http://user@127.0.0.1/v1",
            "ftp://127.0.0.1/v1",
            "http://10.0.0.1/v1",
            "http://0.0.0.0/v1",
            "127.0.0.1:11434",
            "not a url",
        ] {
            assert!(local(bad).is_err(), "{bad}");
        }
        assert_eq!(
            local("http://localhost:1/v1/").unwrap(),
            "http://localhost:1/v1"
        );
        let mut settings = Settings::default();
        assert!(settings.set(Key::JudgeUrl, "http://example.com").is_err());
        assert_eq!(settings.url, None);
        settings.url = Some("http://example.com/v1".into());
        assert!(
            settings.local_url().is_err(),
            "a file written by hand is checked too"
        );
        assert!(Key::named("scan-judge-url").is_some() && Key::named("base").is_none());
    }
}
