use super::super::entry::EntryLog;
use super::*;

const FULL: &str = "1a2b3c4d5e6f708192a3b4c5d6e7f80910111213";

fn wanted() -> Wanted {
    Wanted::resolved(FULL)
}

fn tool(input: &str, output: Option<&str>) -> Entry {
    let mut log = EntryLog::default();
    let fields = serde_json::json!({ "command": input });
    let call = super::super::call_view::CallInput::Fields(&fields);
    log.tool("2026-12-05 09:00", "Bash", call, Some("call"));
    if let Some(output) = output {
        log.result("call", output);
    }
    log.finish().remove(0)
}

#[test]
fn a_word_names_the_commit_by_any_prefix_of_seven_or_more() {
    let w = wanted();
    for word in ["1a2b3c4", "1A2B3C4D", FULL] {
        assert!(w.names(word), "{word}");
    }
    for word in ["1a2b3c", "1a2b3c5", "1a2b3c4d9", &format!("{FULL}0"), ""] {
        assert!(!w.names(word), "{word}");
    }
}

#[test]
fn a_prefix_git_did_not_resolve_also_names_a_longer_hash_that_starts_with_it() {
    let w = Wanted::given("1A2B3C4");
    for word in [
        "1a2b3c4",
        "1a2b3c4d5e",
        FULL,
        &format!("{FULL}{}", "0".repeat(24)),
    ] {
        assert!(w.names(word), "{word}");
    }
    for word in [
        "1a2b3c",
        "1a2b3c5d",
        "1a2b3c4zz",
        &format!("{FULL}{}", "0".repeat(25)),
    ] {
        assert!(!w.names(word), "{word}");
    }
    assert!(
        !wanted().names(&format!("{FULL}0")),
        "a resolved hash is never a prefix of a longer word"
    );
}

#[test]
fn a_word_ends_at_anything_but_a_letter_a_digit_or_an_underscore() {
    let w = wanted();
    for text in [
        "fix 1a2b3c4.",
        "(1a2b3c4)",
        "/commit/1a2b3c4d5e",
        "x-1a2b3c4-y",
    ] {
        assert!(w.mentioned_in(text), "{text}");
    }
    for text in ["x1a2b3c4", "1a2b3c4_more", "1a2b3c4zz", "1a2b3c"] {
        assert!(!w.mentioned_in(text), "{text}");
    }
}

#[test]
fn git_prints_its_line_in_the_three_shapes_it_has() {
    let w = wanted();
    for line in [
        "[main 1a2b3c4] Fix",
        "[feat/x 1a2b3c4d5e] Fix",
        "[main (root-commit) 1a2b3c4] First",
        "[detached HEAD 1a2b3c4] Fix",
    ] {
        let entry = tool("git commit", Some(&format!("noise\n{line}\n 1 file")));
        assert!(w.made_by(&entry), "{line}");
    }
    for line in [
        "[1a2b3c4] no branch",
        "[main 1a2b3c5] other",
        "main 1a2b3c4",
    ] {
        assert!(!w.made_by(&tool("git commit", Some(line))), "{line}");
    }
    assert!(
        !w.made_by(&tool("echo '[main 1a2b3c4] Fix'", None)),
        "a line of the call is not its output"
    );
    let mut log = EntryLog::default();
    log.text(
        "2026-12-05 09:00",
        EntryKind::User,
        "pasted\n=> [main 1a2b3c4] Fix",
    );
    assert!(!w.made_by(&log.finish().remove(0)), "only a tool prints it");
}

#[test]
fn probe_finds_its_bytes_across_a_block_boundary_in_any_case() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.jsonl");
    let mut body = vec![b'x'; PROBE_BUFFER - 3];
    body.extend_from_slice(b"1A2b3C4 tail");
    std::fs::write(&path, &body).unwrap();
    assert!(holds(&path, b"1a2b3c4").unwrap());
    std::fs::write(&path, vec![b'x'; PROBE_BUFFER * 2]).unwrap();
    assert!(!holds(&path, b"1a2b3c4").unwrap());
}
