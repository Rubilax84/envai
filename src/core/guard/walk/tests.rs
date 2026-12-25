use super::values::{TOLD_BYTES, VALUE_BYTES, VALUES};
use super::*;
use crate::core::scan::ran::lines;

const HOME: &str = "/Users/me";

/// What the last command of `command` writes to, past the ones before it.
fn targets(command: &str) -> Vec<String> {
    let mut walk = Walk::new(Path::new(HOME), Some(Path::new("/work")));
    let mut last = Vec::new();
    for line in lines(command) {
        for words in &line.commands {
            last = walk.targets(words);
            walk.pass(words, line.lasts);
        }
    }
    last.into_iter().map(|target| target.0).collect()
}

#[test]
fn a_command_writes_where_its_words_say() {
    for (command, written) in [
        ("echo x > a", "/work/a"),
        ("echo x >> ~/.zshrc", "/Users/me/.zshrc"),
        ("cp -p a b /c", "/c"),
        ("ln -s a b", "/work/b"),
        ("install -m 600 a b", "/work/b"),
        ("rsync -a a/ b", "/work/b"),
        ("rm -f a", "/work/a"),
        ("echo x | tee -a a", "/work/a"),
        ("touch a", "/work/a"),
        ("sed -i s/a/b/ f", "/work/f"),
        ("sudo tee /etc/x", "/etc/x"),
    ] {
        assert_eq!(targets(command), [written], "{command}");
    }
    // A file moved away is gone from where it was.
    for command in [
        "rm a b",
        "mv a ./c/../b",
        "cp -t a b",
        "ln --target-directory a b",
    ] {
        assert_eq!(targets(command), ["/work/a", "/work/b"], "{command}");
    }
    assert_eq!(targets("rsync -t a b"), ["/work/b"]);
}

#[test]
fn a_command_that_only_reads_writes_nowhere() {
    for command in ["sed -n 1,5p f", "cat f", "cat < f", "ls", "cp"] {
        assert!(targets(command).is_empty(), "{command}");
    }
}

#[test]
fn names_and_folders_set_before_are_followed() {
    for (command, written) in [
        ("D=/a; echo x > $D/b", "/a/b"),
        ("export D=/a; echo x > ${D}/b", "/a/b"),
        ("D=/a; E=$D/b; echo x > $E", "/a/b"),
        ("cd /a && echo x > b", "/a/b"),
        ("cd sub && echo x > b", "/work/sub/b"),
        ("cd && echo x > b", "/Users/me/b"),
        ("echo x > $HOME/b", "/Users/me/b"),
        ("HOME=/tmp/h; echo x > ~/b", "/tmp/h/b"),
        // A value for one command says nothing of the next ones.
        ("HOME=/tmp/h ls; echo x > ~/b", "/Users/me/b"),
    ] {
        assert_eq!(targets(command), [written], "{command}");
    }
}

#[test]
fn what_is_not_known_stays_as_written() {
    assert_eq!(targets("echo x > $D/b"), ["$D/b"]);
    assert_eq!(targets("echo x > ${D:-a}/b"), ["${D:-a}/b"]);
    assert_eq!(targets("cd $D; echo x > b"), ["b"]);
    assert_eq!(targets("cd $D; cd /a; echo x > b"), ["/a/b"]);
    // What a subshell or a pipe sets is gone after it, or may be.
    assert_eq!(targets("(cd /tmp); echo x > b"), ["b"]);
    assert_eq!(targets("cd /tmp | cat; echo x > b"), ["b"]);
    assert_eq!(targets("D=/a; ( D=/tmp ); echo x > $D/b"), ["$D/b"]);
    assert_eq!(targets("pushd /tmp; popd; echo x > b"), ["b"]);
    let nowhere = Walk::new(Path::new(HOME), None);
    assert_eq!(nowhere.target("a").0, "a");
}

#[test]
fn scratch_is_known_by_where_it_leads() {
    let walk = Walk::new(Path::new(HOME), Some(Path::new("/work")));
    for path in [
        "/tmp/a",
        "/private/tmp/a",
        "/var/folders/x/a",
        "/dev/null",
        "$TMPDIR/a",
        "$(mktemp -d)/a",
    ] {
        assert!(walk.target(path).is_scratch(), "{path}");
    }
    for path in [
        "a",
        "/tmpfile",
        "/tmp/../Users/me/.zshrc",
        "$D/a",
        "~/tmp/a",
    ] {
        assert!(!walk.target(path).is_scratch(), "{path}");
    }
}

#[test]
fn values_do_not_grow_without_end() {
    let mut command = "A=xxxxxxxxxxxxxxxx;".to_owned();
    for _ in 0..40 {
        command.push_str("A=$A$A;");
    }
    command.push_str("echo x > /$A");
    assert!(targets(&command)[0].len() <= VALUE_BYTES + 1);
    let command = format!("A={}; echo x > /{}", "x".repeat(500), "$A".repeat(20_000));
    assert!(targets(&command)[0].len() <= 2 * 40_001 + TOLD_BYTES + 500);
    let mut many: String = (0..VALUES).map(|n| format!("A{n}=/a;")).collect();
    many.push_str("LAST=/a; echo x > $LAST/b");
    assert_eq!(targets(&many), ["$LAST/b"]);
}
