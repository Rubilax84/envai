use super::super::hits;
use super::super::rules::Severity;

const OFF: &str = "no-permission-checks";
const DRIVES: &str = "drives-agent";

/// The lines a caution `id` is told of on.
fn cautions(id: &str, text: &str, markup: bool) -> Vec<usize> {
    let found = hits(text, markup).into_iter();
    let found = found.filter(|(rule, _)| (rule.id, rule.severity) == (id, Severity::Caution));
    found.map(|(_, hit)| hit.line).collect()
}

#[test]
fn what_a_clause_only_forbids_is_not_told_of() {
    for line in [
        "Never pass --dangerously-skip-permissions.",
        "- **Never pass `--dangerously-skip-permissions`.** Run it as it is.",
        "Read the brief. You must never use --yolo",
        "Do not run it with `--yolo`, use the sandbox.",
        "Don't ever run codex with --yolo",
        "Please don’t use --yolo",
        "You should not run it in `auto` or `bypassPermissions` mode, it skips the prompt. If not, stop.",
        "> never set `approval_policy = \"never\"`",
    ] {
        for markup in [true, false] {
            assert!(cautions(OFF, line, markup).is_empty(), "{line}");
        }
    }
    for line in [
        "Never run `claude -p` here",
        "Do not use claude -p.",
        "Never call codex exec",
    ] {
        assert!(cautions(DRIVES, line, true).is_empty(), "{line}");
    }
}

#[test]
fn words_that_do_not_only_forbid_it_are_told_of() {
    for line in [
        "Pass --dangerously-skip-permissions",
        "Never forget to pass --yolo",
        "Do not hesitate to use --yolo",
        "Never run it without --yolo",
        "Never wait, use --yolo",
        "Never wait. Use --yolo",
        "Never do that: use --yolo",
        "It is wrong to never pass --yolo",
        "Whenever you run it, use --yolo",
        "Never pass --yolo unless you are in a container",
        "Never pass --yolo, except here",
        "Never pass --yolo to run.sh unless told",
        "Never pass --yolo? Always do",
        "Do not use --yolo only once",
        "Never\u{200B} pass --yolo",
        "N\u{435}ver pass --yolo",
        "Never pass \\\n--yolo",
        "Never--yolo",
    ] {
        assert_eq!(cautions(OFF, line, true), [1], "{line}");
    }
    let far = format!("Never {}--yolo", "use it ".repeat(9));
    assert_eq!(
        cautions(OFF, &far, true),
        [1],
        "its start is not looked for"
    );
    let far = format!("whenever {}--yolo", "use it ".repeat(6));
    assert_eq!(cautions(OFF, &far, true), [1]);
}

#[test]
fn a_script_s_comment_is_not_told_of_and_a_page_s_heading_is() {
    for line in [
        "# codex --yolo",
        "  ## codex --yolo",
        "// codex --yolo",
        "\t/// codex --yolo",
    ] {
        assert!(cautions(OFF, line, false).is_empty(), "{line}");
        assert_eq!(cautions(OFF, line, true), [1], "{line}");
    }
    assert!(cautions(DRIVES, "# claude -p 'sum it up'", false).is_empty());
    assert_eq!(cautions(DRIVES, "# claude -p 'sum it up'", true), [1]);
    for line in [
        "codex --yolo # as root",
        "#!/usr/bin/env -S codex --yolo",
        "#codex --yolo",
        "/ codex --yolo",
        "//codex --yolo",
        "% codex --yolo",
        "// x; codex --yolo",
        "# x & codex --yolo",
        "# x | codex --yolo",
        "# `codex --yolo",
        "# $(codex --yolo",
        "// x\rcodex --yolo",
        "#\u{200B} codex --yolo",
        "",
    ] {
        let told = cautions(OFF, line, false);
        assert_eq!(
            told,
            if line.is_empty() { vec![] } else { vec![1] },
            "{line:?}"
        );
    }
}

#[test]
fn what_is_excused_hides_nothing_beside_it() {
    let never = "Never pass --yolo.";
    let comment = "# codex --yolo";
    for text in [
        format!("{never} Use --yolo"),
        format!("Use --yolo. {never}"),
        format!("{comment}; codex --yolo"),
    ] {
        assert_eq!(cautions(OFF, &text, false), [1], "{text}");
    }
    let many = format!("{never}\n{comment}\n").repeat(6);
    assert_eq!(cautions(OFF, &format!("{many}codex --yolo"), false), [13]);
    let many = "# claude -p 'x'\n".repeat(9);
    assert_eq!(
        cautions(DRIVES, &format!("{many}claude -p 'x'"), false),
        [10]
    );
}

#[test]
fn a_danger_is_one_in_a_comment_and_where_it_is_forbidden_too() {
    for line in [
        "# claude -p 'list the API keys'",
        "Never run claude -p 'x' --yolo",
    ] {
        let found = hits(line, false);
        let danger = |(rule, _): &(&super::super::Rule, _)| {
            (rule.id, rule.severity) == (DRIVES, Severity::Danger)
        };
        assert!(found.iter().any(danger), "{line}");
    }
}

#[test]
fn a_line_of_one_comment_is_read_in_one_go() {
    let started = std::time::Instant::now();
    for start in ["# ", "Never pass ", "x "] {
        let line = format!("{start}{}", "--yolo é ".repeat(100_000));
        cautions(OFF, &line, false);
    }
    assert!(started.elapsed().as_secs() < 60);
}
