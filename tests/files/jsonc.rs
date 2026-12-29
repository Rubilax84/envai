use envai::core::jsonc::{text_of, with_text, with_value, within, without};
use serde_json::json;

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
    assert_eq!(without(last, KEY).unwrap(), "{\n  \"x\": 1\n}");
    let noted = "{\n  \"x\": 1, // x\n  \"a.b\": 2\n}";
    assert_eq!(without(noted, KEY).unwrap(), "{\n  \"x\": 1 // x\n}");
    let trailing = "{\n  \"x\": 1,\n  \"a.b\": 2,\n}";
    assert_eq!(
        without(trailing, KEY).unwrap(),
        "{\n  \"x\": 1,\n}",
        "as it was written"
    );
    let strict = "{\"x\": [1], \"y\": {}, \"a.b\": 2}";
    let gone = without(strict, KEY).unwrap();
    assert_eq!(gone, "{\"x\": [1], \"y\": {}}");
    serde_json::from_str::<serde_json::Value>(&gone).unwrap();
    let commented = "{\"x\": 1, // c\n \"a.b\": 2}";
    assert_eq!(without(commented, KEY).unwrap(), "{\"x\": 1 // c\n }");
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

#[test]
fn a_value_over_several_lines_is_indented_as_its_key() {
    let value = json!({"x": [1]});
    let cases = [
        (
            "",
            "{\n    \"a.b\": {\n      \"x\": [\n        1\n      ]\n    }\n}\n",
        ),
        (
            "{}",
            "{\n    \"a.b\": {\n      \"x\": [\n        1\n      ]\n    }\n}",
        ),
        (
            "{\n    \"y\": 2\n}",
            "{\n    \"a.b\": {\n      \"x\": [\n        1\n      ]\n    },\n    \"y\": 2\n}",
        ),
        (
            "{\n\t\"a.b\": 0\n}",
            "{\n\t\"a.b\": {\n\t  \"x\": [\n\t    1\n\t  ]\n\t}\n}",
        ),
        ("{\"a.b\": 0}", "{\"a.b\": {\n  \"x\": [\n    1\n  ]\n}}"),
        (
            "{\"y\": 1, \"a.b\": 0}",
            "{\"y\": 1, \"a.b\": {\n  \"x\": [\n    1\n  ]\n}}",
        ),
    ];
    for (source, expected) in cases {
        let with = with_value(source, KEY, &value).unwrap();
        assert_eq!(with, expected, "{source:?}");
        let back: serde_json::Value =
            serde_json::from_str(&text_of(&with, KEY).unwrap().unwrap()).unwrap();
        assert_eq!(back, value);
    }
    let with = with_value(BY_HAND, KEY, &value).unwrap();
    assert!(
        with.starts_with(
            "// mine\n{\n    \"a.b\": {\n      \"x\": [\n        1\n      ]\n    },\n  // the font"
        ),
        "{with}"
    );
}

#[test]
fn the_object_under_a_key_is_changed_and_every_other_byte_stays() {
    let source = "// top\n{\n    \"b\": 1,\n    \"p\": { \"x\":  [1,2], /* c */ \"y\": 2 },\n    \"a\": 3 // end\n}\n";
    let after = within(source, "p", |inner| {
        assert_eq!(inner, "{ \"x\":  [1,2], /* c */ \"y\": 2 }");
        Ok(inner.replace("\"y\": 2", "\"y\": 3"))
    })
    .unwrap();
    assert_eq!(after, source.replace("\"y\": 2", "\"y\": 3"));
    // No such key, or nothing at all: as it is, and `edit` is not asked.
    let never = |_: &str| -> anyhow::Result<String> { panic!("asked") };
    assert_eq!(within(source, "zz", never).unwrap(), source);
    assert_eq!(within("", "p", never).unwrap(), "");
    // What cannot be read, or what `edit` refuses, is an error.
    assert!(within("[1]", "p", |t| Ok(t.into())).is_err());
    assert!(within(source, "p", |_| anyhow::bail!("no")).is_err());
    assert!(within("{\"p\": {}, \"p\": {}}", "p", |t| Ok(t.into())).is_err());
    let nested = within("{\"p\": {}}", "p", |inner| {
        with_value(inner, "k", &json!([1]))
    })
    .unwrap();
    assert!(nested.starts_with("{\"p\": {"), "{nested}");
    assert!(text_of(&nested, "p").unwrap().unwrap().contains("\"k\""));
}
