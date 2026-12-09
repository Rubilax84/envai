//! The question and answer pairs `--tune` trains and checks on: JSONL files,
//! one per split, readable by their owner only, in a folder deleted when the
//! run ends. Every text is masked on its way into a file.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::scratch::Scratch;
use crate::core::fsutil::PRIVATE_FILE;
use crate::core::recall::mask::mask;

/// Past this a text is longer than the 128 tokens the model reads.
pub const PAIR_TEXT_CHARS: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Train,
    HeldOut,
}

impl Split {
    fn file(self) -> &'static str {
        match self {
            Split::Train => "train.jsonl",
            Split::HeldOut => "held-out.jsonl",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    /// The question.
    pub q: String,
    /// The entry that answered it.
    pub p: String,
}

pub struct PairsDir {
    scratch: Scratch,
}

impl PairsDir {
    pub fn create(dir: &Path) -> Result<Self> {
        Ok(Self {
            scratch: Scratch::create(dir)?,
        })
    }

    pub fn path(&self, split: Split) -> PathBuf {
        self.scratch.path().join(split.file())
    }

    pub fn writer(&self, split: Split) -> Result<PairWriter> {
        let path = self.path(split);
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PRIVATE_FILE)
            .open(&path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        Ok(PairWriter {
            out: BufWriter::new(file),
            count: 0,
        })
    }

    pub fn read(&self, split: Split) -> Result<Vec<Pair>> {
        let path = self.path(split);
        let file = File::open(&path).with_context(|| format!("cannot read {}", path.display()))?;
        BufReader::new(file)
            .lines()
            .map(|line| Ok(serde_json::from_str(&line?)?))
            .collect()
    }
}

pub struct PairWriter {
    out: BufWriter<File>,
    count: usize,
}

impl PairWriter {
    pub fn write(&mut self, question: &str, answer: &str) -> Result<()> {
        let pair = Pair {
            q: cut(&mask(question), PAIR_TEXT_CHARS).to_string(),
            p: cut(&mask(answer), PAIR_TEXT_CHARS).to_string(),
        };
        serde_json::to_writer(&mut self.out, &pair)?;
        self.out.write_all(b"\n")?;
        self.count += 1;
        Ok(())
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn finish(mut self) -> Result<usize> {
        self.out.flush()?;
        Ok(self.count)
    }
}

fn cut(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((end, _)) => &text[..end],
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn pairs_are_masked_private_and_read_back_in_order() {
        let root = tempfile::tempdir().unwrap();
        let pairs = PairsDir::create(&root.path().join("pairs")).unwrap();
        let mut train = pairs.writer(Split::Train).unwrap();
        let secret = concat!("sk-ant-", "api03-abcdefghijklmnopqrstuvwxyz0123456789");
        train
            .write(
                &format!("why does {secret} fail"),
                "password=hunter2hunter2",
            )
            .unwrap();
        train.write("second question", "second answer").unwrap();
        assert_eq!(train.finish().unwrap(), 2);

        let written = fs::read_to_string(pairs.path(Split::Train)).unwrap();
        assert!(!written.contains(secret), "{written}");
        assert!(!written.contains("hunter2"), "{written}");
        let mode = fs::metadata(pairs.path(Split::Train))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);

        let read = pairs.read(Split::Train).unwrap();
        assert_eq!(read.len(), 2);
        assert!(read[0].q.contains("[masked]"));
        assert_eq!(read[1].p, "second answer");
    }

    /// Masking runs on the whole text: a secret the cut would split is still
    /// recognised, so not even its first part reaches the file.
    #[test]
    fn a_secret_across_the_cut_is_masked_before_it_is_cut() {
        let root = tempfile::tempdir().unwrap();
        let pairs = PairsDir::create(&root.path().join("pairs")).unwrap();
        let mut train = pairs.writer(Split::Train).unwrap();
        // An access key is recognised only whole: cut after eleven of its
        // twenty characters, its first part would pass unmasked.
        let secret = concat!("AKIA", "IOSFODNN7EXAMPLE");
        let lead = "x".repeat(PAIR_TEXT_CHARS - 12);
        train
            .write(&format!("{lead} {secret}"), &format!("{lead} {secret}"))
            .unwrap();
        train.finish().unwrap();

        let written = fs::read_to_string(pairs.path(Split::Train)).unwrap();
        assert!(!written.contains("AKIAIOSFOD"), "{written}");
    }

    #[test]
    fn long_texts_are_cut_on_a_character_boundary() {
        let long = "я".repeat(PAIR_TEXT_CHARS + 5);
        assert_eq!(cut(&long, PAIR_TEXT_CHARS).chars().count(), PAIR_TEXT_CHARS);
        assert_eq!(cut("short", PAIR_TEXT_CHARS), "short");
    }

    #[test]
    fn the_folder_and_its_pairs_are_gone_after_the_run() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("pairs");
        let pairs = PairsDir::create(&dir).unwrap();
        pairs
            .writer(Split::HeldOut)
            .unwrap()
            .write("q", "p")
            .unwrap();
        drop(pairs);
        assert!(!dir.exists());
    }
}
