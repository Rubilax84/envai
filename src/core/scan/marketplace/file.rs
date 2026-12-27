//! One file a marketplace or a profile says something in, read whole; or why
//! it cannot be told what it says. An agent may well read one envai cannot,
//! so that is told of, and never taken for a file that says nothing.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::plain_file;
use crate::core::scan::rules::{NOT_A_FILE, Rule, UNOPENED, UNREADABLE};
use crate::core::scan::{Finding, Hashes, sha256, whole};

/// The most of one that is read.
const LARGEST: u64 = 4 * 1024 * 1024;

const TOO_LONG: &str =
    "is over 4 MB, so what a marketplace gives an agent by it could not be checked";
const NO_JSON: &str =
    "is no JSON envai can read, so what a marketplace gives an agent by it could not be checked";
const TWICE: &str =
    "has more than one entry of a plugin, so which of them an agent takes could not be told";

/// What such a file says.
#[derive(Debug)]
pub struct Json {
    pub value: Value,
    bytes: Vec<u8>,
}

/// Why it cannot be told what one says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    TooLong,
    /// Under the SHA-256 of all of it, as `Twice` is.
    NoJson(String),
    Twice(String),
    NotAFile,
    Unopened(String),
}

/// A file, by its real path, of which that cannot be told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untold {
    pub file: PathBuf,
    pub why: Why,
}

impl Json {
    /// Why one entry of a plugin cannot be told from another in it.
    pub fn twice(&self) -> Why {
        Why::Twice(sha256(&self.bytes))
    }
}

/// The real path of `path`; none where nothing is there.
pub fn real(path: &Path) -> Result<Option<PathBuf>, Untold> {
    there(path.canonicalize()).map_err(|why| Untold {
        file: path.to_path_buf(),
        why,
    })
}

/// What the file at `path` says; none where nothing is there, or a folder,
/// which nobody can read as a file.
pub fn read(path: &Path) -> Result<Option<Json>, Why> {
    match there(fs::metadata(path))? {
        None => return Ok(None),
        Some(found) if found.is_dir() => return Ok(None),
        // Never opened: a pipe may be waited on, a device may do something.
        Some(found) if !found.is_file() => return Err(Why::NotAFile),
        Some(_) => {}
    }
    let read = plain_file::bytes_up_to(path, LARGEST);
    if let Err(error) = &read
        && error.kind() == ErrorKind::InvalidData
    {
        return Err(Why::TooLong);
    }
    let Some(bytes) = there(read)? else {
        return Ok(None);
    };
    let text = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    match serde_json::from_slice(text) {
        Ok(value) => Ok(Some(Json { value, bytes })),
        Err(_) => Err(Why::NoJson(sha256(&bytes))),
    }
}

/// What was `asked` of a path; none where nothing is there.
fn there<T>(asked: io::Result<T>) -> Result<Option<T>, Why> {
    match asked {
        Ok(found) => Ok(Some(found)),
        Err(error) => match error.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory => Ok(None),
            _ => Err(Why::Unopened(error.to_string())),
        },
    }
}

impl Untold {
    /// It, as a person is told of it: where it was read, or could be, under
    /// the SHA-256 of all of it, to be trusted by.
    pub fn told(self, hashes: &Hashes) -> Finding {
        let Self { file, why } = self;
        let unread = |why: &str, sha256| whole(file.clone(), &UNREADABLE, why, sha256);
        let unseen = |rule: &'static Rule, why: &str| whole(file.clone(), rule, why, None);
        match why {
            Why::TooLong => unread(TOO_LONG, hashes.of_path(&file).ok()),
            Why::NoJson(sha256) => unread(NO_JSON, Some(sha256)),
            Why::Twice(sha256) => unread(TWICE, Some(sha256)),
            Why::NotAFile => unseen(&NOT_A_FILE, NOT_A_FILE.why),
            Why::Unopened(why) => unseen(&UNOPENED, &format!("cannot be read: {why}")),
        }
    }
}
