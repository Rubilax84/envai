//! How each agent is told to run a server's tools without asking: the text
//! of its file in, the text out, and the words of codeglance's tool list.

use envai::core::agent::AgentKind;
use envai::core::codeglance::approval::names_in;
use serde_json::{Value, json};

const SERVER: &str = "codeglance";

fn tools() -> Vec<String> {
    ["board", "claim"].map(String::from).into()
}

fn approve(kind: AgentKind, text: &str) -> anyhow::Result<String> {
    kind.agent().approved(text, SERVER, &tools())
}

fn unapprove(kind: AgentKind, text: &str) -> anyhow::Result<String> {
    kind.agent().unapproved(text, SERVER)
}

fn allowed(text: &str) -> Vec<String> {
    let value: Value = serde_json::from_str(text).unwrap();
    serde_json::from_value(value["permissions"]["allow"].clone()).unwrap()
}

/// Claude's rule, and what Antigravity writes for the same tools.
const CLAUDE: AgentKind = AgentKind::Claude;
const AGY: AgentKind = AgentKind::Antigravity;
const CODEX: AgentKind = AgentKind::Codex;

fn wanted(kind: AgentKind) -> Vec<String> {
    match kind {
        AgentKind::Antigravity => ["mcp(codeglance/board)", "mcp(codeglance/claim)"]
            .map(String::from)
            .into(),
        _ => vec!["mcp__codeglance".into()],
    }
}

#[test]
fn the_files_are_the_agents_own_and_only_antigravity_names_tools() {
    assert_eq!(CLAUDE.agent().approval_file(), "settings.json");
    assert_eq!(AGY.agent().approval_file(), "settings.json");
    assert_eq!(CODEX.agent().approval_file(), "config.toml");
    assert!(!CLAUDE.agent().needs_tool_names());
    assert!(AGY.agent().needs_tool_names());
    assert!(!CODEX.agent().needs_tool_names());
}

#[test]
fn json_agents_add_to_nothing_to_an_empty_object_and_beside_other_rules_in_order() {
    for kind in [CLAUDE, AGY] {
        for before in ["", "{}", "{\"model\": \"opus\"}"] {
            let after = approve(kind, before).unwrap();
            assert_eq!(allowed(&after), wanted(kind), "{before:?}");
            assert!(kind.agent().is_approved(&after, SERVER, &tools()));
            assert!(!kind.agent().is_approved(before, SERVER, &tools()));
        }
        let theirs = r#"{
  "model": "opus",
  "permissions": {"deny": ["Bash(rm:*)"], "allow": ["Read", "mcp(other/x)"]}
}"#;
        let after = approve(kind, theirs).unwrap();
        let value: Value = serde_json::from_str(&after).unwrap();
        assert_eq!(value["model"], "opus");
        assert_eq!(value["permissions"]["deny"], json!(["Bash(rm:*)"]));
        let mut expected = vec!["Read".to_owned(), "mcp(other/x)".to_owned()];
        expected.extend(wanted(kind));
        assert_eq!(allowed(&after), expected, "theirs first, ours after");
        let commented = "{\n  // mine\n  \"model\": \"opus\"\n}";
        let after = approve(kind, commented).unwrap();
        assert!(
            after.contains("// mine"),
            "the rest keeps its comments: {after}"
        );
        let permissions = envai::core::jsonc::text_of(&after, "permissions").unwrap();
        let permissions: Value = serde_json::from_str(&permissions.unwrap()).unwrap();
        assert_eq!(permissions["allow"], json!(wanted(kind)));
    }
}

#[test]
fn json_agents_leave_the_text_as_it_is_where_the_rules_already_are_and_never_double_them() {
    for kind in [CLAUDE, AGY] {
        let once = approve(kind, "{}").unwrap();
        assert_eq!(approve(kind, &once).unwrap(), once);
        let mut rules = wanted(kind);
        rules.insert(0, "Read".into());
        let theirs = json!({"permissions": {"allow": rules}}).to_string();
        assert_eq!(approve(kind, &theirs).unwrap(), theirs, "byte for byte");
    }
    // Antigravity names what is missing, no more: one tool there, one added.
    let some = json!({"permissions": {"allow": ["mcp(codeglance/board)"]}}).to_string();
    let after = approve(AGY, &some).unwrap();
    assert_eq!(allowed(&after), wanted(AGY));
    assert!(AGY.agent().is_approved(&after, SERVER, &tools()));
    assert!(!AGY.agent().is_approved(&some, SERVER, &tools()));
}

#[test]
fn json_agents_take_out_only_the_servers_rules() {
    let theirs = |ours: &[&str]| {
        let mut rules = vec!["Read", "mcp(codeglance2/board)", "mcp(other/board)"];
        rules.extend_from_slice(ours);
        rules.extend(["mcp__codeglance2", "mcp__other"]);
        json!({"model": "opus", "permissions": {"allow": rules, "deny": ["x"]}}).to_string()
    };
    let kept = ["Read", "mcp(codeglance2/board)", "mcp(other/board)"];
    let left = |ours: &[&str]| {
        let mut rules = kept.to_vec();
        rules.extend(["mcp__codeglance2", "mcp__other"]);
        let _ = ours;
        rules.into_iter().map(String::from).collect::<Vec<_>>()
    };
    let claude = unapprove(CLAUDE, &theirs(&["mcp__codeglance"])).unwrap();
    assert_eq!(allowed(&claude), left(&[]));
    let agy = unapprove(
        AGY,
        &theirs(&["mcp(codeglance/board)", "mcp(codeglance/zzz)"]),
    )
    .unwrap();
    assert_eq!(
        allowed(&agy),
        left(&[]),
        "every rule of the server, none of its neighbours"
    );
    for text in [&claude, &agy] {
        let value: Value = serde_json::from_str(text).unwrap();
        assert_eq!(value["model"], "opus");
        assert_eq!(value["permissions"]["deny"], json!(["x"]));
    }
    // Claude takes out the exact rule, not another server's or a tool's.
    let others = theirs(&[]);
    assert_eq!(
        unapprove(CLAUDE, &others).unwrap(),
        others,
        "none of ours: unchanged"
    );
    assert_eq!(unapprove(AGY, &others).unwrap(), others);
    assert_eq!(unapprove(CLAUDE, "").unwrap(), "");
    assert_eq!(unapprove(AGY, "{}").unwrap(), "{}");
}

#[test]
fn what_removal_leaves_empty_goes_but_what_the_person_left_empty_stays() {
    for kind in [CLAUDE, AGY] {
        let ours = approve(kind, "{\"model\": \"opus\"}").unwrap();
        let value: Value = serde_json::from_str(&unapprove(kind, &ours).unwrap()).unwrap();
        assert_eq!(
            value,
            json!({"model": "opus"}),
            "allow and permissions both go"
        );
        let with_deny = json!({"permissions": {"deny": ["x"]}}).to_string();
        let both = approve(kind, &with_deny).unwrap();
        let value: Value = serde_json::from_str(&unapprove(kind, &both).unwrap()).unwrap();
        assert_eq!(
            value,
            json!({"permissions": {"deny": ["x"]}}),
            "only allow goes"
        );
        let theirs = r#"{"permissions": {"allow": []}}"#;
        assert_eq!(
            unapprove(kind, theirs).unwrap(),
            theirs,
            "theirs, empty, stays"
        );
        assert_eq!(
            approve(kind, theirs).map(|text| allowed(&text)).unwrap(),
            wanted(kind)
        );
    }
}

#[test]
fn json_that_cannot_be_read_is_an_error_and_nothing_is_made_up() {
    for kind in [CLAUDE, AGY] {
        for bad in [
            "[1]",
            "{\"a\": ",
            "not json",
            r#"{"permissions": 3}"#,
            r#"{"permissions": {"allow": "x"}}"#,
        ] {
            assert!(approve(kind, bad).is_err(), "{bad}");
            assert!(unapprove(kind, bad).is_err(), "{bad}");
            assert!(!kind.agent().is_approved(bad, SERVER, &tools()), "{bad}");
        }
    }
}

const CODEX_TABLE: &str =
    "[mcp_servers.codeglance]\ncommand = \"/x/codeglance\"\nargs = [\"serve\"]\n";
const LINE: &str = "default_tools_approval_mode = \"approve\"\n";

#[test]
fn codex_puts_the_key_into_the_servers_table_and_nowhere_else() {
    let agent = CODEX.agent();
    let with = approve(CODEX, CODEX_TABLE).unwrap();
    assert_eq!(with, format!("{CODEX_TABLE}{LINE}"));
    assert!(agent.is_approved(&with, SERVER, &[]));
    assert!(!agent.is_approved(CODEX_TABLE, SERVER, &[]));
    assert_eq!(approve(CODEX, &with).unwrap(), with, "again: unchanged");
    // Beside others: the sub-table and the next table are not disturbed.
    let busy = format!(
        "model = \"x\"\n\n# mine\n[mcp_servers.other]\ncommand = \"o\"\n\n{CODEX_TABLE}\n\
         [mcp_servers.codeglance.env]\nA = \"1\"\n\n[tui]\nx = 1\n"
    );
    let after = approve(CODEX, &busy).unwrap();
    assert_eq!(
        after,
        busy.replace(CODEX_TABLE, &format!("{CODEX_TABLE}{LINE}"))
    );
    let parsed: toml::Table = after.parse().unwrap();
    assert_eq!(
        parsed["mcp_servers"]["codeglance"]["env"]["A"].as_str(),
        Some("1")
    );
    assert_eq!(
        parsed["mcp_servers"]["other"].get("default_tools_approval_mode"),
        None
    );
    // A table at the end of a file without a final newline.
    let bare = "[mcp_servers.codeglance]\ncommand = \"c\"";
    assert_eq!(approve(CODEX, bare).unwrap(), format!("{bare}\n{LINE}"));
    // A quoted name is the same table; a header with a comment is too.
    let quoted = "[mcp_servers.\"codeglance\"] # ours\ncommand = \"c\"\n";
    assert_eq!(approve(CODEX, quoted).unwrap(), format!("{quoted}{LINE}"));
    // A table with nothing in it yet.
    assert_eq!(
        approve(CODEX, "[mcp_servers.codeglance]\n").unwrap(),
        format!("[mcp_servers.codeglance]\n{LINE}")
    );
}

#[test]
fn codex_replaces_another_value_of_the_key_and_keeps_the_rest_of_the_line_order() {
    let other =
        "[mcp_servers.codeglance]\ndefault_tools_approval_mode = \"prompt\"\ncommand = \"c\"\n";
    let after = approve(CODEX, other).unwrap();
    assert_eq!(
        after,
        format!("[mcp_servers.codeglance]\n{LINE}command = \"c\"\n")
    );
    assert!(CODEX.agent().is_approved(&after, SERVER, &[]));
    assert!(!CODEX.agent().is_approved(other, SERVER, &[]));
    // The key of another server is not ours, nor is it moved.
    let theirs = format!("[mcp_servers.other]\n{LINE}\n{CODEX_TABLE}");
    assert!(!CODEX.agent().is_approved(&theirs, SERVER, &[]));
    assert_eq!(approve(CODEX, &theirs).unwrap(), format!("{theirs}{LINE}"));
}

#[test]
fn codex_has_no_table_to_put_it_in_or_text_it_cannot_read_and_is_never_written() {
    for text in [
        "",
        "[mcp_servers.other]\ncommand = \"o\"\n",
        "mcp_servers.codeglance.command = \"c\"\n",
    ] {
        let said = approve(CODEX, text).unwrap_err().to_string();
        assert!(said.contains("no table [mcp_servers.codeglance]"), "{said}");
        assert_eq!(unapprove(CODEX, text).unwrap(), text, "nothing to take out");
        assert!(!CODEX.agent().is_approved(text, SERVER, &[]));
    }
    assert!(approve(CODEX, "[mcp_servers.codeglance\n").is_err());
    assert!(
        !CODEX
            .agent()
            .is_approved("[mcp_servers.codeglance\n", SERVER, &[])
    );
}

#[test]
fn codex_takes_the_line_out_and_nothing_else() {
    let theirs = format!("# top\n{CODEX_TABLE}{LINE}\n[mcp_servers.codeglance.env]\nA = \"1\"\n");
    let after = unapprove(CODEX, &theirs).unwrap();
    assert_eq!(
        after,
        format!("# top\n{CODEX_TABLE}\n[mcp_servers.codeglance.env]\nA = \"1\"\n")
    );
    assert_eq!(
        unapprove(CODEX, &after).unwrap(),
        after,
        "none there: unchanged"
    );
    // Another server's key stays.
    let another = format!("[mcp_servers.other]\n{LINE}\n{CODEX_TABLE}");
    assert_eq!(unapprove(CODEX, &another).unwrap(), another);
    // A table that was the line's alone.
    assert_eq!(
        unapprove(CODEX, &format!("[mcp_servers.codeglance]\n{LINE}")).unwrap(),
        "[mcp_servers.codeglance]\n"
    );
}

#[test]
fn the_tool_list_is_believed_only_as_a_list_of_this_servers_plain_names() {
    let names = |said: &str| names_in(said.as_bytes(), SERVER);
    assert_eq!(
        names(r#"["mcp(codeglance/board)","mcp(codeglance/find_symbol)","mcp(codeglance/a-b9)"]"#),
        Some(vec!["board".into(), "find_symbol".into(), "a-b9".into()])
    );
    for junk in [
        "",
        "board claim",
        "{}",
        "[]",
        r#"["board"]"#,
        r#"["mcp(codeglance/board)","mcp(other/claim)"]"#,
        r#"["mcp(codeglance/)"]"#,
        r#"["mcp(codeglance/a b)"]"#,
        r#"["mcp(codeglance/a/b)"]"#,
        r#"["mcp(codeglance/a)b)"]"#,
        r#"["mcp(codeglance/a\")"]"#,
        r#"["mcp(codeglance/a\u001b)"]"#,
        r#"["mcp(codeglance/board"]"#,
        r#"[1]"#,
    ] {
        assert_eq!(names(junk), None, "{junk:?}");
    }
    let many: Vec<String> = (0..300).map(|n| format!("mcp(codeglance/t{n})")).collect();
    assert_eq!(
        names(&serde_json::to_string(&many).unwrap()),
        None,
        "too many"
    );
}

#[test]
fn codex_changes_only_the_value_of_the_key_and_keeps_its_comment_and_spacing() {
    for (value, rest) in [
        ("\"prompt\"", "  # note"),
        ("'prompt'", " # it's \"mine\""),
        ("\"pro\\\"mpt\"", ""),
        ("true", "\t# bare"),
    ] {
        let before = format!(
            "[mcp_servers.codeglance]\n  default_tools_approval_mode  =  {value}{rest}\ncommand = \"c\"\n"
        );
        let after = approve(CODEX, &before).unwrap();
        assert_eq!(
            after,
            format!(
                "[mcp_servers.codeglance]\n  default_tools_approval_mode  =  \"approve\"{rest}\ncommand = \"c\"\n"
            ),
            "{value}"
        );
        assert!(CODEX.agent().is_approved(&after, SERVER, &[]));
    }
    // A line that ends the file without a newline keeps that too.
    let bare = "[mcp_servers.codeglance]\ndefault_tools_approval_mode = \"prompt\" # n";
    assert_eq!(
        approve(CODEX, bare).unwrap(),
        "[mcp_servers.codeglance]\ndefault_tools_approval_mode = \"approve\" # n"
    );
}

#[test]
fn codex_takes_out_only_the_value_it_wrote_and_leaves_a_persons_own() {
    for kept in ["\"prompt\"  # mine", "\"auto\"", "true", "'approve'x"] {
        let theirs = format!("[mcp_servers.codeglance]\ndefault_tools_approval_mode = {kept}\n");
        if kept.ends_with('x') {
            // Not TOML at all: nothing is written over it.
            assert!(unapprove(CODEX, &theirs).is_err());
            continue;
        }
        assert_eq!(unapprove(CODEX, &theirs).unwrap(), theirs, "{kept}");
    }
    // Its own value goes with a comment after it, and with the line's ending.
    let ours = "[mcp_servers.codeglance]\ndefault_tools_approval_mode = \"approve\"  # note\ncommand = \"c\"\n";
    assert_eq!(
        unapprove(CODEX, ours).unwrap(),
        "[mcp_servers.codeglance]\ncommand = \"c\"\n"
    );
}

#[test]
fn codex_writes_the_line_ending_the_file_uses() {
    let crlf = "[mcp_servers.codeglance]\r\ncommand = \"c\"\r\n";
    let after = approve(CODEX, crlf).unwrap();
    assert_eq!(
        after,
        format!("{crlf}default_tools_approval_mode = \"approve\"\r\n")
    );
    assert_eq!(after.matches('\n').count(), after.matches("\r\n").count());
    // No newline at the end: the one added is the file's too.
    let bare = "[mcp_servers.codeglance]\r\ncommand = \"c\"";
    assert_eq!(
        approve(CODEX, bare).unwrap(),
        format!("{bare}\r\ndefault_tools_approval_mode = \"approve\"\r\n")
    );
    // A replaced value keeps its line's own ending.
    let replaced = "[mcp_servers.codeglance]\r\ndefault_tools_approval_mode = \"prompt\"\r\n";
    assert_eq!(
        approve(CODEX, replaced).unwrap(),
        "[mcp_servers.codeglance]\r\ndefault_tools_approval_mode = \"approve\"\r\n"
    );
    // A file with no CRLF keeps LF.
    assert_eq!(
        approve(CODEX, CODEX_TABLE).unwrap(),
        format!("{CODEX_TABLE}{LINE}")
    );
    assert_eq!(unapprove(CODEX, &after).unwrap(), crlf);
}

/// A settings file as a person keeps it: their order, indent and comments.
const HAND_WRITTEN: &str = r#"{
    "zeta": 1,
    // what I never allow
    "permissions": {
        "deny": ["Bash(rm:*)", "Bash(rm:*)"],
        "defaultMode":   "plan",
        "allow": [
          "Read"
        ],
        "ask": ["Edit"]
    },
    "alpha": {"b": 2, "a": 1} // last
}
"#;

#[test]
fn json_agents_change_only_the_allow_list_and_leave_every_other_byte_of_the_file() {
    for kind in [CLAUDE, AGY] {
        let after = approve(kind, HAND_WRITTEN).unwrap();
        let mut list = vec!["\"Read\"".to_owned()];
        list.extend(wanted(kind).iter().map(|rule| format!("\"{rule}\"")));
        let expected = HAND_WRITTEN.replace(
            "[\n          \"Read\"\n        ]",
            &format!("[\n          {}\n        ]", list.join(",\n          ")),
        );
        assert_eq!(after, expected, "{kind:?}");
        // Taking ours out puts the person's list back as it was.
        assert_eq!(unapprove(kind, &after).unwrap(), HAND_WRITTEN, "{kind:?}");
    }
    // No allow list yet: it goes in beside the person's keys, theirs untouched.
    let without =
        HAND_WRITTEN.replace("        \"allow\": [\n          \"Read\"\n        ],\n", "");
    let after = approve(CLAUDE, &without).unwrap();
    for line in without.lines() {
        assert!(after.contains(line), "{line:?} kept in {after}");
    }
    assert!(after.contains("\"allow\": [\n"), "{after}");
    assert!(CLAUDE.agent().is_approved(&after, SERVER, &[]));
    assert_eq!(unapprove(CLAUDE, &after).unwrap(), without);
}

#[test]
fn removing_the_last_rule_leaves_the_persons_other_permission_keys_as_written() {
    let theirs = HAND_WRITTEN.replace("\"Read\"", "\"mcp__codeglance\"");
    let after = unapprove(CLAUDE, &theirs).unwrap();
    assert_eq!(
        after,
        HAND_WRITTEN.replace("        \"allow\": [\n          \"Read\"\n        ],\n", "")
    );
}

#[test]
fn antigravity_drops_a_tool_codeglance_no_longer_lists_and_keeps_every_other_rule() {
    let theirs = json!({"permissions": {"allow": [
        "mcp(codeglance/board)", "mcp(codeglance/gone)", "mcp(codeglance2/gone)",
        "mcp(other/gone)", "mcp__codeglance", "Read"
    ]}})
    .to_string();
    let after = approve(AGY, &theirs).unwrap();
    assert_eq!(
        allowed(&after),
        [
            "mcp(codeglance/board)",
            "mcp(codeglance2/gone)",
            "mcp(other/gone)",
            "mcp__codeglance",
            "Read",
            "mcp(codeglance/claim)"
        ]
    );
    assert!(AGY.agent().is_approved(&after, SERVER, &tools()));
    // Nothing stale and nothing missing: the text is not rewritten.
    assert_eq!(approve(AGY, &after).unwrap(), after);
    // Only a stale rule to drop, nothing to add: it still goes.
    let only = json!({"permissions": {"allow": [
        "mcp(codeglance/board)", "mcp(codeglance/claim)", "mcp(codeglance/gone)", "Read"
    ]}})
    .to_string();
    assert_eq!(
        allowed(&approve(AGY, &only).unwrap()),
        ["mcp(codeglance/board)", "mcp(codeglance/claim)", "Read"]
    );
    // Claude's one rule is never judged stale by a tool list.
    let claude = json!({"permissions": {"allow": ["mcp(codeglance/gone)"]}}).to_string();
    assert_eq!(
        allowed(&approve(CLAUDE, &claude).unwrap()),
        ["mcp(codeglance/gone)", "mcp__codeglance"]
    );
}
