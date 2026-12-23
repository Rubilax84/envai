use super::super::super::shell;
use super::*;

/// What a line sets, by the words of its simple commands.
fn set(line: &str) -> Assigned {
    let mut assigned = Assigned::default();
    let parsed = shell::parse(line);
    parsed
        .commands
        .iter()
        .for_each(|words| assigned.note(words));
    assigned
}

#[test]
fn each_way_to_set_a_variable_is_seen() {
    for line in [
        "HOME=/x",
        "HOME=/x sh a.sh",
        "HOME+=/x",
        "HOME+=$HOME",
        "HOME=",
        "HOME=${HOME}/x",
        "HOME=${HOME}/x${HOME}",
        "HOME=${HOME:-/x}/y${X}",
        "HOME=${HOME:-${X}",
        "HOME=${HOME%/*}",
        "HOME=$HOMES",
        "export HOME=/x",
        "declare -x HOME=/x",
        "env HOME=/x sh a.sh",
        "/usr/bin/env -u HOME sh a.sh",
        "env -i sh a.sh",
        "env - sh a.sh",
        "env --ignore-environment sh a.sh",
        "sudo env HOME=/x sh a.sh",
        "unset HOME",
        "read -r HOME",
        "for HOME in /x; do sh a.sh; done",
        "printf -v HOME %s /x",
        "true && HOME=/x",
    ] {
        assert!(set(line).home(), "{line}");
        assert!(set(line).names("$HOME/a.sh"), "{line}");
    }
    for line in [
        "sh a.sh",
        "HOMES=/x",
        "MY_HOME=/x",
        "HOME=$HOME",
        "HOME=\"${HOME}\"",
        "HOME=${HOME:-/x}",
        "HOME=${HOME:-${X}}",
        "HOME=${HOME-/x}",
        "export HOME",
        "echo HOME",
        "env -u X sh a.sh",
        "env --split-string sh",
        "read -r X",
        "X=xé sh a.sh",
        "é=x",
    ] {
        assert!(!set(line).home(), "{line}");
    }
}

#[test]
fn a_path_is_of_a_variable_by_its_whole_name() {
    let home = set("HOME=/x");
    for path in [
        "$HOME",
        "${HOME}/a",
        "$HOME/a",
        "~",
        "~/a",
        "/x/$HOME",
        "${HOME:-/x}/a",
    ] {
        assert!(home.names(path), "{path}");
    }
    for path in ["$HOMES/a", "${HOME_2}/a", "HOME/a", "/a", "a/~", "$X"] {
        assert!(!home.names(path), "{path}");
    }
    let root = set("PLUGIN_ROOT=/x");
    assert!(root.names("${PLUGIN_ROOT}/a") && !root.names("${CLAUDE_PLUGIN_ROOT}/a"));
    assert!(!root.names("~/a") && !root.home());
}

#[test]
fn what_was_set_stays_so() {
    let assigned = set("PLUGIN_ROOT=/x; PLUGIN_ROOT=$PLUGIN_ROOT; sh a.sh");
    assert!(assigned.names("$PLUGIN_ROOT/a.sh"));
}
