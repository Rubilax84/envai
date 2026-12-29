//! One key = value line of a TOML file as text: in the root and in a table,
//! with the rest of the file left as written.

use envai::core::toml_lines::{Lines, parse};

const KEY: &str = "approval_policy";
const VALUE: &str = "\"on-request\"";

fn put_root(text: &str) -> String {
    let lines = Lines::of(text);
    lines.put(&lines.root(), KEY, VALUE)
}

fn take_root(text: &str) -> String {
    let lines = Lines::of(text);
    match lines.key_in(&lines.root(), KEY) {
        Some(at) => lines.without(at),
        None => text.to_owned(),
    }
}

fn put_in(text: &str, table: &str) -> Option<String> {
    let lines = Lines::of(text);
    let span = lines.table(&[table.to_owned()])?;
    Some(lines.put(&span, "k", "1"))
}

#[test]
fn the_root_gets_a_line_in_an_empty_text() {
    assert_eq!(put_root(""), format!("{KEY} = {VALUE}\n"));
}

#[test]
fn the_root_gets_its_line_before_the_first_header_and_after_its_own_lines() {
    assert_eq!(
        put_root("[a]\nx = 1\n"),
        format!("{KEY} = {VALUE}\n[a]\nx = 1\n")
    );
    assert_eq!(
        put_root("model = \"m\"\n\n[a]\nx = 1\n"),
        format!("model = \"m\"\n{KEY} = {VALUE}\n\n[a]\nx = 1\n"),
        "after the last line of its own, before the blank line"
    );
    assert_eq!(
        put_root("[[a]]\nx = 1\n"),
        format!("{KEY} = {VALUE}\n[[a]]\nx = 1\n"),
        "a table of an array is a header too"
    );
}

#[test]
fn a_last_root_line_without_an_ending_gets_one() {
    assert_eq!(
        put_root("model = \"m\""),
        format!("model = \"m\"\n{KEY} = {VALUE}\n")
    );
}

#[test]
fn the_root_replaces_the_value_and_keeps_the_rest_of_the_line() {
    let bare = format!("  {KEY}   =   never   # mine\n[a]\n");
    assert_eq!(
        put_root(&bare),
        format!("  {KEY}   =   {VALUE}   # mine\n[a]\n")
    );
    let quoted = format!("{KEY} = 'on failure' # why\n");
    assert_eq!(put_root(&quoted), format!("{KEY} = {VALUE} # why\n"));
    let text = format!("{KEY} = \"a # b\"\n");
    assert_eq!(
        put_root(&text),
        format!("{KEY} = {VALUE}\n"),
        "a # in a string"
    );
}

#[test]
fn a_key_that_only_starts_like_it_is_not_it() {
    let text = format!("{KEY}_more = 1\n");
    assert_eq!(put_root(&text), format!("{text}{KEY} = {VALUE}\n"));
    let lines = Lines::of(&text);
    assert_eq!(lines.key_in(&lines.root(), KEY), None);
}

#[test]
fn the_root_takes_its_line_out_and_an_absent_key_is_no_change() {
    let text = format!("a = 1\n{KEY} = \"never\"\n\n[t]\n{KEY} = \"x\"\n");
    assert_eq!(take_root(&text), "a = 1\n\n[t]\napproval_policy = \"x\"\n");
    assert_eq!(take_root("a = 1\n[t]\n"), "a = 1\n[t]\n");
    assert_eq!(take_root(""), "");
}

#[test]
fn a_key_in_a_table_is_not_the_roots() {
    let text = format!("[t]\n{KEY} = \"x\"\n");
    let lines = Lines::of(&text);
    assert_eq!(lines.key_in(&lines.root(), KEY), None);
    assert_eq!(take_root(&text), text);
}

#[test]
fn a_table_is_found_by_any_of_its_names_and_ends_at_the_next_header() {
    let text = "[a.\"b\"] # c\nx = 1\n\n[a.b.c]\ny = 2\n";
    let names = ["a.b".to_owned(), "a.\"b\"".to_owned()];
    let lines = Lines::of(text);
    let span = lines.table(&names).unwrap();
    assert_eq!(
        lines.put(&span, "k", "1"),
        "[a.\"b\"] # c\nx = 1\nk = 1\n\n[a.b.c]\ny = 2\n"
    );
    assert!(lines.table(&["a.x".to_owned()]).is_none());
    assert!(
        put_in("[a]\nx = 1", "a")
            .unwrap()
            .ends_with("x = 1\nk = 1\n")
    );
}

#[test]
fn the_files_line_ending_is_kept() {
    assert_eq!(
        put_root("a = 1\r\n[t]\r\n"),
        format!("a = 1\r\n{KEY} = {VALUE}\r\n[t]\r\n")
    );
    assert_eq!(
        put_root("a = 1"),
        format!("a = 1\n{KEY} = {VALUE}\n"),
        "a file with no ending uses a plain one"
    );
    assert_eq!(
        put_root("a = 1\r\nb = 2"),
        format!("a = 1\r\nb = 2\r\n{KEY} = {VALUE}\r\n")
    );
    assert_eq!(
        take_root(&format!("a = 1\r\n{KEY} = 1\r\nb = 2\r\n")),
        "a = 1\r\nb = 2\r\n"
    );
}

#[test]
fn text_that_is_no_toml_says_which_file() {
    let said = parse("a = \n", "config.toml").unwrap_err().to_string();
    assert!(
        said.starts_with("config.toml is not TOML envai can read"),
        "{said}"
    );
    assert!(parse("a = 1\n", "config.toml").is_ok());
}

#[test]
fn an_error_names_the_line_and_never_quotes_what_is_on_it() {
    let text = "a = 1\nenv = { TOKEN = \"sk-SECRETSECRETSECRET\" \n";
    let said = parse(text, "config.toml").unwrap_err().to_string();
    assert!(!said.contains("SECRET"), "{said}");
    assert!(
        said.starts_with("config.toml is not TOML envai can read, line 2: "),
        "{said}"
    );
}
