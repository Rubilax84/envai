//! Stand-ins for the model and the transcripts that record what they were given.

use std::cell::RefCell;
use std::fs;
use std::path::Path;

use anyhow::Result;

use super::Embed;
use crate::core::recall::search::Texts;

#[derive(Default)]
pub(super) struct RecordingEmbed {
    pub(super) queries: RefCell<Vec<String>>,
    pub(super) passages: RefCell<Vec<String>>,
}

impl Embed for RecordingEmbed {
    fn query(&self, text: &str) -> Result<Vec<f32>> {
        self.queries.borrow_mut().push(text.to_owned());
        Ok(vec![1.0, 0.0])
    }

    fn passage(&self, text: &str) -> Result<Vec<f32>> {
        self.passages.borrow_mut().push(text.to_owned());
        Ok(vec![0.5, 0.5])
    }
}

pub(super) struct RecordingTexts {
    values: Vec<Option<String>>,
    pub(super) calls: Vec<Vec<usize>>,
}

impl RecordingTexts {
    pub(super) fn some(texts: &[&str]) -> Self {
        Self {
            values: texts.iter().map(|&s| Some(s.to_owned())).collect(),
            calls: Vec::new(),
        }
    }

    pub(super) fn from_options(values: Vec<Option<String>>) -> Self {
        Self {
            values,
            calls: Vec::new(),
        }
    }
}

impl Texts for RecordingTexts {
    fn texts(&mut self, wanted: &[usize]) -> Vec<Option<String>> {
        self.calls.push(wanted.to_vec());
        wanted
            .iter()
            .map(|&idx| self.values.get(idx).cloned().flatten())
            .collect()
    }
}

pub(super) fn collect_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_files(&path, out);
            } else {
                out.push(path);
            }
        }
    }
}
