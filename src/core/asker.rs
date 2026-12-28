//! Who asks the person where envai has no terminal to ask at: one outside
//! program, let by the person at a terminal, that shows a question on the
//! screen and brings a click back.
//!
//! envai runs a copy of its own, made from the very bytes the person said
//! yes to, so nothing put in the program's place later is asked. What the
//! program is and how it shows the question is no business of envai's: it
//! gets one JSON on stdin and prints one. Whatever is not a plain answer
//! (silence, a crash, a word more) is none, and none is never a yes.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::bounded;
use super::fsutil::{private_dir, write_atomic, write_own_program};
use super::plain_file;
use super::scan::sha256;

const DIR: &str = "asker";
const PROGRAM: &str = "program";
const NOTE: &str = "asker.json";
/// The largest program taken.
const MOST: u64 = 32 * 1024 * 1024;
/// An answer is a few words.
const PRINTED: usize = 4096;
/// The version of what is asked and answered.
pub const VERSION: u32 = 1;
/// How long a person has: the program ends a question before that itself.
pub const TO_ANSWER: Duration = Duration::from_secs(90);
/// How long a program has to take a notice: past it the system shows it.
pub const TO_TAKE: Duration = Duration::from_secs(1);

/// A program as it was read, not let to ask yet.
pub struct Offered {
    from: PathBuf,
    bytes: Vec<u8>,
}

impl Offered {
    pub fn read(program: &Path) -> Result<Self> {
        let from = program
            .canonicalize()
            .with_context(|| format!("cannot find {}", program.display()))?;
        let bytes = plain_file::bytes_up_to(&from, MOST)
            .with_context(|| format!("cannot read {}", from.display()))?;
        if bytes.is_empty() {
            bail!("{} is empty", from.display())
        }
        Ok(Self { from, bytes })
    }

    pub fn from(&self) -> &Path {
        &self.from
    }

    /// Lets it ask from now on, in place of any other.
    pub fn enroll(&self, config_dir: &Path) -> Result<()> {
        let dir = config_dir.join(DIR);
        private_dir(&dir)?;
        // Without its note a program is asked nothing, so a half is none.
        remove_note(&dir)?;
        write_own_program(&dir.join(PROGRAM), &self.bytes)?;
        let note = Note {
            from: self.from.clone(),
            sha256: sha256(&self.bytes),
        };
        write_atomic(&dir.join(NOTE), &serde_json::to_vec_pretty(&note)?)
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Note {
    /// Where it was copied from, for a person to know it by.
    from: PathBuf,
    sha256: String,
}

/// What a person said.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Said {
    Allow,
    Deny,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    version: u32,
    answer: Said,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Taken {
    version: u32,
    shown: bool,
}

/// The program that was let to ask.
#[derive(Debug, PartialEq, Eq)]
pub struct Asker {
    program: PathBuf,
    note: Note,
}

impl Asker {
    /// None where none was let.
    pub fn load(config_dir: &Path) -> Option<Self> {
        let dir = config_dir.join(DIR);
        let note = fs::read(dir.join(NOTE)).ok()?;
        Some(Self {
            program: dir.join(PROGRAM),
            note: serde_json::from_slice(&note).ok()?,
        })
    }

    pub fn from(&self) -> &Path {
        &self.note.from
    }

    /// Whether envai's copy is still what the person let.
    pub fn is_as_let(&self) -> bool {
        let bytes = plain_file::bytes_up_to(&self.program, MOST);
        bytes.is_ok_and(|bytes| sha256(&bytes) == self.note.sha256)
    }

    /// What a person says to `question`, by `limit`; an error where nothing
    /// was said, which is no answer.
    pub fn ask(&self, question: &Value, limit: Duration) -> Result<Said> {
        let answer: Answer = serde_json::from_slice(&self.told(question, limit)?)
            .context("it gave no answer envai knows")?;
        if answer.version != VERSION {
            bail!("it answers in version {}", answer.version)
        }
        Ok(answer.answer)
    }

    /// Whether it took `notice` upon itself to show.
    pub fn takes(&self, notice: &Value, limit: Duration) -> bool {
        let told = self.told(notice, limit).ok();
        let taken = told.and_then(|said| serde_json::from_slice::<Taken>(&said).ok());
        taken.is_some_and(|taken| taken.version == VERSION && taken.shown)
    }

    /// What it printed of `what`. It gets nothing of envai's surroundings.
    fn told(&self, what: &Value, limit: Duration) -> Result<Vec<u8>> {
        if !self.is_as_let() {
            bail!("it is not as you let it: run `envai asker on` again in your terminal")
        }
        let question = serde_json::to_vec(what)?;
        let (input, mut asked) = io::pipe()?;
        // Beside it, as a pipe holds less than a long question. It ends with
        // the program: then nobody is there to read.
        thread::spawn(move || asked.write_all(&question));
        let mut command = Command::new(&self.program);
        command.env_clear().current_dir("/");
        let done = bounded::output_grouped(&mut command, input.into(), limit, PRINTED)?;
        if !done.status.success() {
            bail!("it ended with {}", done.status)
        }
        Ok(done.stdout)
    }
}

/// Lets none ask any more. Whether one was let.
pub fn remove(config_dir: &Path) -> Result<bool> {
    let dir = config_dir.join(DIR);
    let was = remove_note(&dir)?;
    let _ = fs::remove_file(dir.join(PROGRAM));
    let _ = fs::remove_dir(&dir);
    Ok(was)
}

fn remove_note(dir: &Path) -> Result<bool> {
    match fs::remove_file(dir.join(NOTE)) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error).context("cannot take back who may ask"),
    }
}

#[cfg(test)]
mod tests;
