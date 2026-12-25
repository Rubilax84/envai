//! One line far longer than any agent writes fills no memory: it is passed
//! over, never taken for a whole one, and the next is read as ever.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use envai::core::recall::Format;
use serde_json::{Value, json};

const TOO_LONG: usize = 33 * 1024 * 1024;

type Said = fn(&str) -> Value;

const FORMATS: [(Format, Said); 3] = [
    (Format::Claude, |text| {
        json!({"type": "user", "timestamp": "2026-12-01T10:00:00Z",
               "message": {"role": "user", "content": text}})
    }),
    (Format::Codex, |text| {
        json!({"type": "response_item", "timestamp": "2026-12-01T10:00:00Z",
               "payload": {"type": "message", "role": "user",
                           "content": [{"type": "input_text", "text": text}]}})
    }),
    (Format::Antigravity, |text| {
        json!({"step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
               "status": "DONE", "created_at": "2026-12-01T10:00:00Z",
               "content": format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>")})
    }),
];

fn written(dir: &Path, said: Said, texts: &[&str], open: Option<&str>) -> PathBuf {
    let path = dir.join("transcript.jsonl");
    let mut file = BufWriter::new(File::create(&path).unwrap());
    for text in texts {
        writeln!(file, "{}", said(text)).unwrap();
    }
    if let Some(open) = open {
        write!(file, "{}", said(open)).unwrap();
    }
    file.into_inner().unwrap();
    path
}

#[test]
fn recall_passes_a_line_over_the_bound_and_reads_the_next() {
    let long = "word ".repeat(TOO_LONG / 5);
    for (format, said) in FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let path = written(dir.path(), said, &["first", &long, "last"], None);
        for entries in [format.read(&path), format.read_shown(&path)] {
            let entries = entries.unwrap();
            let texts: Vec<&str> = entries.iter().map(|e| e.text.trim()).collect();
            assert_eq!(texts.len(), 2, "{format:?}");
            assert_eq!(texts, ["first", "last"], "{format:?}");
        }
    }
}

/// The last line of a session that goes on has no end yet.
#[test]
fn a_last_line_without_an_end_is_read() {
    for (format, said) in FORMATS {
        let dir = tempfile::tempdir().unwrap();
        let path = written(dir.path(), said, &["first"], Some("last"));
        assert_eq!(format.read(&path).unwrap().len(), 2, "{format:?}");
    }
}

#[test]
fn a_rollout_that_begins_with_a_line_over_the_bound_has_no_folder() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rollout.jsonl");
    let first = |pad: usize| json!({"type": "session_meta", "payload": {"cwd": "/a", "pad": "x".repeat(pad)}});
    std::fs::write(&path, format!("{}\n", first(TOO_LONG))).unwrap();
    assert_eq!(Format::Codex.cwd(&path), None);
    std::fs::write(&path, format!("{}\n", first(1))).unwrap();
    assert_eq!(Format::Codex.cwd(&path), Some("/a".into()));
}

/// A pipe nobody writes to, in the place of a transcript.
#[test]
fn a_transcript_that_is_a_pipe_is_read_by_nobody() {
    let dir = tempfile::tempdir().unwrap();
    let pipe = dir.path().join("pipe.jsonl");
    let made = std::process::Command::new("mkfifo").arg(&pipe).status();
    assert!(made.unwrap().success());
    let (told, asked) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for (format, _) in FORMATS {
            let _ = told.send(format.read(&pipe).is_err());
            let _ = told.send(format.read_shown(&pipe).is_err());
            let _ = told.send(format.cwd(&pipe).is_none());
        }
    });
    for n in 0..3 * FORMATS.len() {
        let answer = asked.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(answer, Ok(true), "answer {n}: it waited, or read it");
    }
}
