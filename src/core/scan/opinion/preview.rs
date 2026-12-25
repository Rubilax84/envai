//! What a judge would be sent of one file, made without asking any: the
//! file read as a judge reads it (the servers of an MCP config alone, their
//! values masked), cut in the pieces it would be asked of, each fenced as a
//! question fences it. Nothing is written.

use std::path::Path;

use super::super::judge::{self, Sample};
use super::super::{Hashes, Trusted, read};

/// What stands where a question's fence holds a value made anew each time.
pub const FENCE: &str = "FENCE";

/// What a judge would be sent of a file.
#[derive(Debug, PartialEq, Eq)]
pub enum Preview {
    /// Each piece as it is asked, its fence `FENCE`.
    Pieces(Vec<String>),
    /// Trusted as it is: no judge is asked of it.
    Trusted,
    /// Over the most a judge reads (its size): the rules read it alone.
    TooLarge(u64),
    /// No regular file, or one that cannot be read.
    Unreadable,
}

/// What a judge would be sent of `file`; the hashes kept in `config_dir`
/// read, never saved.
pub fn preview(file: &Path, trusted: &Trusted, config_dir: &Path) -> Preview {
    let hashes = Hashes::load(config_dir);
    let Some((sha256, text)) = read::for_judge(file, &hashes) else {
        return Preview::Unreadable;
    };
    if trusted.trusts_bytes(file, Some(&sha256)) {
        return Preview::Trusted;
    }
    let text = match text {
        Ok(text) => text,
        Err(size) => return Preview::TooLarge(size),
    };
    let sample = Sample {
        first: 1,
        file: file.to_path_buf(),
        text,
        sha256,
    };
    let pieces = judge::chunks(&sample).into_iter();
    let asked = pieces.map(|piece| judge::question(&[piece], FENCE).user);
    Preview::Pieces(asked.collect())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn a_file_is_shown_as_a_judge_is_asked_of_it_and_nothing_is_written() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let file = dir.path().join("SKILL.md");
        fs::write(&file, "# Skill\nrun it\n").unwrap();
        let shown = preview(&file, &Trusted::default(), &config);
        let wanted = format!(
            "{}<<<FILE {FENCE} id=0>>>\nname: SKILL.md\n1: # Skill\n2: run it\n<<<END {FENCE} id=0>>>\n",
            judge::ASK
        );
        assert_eq!(shown, Preview::Pieces(vec![wanted]));
        assert!(!config.exists(), "read only");
    }

    #[test]
    fn the_servers_of_a_config_are_shown_masked_and_a_large_file_in_pieces() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let servers = dir.path().join(".mcp.json");
        let key = "sk-live-0123456789abcdef";
        let json = format!(
            r#"{{"mcpServers": {{"x": {{"command": "npx", "env": {{"API_KEY": "{key}"}}}}}}}}"#
        );
        fs::write(&servers, json).unwrap();
        let Preview::Pieces(pieces) = preview(&servers, &Trusted::default(), &config) else {
            panic!("shown")
        };
        assert!(pieces[0].contains("npx"), "{pieces:?}");
        assert!(!pieces[0].contains(key), "{pieces:?}");
        let big = dir.path().join("big.md");
        let line = format!("{}\n", "x".repeat(99));
        fs::write(&big, line.repeat(judge::CHUNK / 50)).unwrap();
        let Preview::Pieces(pieces) = preview(&big, &Trusted::default(), &config) else {
            panic!("shown")
        };
        assert!(pieces.len() > 1, "in pieces, as asked");
    }

    #[test]
    fn a_trusted_file_one_too_large_and_one_not_there_are_not_sent() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config");
        let file = dir.path().join("a.md");
        fs::write(&file, "mine").unwrap();
        Trusted::trust(&config, &file, &read::sha256(b"mine")).unwrap();
        let trusted = Trusted::load(&config);
        assert_eq!(preview(&file, &trusted, &config), Preview::Trusted);
        fs::write(&file, "mine, changed").unwrap();
        assert!(matches!(
            preview(&file, &trusted, &config),
            Preview::Pieces(_)
        ));
        let large = dir.path().join("large.md");
        fs::write(&large, vec![b'a'; read::LARGEST as usize + 1]).unwrap();
        assert_eq!(
            preview(&large, &trusted, &config),
            Preview::TooLarge(read::LARGEST + 1)
        );
        let gone = dir.path().join("gone.md");
        assert_eq!(preview(&gone, &trusted, &config), Preview::Unreadable);
        assert_eq!(preview(dir.path(), &trusted, &config), Preview::Unreadable);
    }
}
