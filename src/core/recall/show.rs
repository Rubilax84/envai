//! `recall --show <session>#<pick>`: entries whole, from any transcript
//! format; the pick is one entry, a span or the last few (`pick`). An
//! address names the transcript listed under it, else every one whose
//! address it starts (one printed before a collision lengthened it); more
//! than one is a warning that lists them, never a guess. What one address
//! cannot find (a transcript, entries past its end) is a warning beside
//! what the others found, never the end of the whole output; an address
//! that does not parse fails it before anything is read.

use anyhow::{Result, bail};

use super::entry::Entry;
use super::format::Format;
use super::pick::{Pick, Picked};
use super::render;
use super::scope::{Address, TranscriptRef, parse_show_address};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownEntry {
    pub address: Address,
    pub format: Format,
    pub entry: Entry,
}

/// What `--show` found, in the order asked, and a warning for each part of
/// an address it could not find.
#[derive(Debug, Default)]
pub struct Shown {
    pub entries: Vec<ShownEntry>,
    pub warnings: Vec<String>,
    /// An address named no transcript at all of those given: it may be one
    /// they leave out.
    pub unknown: bool,
}

pub fn show(transcripts: &[TranscriptRef], raw_addresses: &[String]) -> Result<Shown> {
    let asked = raw_addresses
        .iter()
        .map(|raw| Ok((raw, parse_show_address(raw)?)))
        .collect::<Result<Vec<_>>>()?;
    let mut shown = Shown::default();
    for (raw, (address, pick)) in asked {
        let found = named(transcripts, &address, raw);
        let Some(target) = found.transpose() else {
            shown.warnings.push(format!("unknown address '{raw}'"));
            shown.unknown = true;
            continue;
        };
        match target.and_then(|target| picked(target, &address, pick)) {
            Ok((entries, missing)) => {
                shown.entries.extend(entries);
                shown.warnings.extend(missing);
            }
            Err(error) => shown.warnings.push(format!("{error:#}")),
        }
    }
    Ok(shown)
}

/// The entries `pick` finds in `target`, which `address` names, and a
/// warning for those it asks for past the end.
fn picked(
    target: &TranscriptRef,
    address: &Address,
    pick: Pick,
) -> Result<(Vec<ShownEntry>, Option<String>)> {
    let entries = target.read_shown()?;
    let Picked { found, missing } = pick.among(entries.len());
    let missing = missing.map(|missing| {
        format!(
            "no entry {missing} in {address}: the transcript has {}",
            entries.len()
        )
    });
    let found = found.map(|number| ShownEntry {
        address: address.clone(),
        format: target.format,
        entry: entries[number - 1].clone(),
    });
    Ok((found.collect(), missing))
}

/// The one transcript `address` names (see the module's text), if any.
fn named<'a>(
    transcripts: &'a [TranscriptRef],
    address: &Address,
    raw: &str,
) -> Result<Option<&'a TranscriptRef>> {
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
        [] => Ok(None),
        [one] => Ok(Some(one)),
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
            .expect("a transcript of that address")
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
        let shown = show(&list, &["1b2c3d4e#1".into()]).unwrap();
        assert!(shown.unknown && shown.entries.is_empty());
        assert_eq!(shown.warnings, ["unknown address '1b2c3d4e#1'"]);
        let twins = show(&list, &["12345678#1".into()]).unwrap();
        assert!(!twins.unknown && twins.warnings.len() == 1);
    }
}
