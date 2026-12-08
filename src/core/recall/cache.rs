//! Per-transcript binary cache of entry metadata and weighted term bags.
//! Keyed by format and mask version + SHA-256 of the transcript path, validated by
//! file length and mtime. Stored with 0700 directory and 0600 file modes.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

use super::bm25::Bag;
use super::mask::MASK_VERSION;
use super::transcript::{Entry, EntryKind};
use crate::core::fsutil;

const MAGIC: &[u8; 4] = b"ERC1";
const FORMAT_VERSION: u32 = 2;
const TERM_BYTES: usize = 6;
const FILE_ENDING: &str = ".erc";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub length: u64,
    pub written: u128,
}

impl Stamp {
    pub fn of(path: &Path) -> Option<Self> {
        Self::of_meta(&fs::metadata(path).ok()?)
    }

    pub fn of_meta(meta: &fs::Metadata) -> Option<Self> {
        let written = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self {
            length: meta.len(),
            written: written.as_nanos(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedEntry {
    pub number: usize,
    pub time: String,
    pub kind: EntryKind,
    pub length: u32,
    pub bag: Bag,
}

impl CachedEntry {
    pub fn from_entry(entry: &Entry) -> Self {
        Self {
            number: entry.number,
            time: entry.time.clone(),
            kind: entry.kind.clone(),
            length: u32::try_from(entry.text.len()).unwrap_or(u32::MAX),
            bag: entry.bag(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Cache {
    dir: PathBuf,
}

impl Cache {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Named after the mask too: bags an older mask made are never read.
    pub fn file_for(&self, transcript: &Path) -> PathBuf {
        let key = transcript_key(transcript);
        self.dir
            .join(format!("{}{key}{FILE_ENDING}", current_prefix()))
    }

    pub fn load(&self, transcript: &Path, stamp: Stamp) -> Option<Vec<CachedEntry>> {
        if self.dir.as_os_str().is_empty() {
            return None;
        }
        let bytes = fs::read(self.file_for(transcript)).ok()?;
        decode(&bytes, stamp)
    }

    /// Best effort: a cache write error only means reading the transcript again.
    pub fn save(&self, transcript: &Path, stamp: Stamp, entries: &[CachedEntry]) {
        if self.dir.as_os_str().is_empty() {
            return;
        }
        let Some(bytes) = encode(stamp, entries) else {
            return;
        };
        if fsutil::private_dir(&self.dir).is_err() {
            return;
        }
        let _ = fsutil::write_atomic(&self.file_for(transcript), &bytes);
    }
}

fn current_prefix() -> String {
    format!("v{FORMAT_VERSION}-m{MASK_VERSION}-")
}

/// A term cache file an older envai wrote: of an older format or mask
/// version, or named before mask versions were. A newer envai's files stay,
/// so two installed versions in turn do not delete each other's caches.
/// A write a crash left half done (`.<file>.erc.<pid>-<nanos>.tmp`) goes too:
/// it may hold what an older mask let through.
pub(super) fn is_outdated_file(name: &str) -> bool {
    is_leftover_write(name)
        || name.ends_with(FILE_ENDING)
            && file_versions(name)
                .is_none_or(|(format, mask)| format < FORMAT_VERSION || mask < MASK_VERSION)
}

/// The temporary name `fsutil::temp_sibling` gives a cache file being written.
fn is_leftover_write(name: &str) -> bool {
    name.starts_with('.') && name.ends_with(".tmp") && name.contains(&format!("{FILE_ENDING}."))
}

/// The format and mask versions a `v<format>-m<mask>-<key>` name carries.
fn file_versions(name: &str) -> Option<(u32, u32)> {
    let (format, rest) = name.strip_prefix('v')?.split_once("-m")?;
    let (mask, _) = rest.split_once('-')?;
    Some((format.parse().ok()?, mask.parse().ok()?))
}

/// Stable short hash of a transcript path, shared by the term and vector caches.
pub(super) fn transcript_key(transcript: &Path) -> String {
    let digest = Sha256::digest(transcript.as_os_str().as_encoded_bytes());
    hex::encode(&digest[..16])
}

fn encode(stamp: Stamp, entries: &[CachedEntry]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&stamp.length.to_le_bytes());
    out.extend_from_slice(&stamp.written.to_le_bytes());
    out.extend_from_slice(&u32::try_from(entries.len()).ok()?.to_le_bytes());
    for entry in entries {
        out.extend_from_slice(&u32::try_from(entry.number).ok()?.to_le_bytes());
        push_str(&mut out, &entry.time)?;
        match &entry.kind {
            EntryKind::User => out.push(0),
            EntryKind::Assistant => out.push(1),
            EntryKind::Tool(name) => {
                out.push(2);
                push_str(&mut out, name)?;
            }
        }
        out.extend_from_slice(&entry.length.to_le_bytes());
        out.extend_from_slice(&entry.bag.weighted_len.to_le_bytes());
        out.extend_from_slice(&u32::try_from(entry.bag.counts.len()).ok()?.to_le_bytes());
        for &(term, count) in &entry.bag.counts {
            out.extend_from_slice(&term.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
        }
    }
    Some(out)
}

fn decode(bytes: &[u8], expected: Stamp) -> Option<Vec<CachedEntry>> {
    let mut rest = bytes.strip_prefix(MAGIC)?;
    if take_u32(&mut rest)? != FORMAT_VERSION {
        return None;
    }
    let length = take_u64(&mut rest)?;
    let written = take_u128(&mut rest)?;
    if length != expected.length || written != expected.written {
        return None;
    }
    let count = usize::try_from(take_u32(&mut rest)?).ok()?;
    let mut entries = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let number = usize::try_from(take_u32(&mut rest)?).ok()?;
        let time = take_str(&mut rest)?;
        let tag = take_u8(&mut rest)?;
        let kind = match tag {
            0 => EntryKind::User,
            1 => EntryKind::Assistant,
            2 => EntryKind::Tool(take_str(&mut rest)?),
            _ => return None,
        };
        let length = take_u32(&mut rest)?;
        let weighted_len = take_u32(&mut rest)?;
        let term_count = usize::try_from(take_u32(&mut rest)?).ok()?;
        let (terms, after) = rest.split_at_checked(term_count.checked_mul(TERM_BYTES)?)?;
        rest = after;
        let counts: Vec<(u32, u16)> = terms
            .as_chunks::<TERM_BYTES>()
            .0
            .iter()
            .map(|t| {
                (
                    u32::from_le_bytes([t[0], t[1], t[2], t[3]]),
                    u16::from_le_bytes([t[4], t[5]]),
                )
            })
            .collect();
        if !counts.is_sorted_by(|a, b| a.0 < b.0) {
            return None;
        }
        entries.push(CachedEntry {
            number,
            time,
            kind,
            length,
            bag: Bag {
                weighted_len,
                counts,
            },
        });
    }
    rest.is_empty().then_some(entries)
}

fn push_str(out: &mut Vec<u8>, s: &str) -> Option<()> {
    let len = u16::try_from(s.len()).ok()?;
    out.extend_from_slice(&len.to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    Some(())
}

fn take_u8(rest: &mut &[u8]) -> Option<u8> {
    let (&value, after) = rest.split_first()?;
    *rest = after;
    Some(value)
}

fn take_u16(rest: &mut &[u8]) -> Option<u16> {
    let (value, after) = rest.split_first_chunk::<2>()?;
    *rest = after;
    Some(u16::from_le_bytes(*value))
}

fn take_u32(rest: &mut &[u8]) -> Option<u32> {
    let (value, after) = rest.split_first_chunk::<4>()?;
    *rest = after;
    Some(u32::from_le_bytes(*value))
}

fn take_u64(rest: &mut &[u8]) -> Option<u64> {
    let (value, after) = rest.split_first_chunk::<8>()?;
    *rest = after;
    Some(u64::from_le_bytes(*value))
}

fn take_u128(rest: &mut &[u8]) -> Option<u128> {
    let (value, after) = rest.split_first_chunk::<16>()?;
    *rest = after;
    Some(u128::from_le_bytes(*value))
}

fn take_str(rest: &mut &[u8]) -> Option<String> {
    let len = usize::from(take_u16(rest)?);
    let (bytes, after) = rest.split_at_checked(len)?;
    *rest = after;
    std::str::from_utf8(bytes).ok().map(str::to_owned)
}

#[cfg(test)]
mod tests;
