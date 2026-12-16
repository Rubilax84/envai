//! How an agent is told when to ask before it acts outside its sandbox: the
//! text of its file in, the text out; Codex's root `approval_policy`.

use envai::core::agent::AgentKind;
use envai::core::asking::{self, Policy, Seen};

const CODEX: AgentKind = AgentKind::Codex;
const LINE: &str = "approval_policy = \"on-request\"\n";

fn set(text: &str, policy: Option<Policy>) -> anyhow::Result<String> {
    CODEX.asks().unwrap().with_policy(text, policy)
}

fn ask(text: &str) -> String {
    set(text, Some(Policy::Ask)).unwrap()
}

fn usual(text: &str) -> String {
    set(text, None).unwrap()
}

fn seen(text: &str) -> Seen {
    CODEX.asks().unwrap().policy_of(text).unwrap()
}

#[test]
fn only_codex_can_be_told_and_its_file_is_config_toml() {
    assert_eq!(CODEX.asks().unwrap().policy_file(), "config.toml");
    assert!(AgentKind::Claude.asks().is_none());
    assert!(AgentKind::Antigravity.asks().is_none());
}

#[test]
fn the_words_of_the_command_line() {
    assert_eq!(asking::parse("ask").unwrap(), Some(Policy::Ask));
    assert_eq!(asking::parse("usual").unwrap(), None);
    let said = asking::parse("never").unwrap_err().to_string();
    assert_eq!(said, "'never' is not one of: ask, usual");
    assert_eq!(Seen::Usual.to_string(), "usual");
    assert_eq!(Seen::Set(Policy::Ask).to_string(), "ask");
    assert_eq!(
        Seen::Other("never".into()).to_string(),
        "never, set by hand"
    );
}

#[test]
fn ask_makes_the_line_in_a_missing_or_empty_file() {
    assert_eq!(ask(""), LINE);
    assert_eq!(ask("\n"), format!("{LINE}\n"));
}

#[test]
fn ask_goes_before_the_tables_and_keeps_the_rest() {
    let tables = "# mine\n[mcp_servers.x]\ncommand = \"c\"\n";
    assert_eq!(
        ask(tables),
        format!("# mine\n{LINE}[mcp_servers.x]\ncommand = \"c\"\n")
    );
    let roots = "model = \"m\"\n\n[a]\nb = 1\n";
    assert_eq!(ask(roots), format!("model = \"m\"\n{LINE}\n[a]\nb = 1\n"));
}

#[test]
fn ask_replaces_a_root_value_whatever_it_is() {
    let never = "model = \"m\"\napproval_policy = \"never\" # why\n[a]\n";
    assert_eq!(
        ask(never),
        "model = \"m\"\napproval_policy = \"on-request\" # why\n[a]\n"
    );
    assert_eq!(ask("approval_policy = 'untrusted'\n"), LINE);
}

#[test]
fn ask_again_returns_the_same_text() {
    let already = format!("a = 1\n{LINE}[t]\n");
    assert_eq!(ask(&already), already);
    let single = "approval_policy = 'on-request'   # mine\n";
    assert_eq!(ask(single), single, "another way of writing it is the same");
}

#[test]
fn a_key_of_a_table_is_never_touched_and_never_read_as_the_profiles() {
    let table = "[profiles.x]\napproval_policy = \"never\"\n";
    assert_eq!(ask(table), format!("{LINE}{table}"));
    let both = format!("{LINE}{table}");
    assert_eq!(usual(&both), table, "usual leaves the table's");
    assert_eq!(seen(table), Seen::Usual);
    assert_eq!(usual(table), table, "nothing of envai's to take out");
    assert_eq!(seen(&both), Seen::Set(Policy::Ask));
}

#[test]
fn usual_takes_the_root_line_out_whatever_its_value_and_nothing_else() {
    assert_eq!(usual(&format!("a = 1\n{LINE}b = 2\n")), "a = 1\nb = 2\n");
    assert_eq!(
        usual("a = 1\napproval_policy = \"never\"\n[t]\n"),
        "a = 1\n[t]\n"
    );
    assert_eq!(usual(LINE), "");
    assert_eq!(usual(""), "");
    assert_eq!(usual("a = 1\n"), "a = 1\n");
}

#[test]
fn what_a_file_says() {
    assert_eq!(seen(""), Seen::Usual);
    assert_eq!(seen("a = 1\n"), Seen::Usual);
    assert_eq!(seen(LINE), Seen::Set(Policy::Ask));
    assert_eq!(
        seen("approval_policy = \"never\"\n"),
        Seen::Other("never".into())
    );
    assert_eq!(
        seen("[approval_policy]\ngranular = true\n"),
        Seen::Other("table value".into())
    );
    assert_eq!(
        seen("approval_policy = 3\n"),
        Seen::Other("integer value".into())
    );
}

#[test]
fn text_that_is_no_toml_is_an_error_and_never_changed() {
    let bad = "approval_policy = \n";
    assert!(set(bad, Some(Policy::Ask)).is_err());
    assert!(set(bad, None).is_err());
    assert!(CODEX.asks().unwrap().policy_of(bad).is_err());
}

#[test]
fn an_edit_that_would_change_more_than_the_line_is_refused() {
    // The value runs over lines: replacing its first line would break it.
    let multi = "approval_policy = \"\"\"\nnever\n\"\"\"\n";
    assert!(set(multi, Some(Policy::Ask)).is_err());
    assert!(set(multi, None).is_err(), "taking out half of it too");
    // A quoted key is the same key to TOML, and a second would be a clash.
    let quoted = "\"approval_policy\" = \"never\"\n";
    assert!(set(quoted, Some(Policy::Ask)).is_err());
}

#[test]
fn a_crlf_file_stays_crlf() {
    assert_eq!(
        ask("a = 1\r\n[t]\r\n"),
        "a = 1\r\napproval_policy = \"on-request\"\r\n[t]\r\n"
    );
}

#[test]
fn a_key_envai_cannot_reach_is_its_failure_not_a_broken_file() {
    for text in [
        "\"approval_policy\" = \"never\"\n",
        "approval_policy.granular = 1\n",
    ] {
        let said = set(text, Some(Policy::Ask)).unwrap_err().to_string();
        assert!(
            said.contains("envai could not change just that one line"),
            "{text:?}: {said}"
        );
        assert!(!said.contains("not TOML"), "{text:?}: {said}");
    }
}
