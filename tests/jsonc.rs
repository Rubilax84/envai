use envai::core::jsonc::{text_of, with_text, without};

const KEY: &str = "a.b";

const BY_HAND: &str = r#"// mine
{
  // the font
  "editor.fontSize": 14, /* big, "really" */
  "a": {"a.b": "another's", "x": ["}", "\"", 1 /* ] */]},
  "done": true // the last
}
"#;

#[test]
fn a_value_is_put_in_first_and_taken_out_without_a_trace() {
    for source in [
        BY_HAND,
        "{}",
        "{}\n",
        "{\n}\n",
        "{ \"x\": 1 }",
        "{\"x\":1,}",
        "{\r\n\t\"x\": null,\r\n}",
        "\u{feff}{\"x\": \"ы\"}",
        "{\n\n  \"x\": [1, {}]\n}",
    ] {
        assert_eq!(text_of(source, KEY).unwrap(), None, "{source}");
        let with = with_text(source, KEY, "/a \"b\"/ы").unwrap();
        let found = text_of(&with, KEY).unwrap();
        assert_eq!(found.as_deref(), Some("/a \"b\"/ы"), "{with}");
        let back = without(&with, KEY).unwrap();
        match source.contains(':') {
            true => assert_eq!(back, source),
            false => assert_eq!(back.split_whitespace().collect::<String>(), "{}"),
        }
        assert_eq!(without(source, KEY).unwrap(), source, "nothing to take");
    }
}

#[test]
fn it_is_written_as_the_lines_around_it() {
    let with = with_text(BY_HAND, KEY, "/w").unwrap();
    let expected = BY_HAND.replace("  // the font", "    \"a.b\": \"/w\",\n  // the font");
    assert_eq!(with, expected);
    let tabs = with_text("{\r\n\t\"x\": 1\r\n}", KEY, "/w").unwrap();
    assert!(
        tabs.starts_with("{\n    \"a.b\": \"/w\",\r\n\t\"x\""),
        "{tabs:?}"
    );
    let two = with_text("{\n  \"x\": 1\n}", KEY, "/w").unwrap();
    assert_eq!(two, "{\n  \"a.b\": \"/w\",\n  \"x\": 1\n}");
    for empty in ["", " \n"] {
        let new = with_text(empty, KEY, "/w").unwrap();
        assert_eq!(new, "{\n    \"a.b\": \"/w\"\n}\n");
    }
}

#[test]
fn one_that_is_there_is_replaced_where_it_stands() {
    for (value, read) in [
        ("\"old\"", "old"),
        ("null", "null"),
        ("12", "12"),
        ("[1, \"}\"]", "[1, \"}\"]"),
        ("true", "true"),
    ] {
        let source = format!("{{\n  \"x\": 1,\n  \"a.b\" : {value}/* so */,\n  \"y\": 2\n}}");
        assert_eq!(text_of(&source, KEY).unwrap().as_deref(), Some(read));
        let with = with_text(&source, KEY, "/w").unwrap();
        assert_eq!(with, source.replace(value, "\"/w\""));
        let gone = without(&source, KEY).unwrap();
        assert_eq!(text_of(&gone, KEY).unwrap(), None);
        assert!(gone.contains("\"x\": 1,") && gone.contains("\"y\": 2"));
    }
    let escaped = r#"{"a.b": "x"}"#;
    assert_eq!(text_of(escaped, KEY).unwrap().as_deref(), Some("x"));
}

#[test]
fn the_last_one_and_one_behind_a_comment_go_too() {
    let last = "{\n  \"x\": 1,\n  \"a.b\": \"/w\"\n}";
    assert_eq!(without(last, KEY).unwrap(), "{\n  \"x\": 1,\n}");
    let behind = "{ // c\n  \"a.b\": \"/w\" }";
    let gone = without(behind, KEY).unwrap();
    assert_eq!(gone, "{ // c\n   }");
    assert_eq!(text_of(&gone, KEY).unwrap(), None);
    assert_eq!(without("", KEY).unwrap(), "");
    assert_eq!(text_of("", KEY).unwrap(), None);
}

#[test]
fn what_cannot_be_understood_is_not_touched() {
    for source in [
        "[]",
        "{",
        "{\"x\"}",
        "{\"x\": }",
        "{\"x\": 1",
        "{\"x\": 1} y",
        "{\"x\": [1}",
        "{\"x\": \"1}",
        "{\"x\": \"\\",
        "{x: 1}",
        "{/* \"x\": 1}",
        "{\"x\": 1 \"y\": 2}",
        "{\"x\": 1 \"}",
        "{\"a.b\": 1, \"a.b\": 2}",
        "// only a comment",
    ] {
        assert!(text_of(source, KEY).is_err(), "{source}");
        assert!(with_text(source, KEY, "/w").is_err(), "{source}");
        assert!(without(source, KEY).is_err(), "{source}");
    }
}
