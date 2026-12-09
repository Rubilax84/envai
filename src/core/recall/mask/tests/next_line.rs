//! A label that ends its line has its value on the next (`next_line`): past
//! the marks that only stand between (a fence, a rule, a trailing `\`, a
//! comment), a fenced block's body whole, and YAML's `name:`/`value:` pairs
//! and blocks (`yaml`).

use crate::core::recall::mask::mask;

fn masks(cases: &[(&str, &str)]) {
    for (text, shown) in cases {
        assert_eq!(mask(text), *shown, "{text:?}");
        assert_eq!(mask(shown), *shown, "masking twice: {text:?}");
    }
}

fn keeps(texts: &[&str]) {
    for text in texts {
        assert_eq!(mask(text), *text, "{text:?}");
    }
}

#[test]
fn a_fenced_value_is_masked_to_its_closing_fence() {
    masks(&[
        (
            "The password:\n```\nhunter2\n```",
            "The password:\n```\n[masked]\n```",
        ),
        (
            "Here is the admin password:\n```text\nhunter2\n```\nafter",
            "Here is the admin password:\n```text\n[masked]\n```\nafter",
        ),
        (
            "password:\n~~~\nhunter2\nhunter3\n~~~",
            "password:\n~~~\n[masked]\n~~~",
        ),
        ("password:\n```\nhunter2", "password:\n```\n[masked]"),
        // A code span on one line opens no fence.
        ("password:\n```hunter2```", "password:\n[masked]```"),
    ]);
    keeps(&[
        "password:\n```\nprocess.env.X\n```",
        "password:\n```\n```\nnext",
    ]);
}

#[test]
fn an_unclosed_fence_is_masked_only_as_far_as_its_bound() {
    let body = "hunter2\n".repeat(40);
    let text = format!("password:\n```\n{body}");
    let shown = mask(&text);
    assert!(
        shown.starts_with("password:\n```\n[masked]\nhunter2\n"),
        "{shown}"
    );
    assert_eq!(shown.matches("hunter2").count(), 40 - 16, "{shown}");
    assert_eq!(mask(&shown), shown);
    let wide = format!("{}\n", "w".repeat(200)).repeat(10);
    let shown = mask(&format!("password:\n```\n{wide}"));
    assert_eq!(shown.matches(&"w".repeat(200)).count(), 10 - 6, "{shown}");
}

#[test]
fn a_rule_under_the_label_is_passed_over() {
    masks(&[
        (
            "Password\n--------\nhunter2",
            "Password\n--------\n[masked]",
        ),
        ("password:\n---\nhunter2", "password:\n---\n[masked]"),
        ("Password\n===\nhunter2", "Password\n===\n[masked]"),
    ]);
}

#[test]
fn a_trailing_backslash_or_a_comment_leaves_the_value_to_the_next_line() {
    masks(&[
        ("password = \\\n  hunter2abc", "password = \\\n  [masked]"),
        (
            "password: # the db one\nhunter2abc",
            "password: # the db one\n[masked]",
        ),
        (
            "password: // the db one\nhunter2abc",
            "password: // the db one\n[masked]",
        ),
        // No value below: the comment is masked as any rest of a line.
        ("password = # the db one", "password = [masked]"),
        ("password: #hunter2abc\nnext", "password: [masked]\nnext"),
        // No label: the comment is masked, the next line kept.
        (
            "the password # see below\nfoo bar",
            "the password [masked]\nfoo bar",
        ),
    ]);
}

#[test]
fn the_plain_next_line_is_masked_as_before() {
    masks(&[("password:\nhunter2", "password:\n[masked]")]);
    keeps(&["password:\n  user: bob", "the password\nhunter2"]);
}

#[test]
fn a_secret_named_list_item_has_its_value_masked() {
    masks(&[
        (
            "- name: DB_PASSWORD\n  value: hunter2abc",
            "- name: DB_PASSWORD\n  value: [masked]",
        ),
        (
            "env:\n  - name: API_TOKEN\n    value: \"hunter2abc\"\n  - name: USER\n    value: bob",
            "env:\n  - name: API_TOKEN\n    value: \"[masked]\"\n  - name: USER\n    value: bob",
        ),
        (
            "- name: API_TOKEN\n  type: string\n  value: hunter2abc",
            "- name: API_TOKEN\n  type: string\n  value: [masked]",
        ),
        // The lines passed over are masked as any other.
        (
            "- name: API_TOKEN\n  password: hunter2abc\n  value: hunter3abc",
            "- name: API_TOKEN\n  password: [masked]\n  value: [masked]",
        ),
    ]);
    keeps(&[
        "- name: DB_PASSWORD\n  valueFrom:\n    secretKeyRef: x",
        "- name: DB_PASSWORD\n  value: ${DB_PASSWORD}",
        "- name: DB_PASSWORD\n- value: hunter2abc",
        "- name: API_TOKEN\n- name: USER\n  value: bob",
        "- name: DB_USER\n  value: bob",
        "name: API_TOKEN\nvalue: hunter2abc",
        "- name: API_TOKEN\n  nested:\n    value: hunter2abc",
    ]);
    // Read no further than its bound.
    let far = format!(
        "- name: API_TOKEN\n{}  value: hunter2abc",
        "  a: b\n".repeat(6)
    );
    assert_eq!(mask(&far), far);
}

#[test]
fn a_secret_named_yaml_block_has_its_value_or_default_masked() {
    masks(&[
        ("secret:\n  value: hunter2abc", "secret:\n  value: [masked]"),
        (
            "db_password:\n  description: x\n  default: hunter2abc\nnext: y",
            "db_password:\n  description: x\n  default: [masked]\nnext: y",
        ),
    ]);
    keeps(&[
        "password:\n  user: bob",
        "secret:\nvalue: hunter2abc",
        "secret:\n  value: process.env.X",
        "secret:\n  name: x\n  nested:\n    value: y",
    ]);
}
