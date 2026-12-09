use super::*;
use crate::core::recall::format::Format;
use crate::core::recall::pick::Pick;

#[test]
fn parses_session_and_subagent_show_addresses() {
    assert_eq!(
        parse_show_address("1a2b3c4d#123").unwrap(),
        (
            Address {
                session: "1a2b3c4d".into(),
                agent: None,
            },
            Pick::One(123)
        )
    );
    assert_eq!(
        parse_show_address("1a2b3c4d:a0b1c2d3#12-14").unwrap(),
        (
            Address {
                session: "1a2b3c4d".into(),
                agent: Some("a0b1c2d3".into()),
            },
            Pick::Span(12, 14)
        )
    );
    assert!(parse_show_address("1a2b3c4d").is_err());
    assert!(parse_show_address("1a2b3c4d#0").is_err());
    assert!(parse_show_address("#1").is_err());
    assert!(parse_show_address("a:b:c#1").is_err());
    assert!(parse_show_address("1a2b3c4d#5-4").is_err());
    assert!(parse_show_address(":a0b1#1").is_err());
    assert!(parse_show_address("1a2b3c4d:#1").is_err());
    assert_eq!(
        parse_show_address("1a2b3c4d#-10").unwrap().1,
        Pick::Last(10)
    );
}

#[test]
fn addresses_main_and_subagent_transcript_paths() {
    let main = Path::new("/home/.claude/projects/-w-app/1a2b3c4ddeadbeef.jsonl");
    assert_eq!(address_of(main).unwrap().to_string(), "1a2b3c4d");
    let sub =
        Path::new("/h/.claude/projects/-w-app/1a2b3c4ddead/subagents/agent-a0b1c2d39999.jsonl");
    assert_eq!(address_of(sub).unwrap().to_string(), "1a2b3c4d:a0b1c2d3");
}

fn transcript(path: &str, format: Format) -> TranscriptRef {
    let path = Path::new(path).to_path_buf();
    let address = format.address(&path).unwrap();
    TranscriptRef {
        path,
        profile: "/h/.claude".into(),
        modified: std::time::SystemTime::UNIX_EPOCH,
        address,
        format,
    }
}

fn shown(transcripts: &[TranscriptRef]) -> Vec<String> {
    transcripts.iter().map(|t| t.address.to_string()).collect()
}

const COMPACT_A: &str = "/p/-w/12345678-aaaa/subagents/agent-acompact-1111aaaa2222.jsonl";
const COMPACT_B: &str = "/p/-w/12345678-aaaa/subagents/agent-acompact-3333cccc4444.jsonl";

#[test]
fn lengthens_only_the_addresses_that_collide_until_they_part() {
    let mut list = vec![
        transcript(COMPACT_A, Format::Claude),
        transcript(COMPACT_B, Format::Claude),
        transcript("/p/-w/12345678-aaaa.jsonl", Format::Claude),
        transcript("/p/-w/abcdef01-0000-1111.jsonl", Format::Claude),
        transcript("/p/-w/abcdef01-0000-2222.jsonl", Format::Claude),
        transcript("/p/-w/99999999-bbbb.jsonl", Format::Claude),
    ];
    make_unique(&mut list);
    assert_eq!(
        shown(&list),
        [
            "12345678:acompact-1",
            "12345678:acompact-3",
            "12345678",
            "abcdef01-0000-1",
            "abcdef01-0000-2",
            "99999999",
        ]
    );
}

#[test]
fn the_sessions_of_two_subagents_part_by_the_session_and_codex_by_its_tail() {
    let mut list = vec![
        transcript(
            "/p/-w/12345678a/subagents/agent-a0b1c2d3e.jsonl",
            Format::Claude,
        ),
        transcript(
            "/p/-w/12345678b/subagents/agent-a0b1c2d3f.jsonl",
            Format::Claude,
        ),
        transcript(
            "/c/rollout-2026-12-01T10-00-00-0190aaaa-0000-7000-8000-a1b2c3d4e5f6.jsonl",
            Format::Codex,
        ),
        transcript(
            "/c/rollout-2026-12-01T10-00-00-0190aaaa-0000-7000-8000-a9b2c3d4e5f6.jsonl",
            Format::Codex,
        ),
    ];
    make_unique(&mut list);
    assert_eq!(
        shown(&list),
        [
            "12345678a:a0b1c2d3",
            "12345678b:a0b1c2d3",
            "1b2c3d4e5f6",
            "9b2c3d4e5f6"
        ]
    );
}

#[test]
fn the_same_ids_in_two_profiles_keep_their_address() {
    let mut list = vec![
        transcript("/p/-w/12345678-aaaa.jsonl", Format::Claude),
        transcript("/q/-w/12345678-aaaa.jsonl", Format::Claude),
    ];
    make_unique(&mut list);
    assert_eq!(shown(&list), ["12345678", "12345678"]);
}

#[test]
fn an_address_extends_the_one_printed_before_it_grew() {
    let grown = Address {
        session: "12345678".into(),
        agent: Some("acompact-1".into()),
    };
    let printed = |session: &str, agent: Option<&str>| Address {
        session: session.into(),
        agent: agent.map(Into::into),
    };
    assert!(grown.extends(&printed("12345678", Some("acompact")), false));
    assert!(grown.extends(&grown, false));
    assert!(!grown.extends(&printed("12345678", None), false));
    assert!(!grown.extends(&printed("12345678", Some("acompact-3")), false));
    assert!(!grown.extends(&printed("1234567x", Some("acompact")), false));
    let main = printed("a1b2c3d4e5f6", None);
    assert!(main.extends(&printed("c3d4e5f6", None), true));
    assert!(!main.extends(&printed("c3d4e5f6", None), false));
    assert!(!main.extends(&printed("a1b2c3d4", Some("x")), false));
}
