//! `recall --show <session>#<n>`: one entry whole, from any transcript format.
//! An address names the transcript listed under it, else every one whose
//! address it starts (one printed before a collision lengthened it); more
//! than one is an error that lists them, never a guess.

use anyhow::{Result, bail};

use super::entry::Entry;
use super::format::Format;
use super::render;
use super::scope::{Address, TranscriptRef, parse_show_address};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownEntry {
    pub address: Address,
    pub format: Format,
    pub entry: Entry,
}

pub fn show(transcripts: &[TranscriptRef], raw_addresses: &[String]) -> Result<Vec<ShownEntry>> {
    let mut out = Vec::with_capacity(raw_addresses.len());
    for raw in raw_addresses {
        let (address, number) = parse_show_address(raw)?;
        let target = named(transcripts, &address, raw)?;
        let entries = target.read()?;
        let Some(entry) = entries.get(number - 1).cloned() else {
            bail!(
                "no entry #{number} in {address}: the transcript has {}",
                entries.len()
            );
        };
        out.push(ShownEntry {
            address,
            format: target.format,
            entry,
        });
    }
    Ok(out)
}

/// The one transcript `address` names (see the module's text).
fn named<'a>(
    transcripts: &'a [TranscriptRef],
    address: &Address,
    raw: &str,
) -> Result<&'a TranscriptRef> {
    let listed: Vec<&TranscriptRef> = transcripts
        .iter()
        .filter(|t| t.address == *address)
        .collect();
    let found = match listed.is_empty() {
        true => transcripts
            .iter()
            .filter(|t| t.address.extends(address, t.format.keeps_tail()))
            .collect(),
        false => listed,
    };
    match found.as_slice() {
        [] => bail!("unknown address '{raw}'"),
        [one] => Ok(one),
        many => bail!("{}", render::named_by(raw, many)),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::SystemTime;

    use super::*;

    fn listed(path: &str, session: &str, agent: Option<&str>, format: Format) -> TranscriptRef {
        TranscriptRef {
            path: Path::new(path).to_path_buf(),
            profile: "/h".into(),
            modified: SystemTime::UNIX_EPOCH,
            address: Address {
                session: session.into(),
                agent: agent.map(Into::into),
            },
            format,
        }
    }

    fn named_path(transcripts: &[TranscriptRef], raw: &str) -> Result<String> {
        let (address, _) = parse_show_address(raw)?;
        Ok(named(transcripts, &address, raw)?
            .path
            .display()
            .to_string())
    }

    #[test]
    fn an_address_names_its_own_transcript_else_the_one_it_starts_else_fails() {
        let list = [
            listed("/a", "abcdef01", None, Format::Claude),
            listed("/b", "abcdef01", Some("acompact-1"), Format::Claude),
            listed("/c", "abcdef01", Some("acompact-3"), Format::Claude),
            listed("/d", "1b2c3d4e5f6", None, Format::Codex),
            listed("/e", "12345678", None, Format::Claude),
            listed("/f", "12345678", None, Format::Claude),
            listed("/g", "abcdef01", Some("acompact-10"), Format::Claude),
        ];
        assert_eq!(named_path(&list, "abcdef01#1").unwrap(), "/a");
        assert_eq!(named_path(&list, "abcdef01:acompact-3#1").unwrap(), "/c");
        assert_eq!(named_path(&list, "abcdef01:acompact-1#1").unwrap(), "/b");
        assert_eq!(named_path(&list, "c3d4e5f6#2").unwrap(), "/d");
        let both = named_path(&list, "abcdef01:acompact#1")
            .unwrap_err()
            .to_string();
        assert!(
            both.starts_with("abcdef01:acompact#1 names 3 transcripts"),
            "{both}"
        );
        assert!(
            both.contains("abcdef01:acompact-1  ") && both.contains("/c"),
            "{both}"
        );
        let twins = named_path(&list, "12345678#1").unwrap_err().to_string();
        assert!(
            twins.contains("names 2 transcripts") && twins.contains("/f"),
            "{twins}"
        );
        let unknown = named_path(&list, "1b2c3d4e#1").unwrap_err().to_string();
        assert_eq!(unknown, "unknown address '1b2c3d4e#1'");
    }
}
