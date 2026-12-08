//! `recall --show <session>#<n>`: one entry whole, from any transcript format.

use anyhow::{Result, bail};

use super::entry::Entry;
use super::format::Format;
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
        let Some(target) = transcripts.iter().find(|t| t.address == address) else {
            bail!("unknown address '{raw}'");
        };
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
