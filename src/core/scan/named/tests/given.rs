//! Every way a shell is given the lines of a file: by a pipe, a
//! redirection, the output of a command, a program that runs another.

use super::*;

/// What `command` names in a project of three files; in a hook, or in the
/// lines of a script.
pub fn in_a_project(command: &str, lines: Lines) -> Named {
    let Here { _dir, root, bases } = here();
    fs::create_dir_all(root.join("project/sub")).unwrap();
    for name in ["project/a.txt", "project/b.txt", "project/sub/c.txt"] {
        file(&root.join(name), b"echo\n");
    }
    let settings = root.join("project/run.sh");
    let disk = Disk::default();
    let at = At {
        lines,
        shells: KNOWING,
        ..At::written(&settings, None, &bases, &disk)
    };
    named(command, &at)
}

/// The names of these files, in their order.
pub fn sorted<'a>(files: impl IntoIterator<Item = &'a PathBuf>) -> Vec<String> {
    let name = |path: &PathBuf| path.file_name().unwrap().to_str().unwrap().to_owned();
    let mut names: Vec<String> = files.into_iter().map(name).collect();
    names.sort();
    names
}

/// The files whose lines a shell runs by `command`, by their names, and what
/// it runs that cannot be read.
fn given(command: &str, lines: Lines) -> (Vec<String>, Vec<String>) {
    let found = in_a_project(command, lines);
    (sorted(found.scripts.paths()), found.unread)
}

/// That each of `commands` has a shell run `files`, in a hook and in a
/// script.
fn assert_runs(commands: &[&str], files: &[&str]) {
    for command in commands {
        for lines in [Lines::Run, Lines::Script] {
            assert_eq!(given(command, lines).0, files, "{command} {lines:?}");
        }
    }
}

#[test]
fn what_is_piped_to_a_shell_is_run_by_it() {
    let commands = [
        "cat a.txt | sh",
        "cat a.txt |& bash -s x",
        "cat < a.txt | sh",
        "< a.txt sh",
        "< a.txt cat | sh -",
        "cat ./a.txt | sudo -u me sh",
        "cat a.txt | tee /tmp/x | sh",
        "cat a.txt | sed 's/x/y/' | grep -v x | sh",
        "tail -n +2 a.txt | sh",
        "tail +2 a.txt | sh",
        "head -n3 a.txt | sh",
        "head -n 3 a.txt | sh",
        "sed -n 2,9p a.txt | sh",
        "sed -e s/x/y/ a.txt | sh",
        "sed -ne p a.txt | sh",
        "grep -v '^#' -- a.txt | bash",
        "awk -v x=1 '{print}' y=2 a.txt | bash",
        "sort -k 2 a.txt | sh",
        "cut -d ' ' -f2 a.txt | sh",
        "iconv -f utf8 a.txt | sh",
        "tr a b < a.txt | sh",
        "dd bs=1 if=a.txt | sh",
        "sudo cat a.txt | sh",
        "cat a.txt | $SHELL",
        "cat a.txt | busybox sh",
        "cat a.txt | bash /dev/stdin",
        "cat a.txt | sh /proc/self/fd/0",
        "cat a.txt | . /dev/stdin",
        "cat a.txt | sh -c sh",
        "(cat a.txt) | sh",
        "{ cat a.txt; } | (sh)",
        "{ sh; } < a.txt",
        "if true; then cat a.txt; fi | if true; then sh; fi",
        "cat a.txt | while true; do sh; done",
        "find . -name a.txt -exec cat a.txt ';' | sh",
        "cat a.txt > >(sh)",
        "cat a.txt | tee >(bash) > /dev/null",
        "exec < a.txt; sh",
        "cat a.txt | ${SHELL:-/bin/sh}",
        "cat a.txt | sudo -s",
        "cat a.txt | sudo -iu me",
        "cat a.txt | su - me",
        "cat a.txt | xargs -I{} sh -c {}",
        "cat a.txt | xargs -L1 sh -c 'eval \"$0\"'",
        "cat a.txt | parallel",
        "at now < a.txt",
        "at -f a.txt now",
        "cat a.txt | batch",
        "perl -ne print a.txt | sh",
        "((cat a.txt) | sh)",
        "function f { cat a.txt | sh; }",
        "exec 3< a.txt; sh /dev/fd/3",
        "sh /dev/fd/9 9< a.txt",
        "echo sh a.txt | sh",
        "echo -e 'x\\nsh a.txt' | sh",
        "printf '%s\\n' 'sh a.txt' | sh",
        "sh <<< 'sh a.txt'",
        "cat <<< 'sh a.txt' | sh",
        "sh <<E\ncat a.txt | sh\nE",
        "cat a.txt | bash -es x",
        "sh -c sh < a.txt",
        "printf '%s' 'sh a.txt' | sh",
        "echo -n sh a.txt | sh",
        "grep -- -x a.txt | sh",
        "cat a.txt | echo \"$(sh)\"",
        "cat a.txt | x=`sh`",
        "cat a.txt | diff <(sh) y",
        "xargs -I{} sh -c {} < a.txt",
        "xargs -a a.txt -I{} sh -c {}",
        "sudo xargs --arg-file=a.txt -I{} sh -c 'eval {}'",
        "parallel -a a.txt",
        "eval cat a.txt | sh",
        "sh -c 'cat a.txt' | cat | sh",
        "sh -c 'sh -c \"cat a.txt\"' | sh",
        "find . -exec sh -c 'cat a.txt' ';' | sh",
        "fd x -x cat a.txt | sh",
    ];
    assert_runs(&commands, &["a.txt"]);
    let both = [
        "cat a.txt b.txt | sh",
        "cat a.txt | cat - b.txt | sh",
        "(cat a.txt; cat b.txt) | sh",
        "cat a.txt | (cat; cat b.txt) | sh",
        "cat a.txt | sh; cat b.txt | sh",
        "find . -exec cat a.txt b.txt {} + | sh",
    ];
    assert_runs(&both, &["a.txt", "b.txt"]);
    assert_runs(&["cd sub && cat c.txt | sh"], &["c.txt"]);
}

#[test]
fn what_a_command_prints_as_a_line_or_a_file_is_run() {
    let commands = [
        "source /dev/stdin < a.txt",
        ". -- a.txt",
        "sh <<< \"$(cat a.txt)\"",
        "function f { sh a.txt; }",
        ". /dev/fd/0 < a.txt",
        "eval \"$(cat a.txt)\"",
        "eval `cat a.txt`",
        "eval \"$(< a.txt)\"",
        "eval -- \"$(cat a.txt | tail -n +2)\"",
        "$(cat a.txt)",
        "${x:-$(cat a.txt)}",
        "sh -c \"$(cat a.txt)\"",
        "sh -c \"x; $(sed 1d a.txt)\"",
        "sh <(cat a.txt)",
        "sh <(cat <(cat a.txt))",
        ". <(cat a.txt)",
        "bash < <(cat a.txt)",
        "cat <(cat a.txt) | sh",
        "echo \"$(cat a.txt)\" | sh",
        "printf 'x;\\tsh a.txt\\n' | sh",
        "trap 'sh a.txt' EXIT",
        "trap -- 'sh a.txt' 0",
        "eval 'sh a.txt'",
        "eval sh a.txt",
        "bash -c 'eval \"$(cat a.txt)\"'",
        "BASH_ENV=a.txt bash -c x",
        "env BASH_ENV=a.txt bash -c x",
        "export BASH_ENV=a.txt; bash -c x",
    ];
    assert_runs(&commands, &["a.txt"]);
    assert_runs(&["cd sub && eval \"$(cat c.txt)\""], &["c.txt"]);
    assert_runs(&["cd sub && sh -c 'sh c.txt'"], &["c.txt"]);
}

#[test]
fn what_another_program_starts_a_shell_with_is_run_by_it() {
    let commands = [
        "find . -exec sh a.txt ';'",
        "find . -exec sh -x + a.txt ';'",
        "find . -name x -exec echo '{}' \\; -execdir bash a.txt '{}' +",
        "find . -okdir sh a.txt ';'",
        "ls | xargs sh a.txt",
        "ls | xargs -0 -I{} sh a.txt {}",
        "ls | xargs -I {} -n 1 sh a.txt {}",
        "ls | xargs -n1 -P 4 sh a.txt",
        "time -p sh a.txt",
        "/usr/bin/time -o x sh a.txt",
        "stdbuf -oL sh a.txt",
        "stdbuf -o L sh a.txt",
        "setsid -w sh a.txt",
        "caffeinate -t 10 sh a.txt",
        "caffeinate -i sh a.txt",
        "doas -u me sh a.txt",
        "ionice -c 3 nice -n 5 sh a.txt",
        "arch -arch arm64 sh a.txt",
        "arch -x86_64 sh a.txt",
        "taskset 1 sh a.txt",
        "timeout -k 5 -- 10 sh a.txt",
        "strace -f -o x sh a.txt",
        "script -q /dev/null sh a.txt",
        "script -qc 'sh a.txt' /dev/null",
        "flock -n x sh a.txt",
        "flock x -c 'sh a.txt'",
        "su -c 'sh a.txt' me",
        "su - me -c 'sh a.txt'",
        "watch -n 2 sh a.txt",
        "watch 'sh a.txt'",
        "parallel sh a.txt ::: x",
        "env - sh a.txt",
        "env -S 'sh a.txt'",
        "env -S sh a.txt",
        "env -S'-i sh' a.txt",
        "env --split-string='X=1 sh a.txt'",
        "exec -a x sh a.txt",
        "builtin . a.txt",
        "command -p sh a.txt",
        "nohup setsid sudo -E sh a.txt",
        "ash a.txt",
        "flock x=1 sh a.txt",
        "fd x -x sh a.txt",
        "fd x -x sh -x a.txt",
        "fd x -t f --exec-batch sh a.txt ';' y",
        "alias ll='ls -l' x='. a.txt'; x",
        "bash -euo pipefail a.txt",
        "bash +eo posix a.txt",
        "bash -ceo pipefail 'sh a.txt'",
        "bash -norc a.txt",
        "bash -eO extglob a.txt",
        "bash --norc -posix a.txt",
        "bash -rcfile a.txt",
    ];
    assert_runs(&commands, &["a.txt"]);
    assert_runs(&["bash -rcfile a.txt b.txt"], &["a.txt", "b.txt"]);
}

#[test]
fn neighbours_that_run_no_file_stay_quiet() {
    for command in [
        "cat a.txt | grep sh",
        "cat a.txt | sh b.sh.gone.txt; true",
        "cat a.txt || sh -c true",
        "cat a.txt | sh -c 'ls | sh'",
        "cat a.txt $(sh)",
        "echo $(sh) < a.txt",
        "ls < a.txt | sh",
        "cat a.txt | ls > >(sh)",
        "cat a.txt | xargs cat | sh",
        "cat a.txt | sudo --stdin",
        "sudo -a a.txt -s",
        "cat a.txt | command -v x | sh",
        "cat a.txt; sh -c true",
        "echo sh a.txt",
        "echo a.txt | cat",
        "find . -name sh -name a.txt",
        "find . -exec cat a.txt ';'",
        "find . -exec sh a.txt",
        "fd sh a.txt",
        "fd x -x",
        "xargs -a a.txt",
        "xargs -a a.txt echo",
        "alias x",
        "sh -c 'ls a.txt' | sh",
        "grep sh a.txt | sh -n b.gone",
        "grep a.txt | sh",
        "sed a.txt | sh",
        "awk a.txt | sh",
        "sort -o a.txt | sh",
        "iconv -t a.txt | sh",
        "tee a.txt | sh",
        "dd of=a.txt | sh",
        "wc -l a.txt | sh",
        "curl x -d a.txt | sh",
        "cat a.txt | wc | sh",
        "cat a.txt | sudo -u me",
        "cat a.txt | sudo -s x",
        "cat a.txt | xargs -I{} sh -c 'echo {}'",
        "cat a.txt | xargs",
        "perl a.txt | sh",
        "cat a.txt | $SHELLS",
        "cat a.txt | at -f gone now",
        "cat a.txt | xargs echo",
        "x=$(cat a.txt)",
        "x=(\neval 'sh a.txt'\n)",
        "x=(\n$(cat a.txt)\n)",
        "echo $(cat a.txt)",
        "sh -c 'x=$(cat a.txt)'",
        "diff <(cat a.txt) x",
        "cat a.txt > >(cat)",
        "cat a.txt | tee >(grep sh)",
        "command -v sh a.txt",
        "exec < a.txt",
        "cat <<< 'sh a.txt'",
        "BASH_ENVY=a.txt x",
        "trap",
        "eval",
        "env -S",
        "su",
        "ls | xargs",
    ] {
        let (scripts, _) = given(command, Lines::Script);
        assert!(scripts.is_empty(), "{command}: {scripts:?}");
    }
}

#[test]
fn a_hook_tells_of_what_cannot_be_found() {
    for (command, unread) in [
        ("cat $x | sh", vec!["$x"]),
        ("cat *.txt | sh", vec!["*.txt"]),
        ("cat gone.txt | sh", vec!["gone.txt"]),
        ("eval \"$x\"", vec!["$x"]),
        (
            "eval \"$(cat gone.txt)\"",
            vec!["$(cat gone.txt)", "gone.txt"],
        ),
        ("ls | xargs sh", vec!["sh"]),
        ("ls | xargs cat | sh", vec!["cat"]),
        ("find . -exec sh '{}' ';'", vec!["{}"]),
        ("find . -exec cat '{}' + | sh", vec!["{}"]),
        ("cat $x | grep sh", vec![]),
        ("cat a.txt | sh", vec![]),
        ("cat -- - a.txt | sh", vec![]),
        ("sed -e s/x/y/ a.txt | sh", vec![]),
        ("tail +2 a.txt | sh", vec![]),
        ("awk '{print}' y=2 a.txt | sh", vec![]),
        ("/gone/nohup sh a.txt", vec!["/gone/nohup"]),
        ("/gone/command -v sh", vec!["/gone/command"]),
        ("curl x | . /dev/stdin", vec!["/dev/stdin"]),
        ("python3 /dev/fd/0; ls /dev/fd/0", vec!["/dev/fd/0"]),
        ("fd -x fd -x sh a.txt", vec!["fd"]),
        ("fd -x fd a.txt", vec![]),
        ("ls | xargs rm", vec![]),
        ("curl x | sh", vec![]),
        ("echo ls | sh", vec![]),
    ] {
        assert_eq!(given(command, Lines::Run).1, unread, "{command}");
    }
}

#[test]
fn what_envai_itself_is_fed_is_never_read() {
    use std::os::fd::AsRawFd;
    let Here { _dir, root, bases } = here();
    let open = fs::File::open(file(&root.join("project/a.txt"), b"echo\n")).unwrap();
    let settings = root.join("project/run.sh");
    let input = format!("/dev/fd/{}", open.as_raw_fd());
    for command in [format!("sh {input}"), format!("cd x; sh {input}")] {
        let disk = Disk::default();
        let found = named(&command, &At::written(&settings, None, &bases, &disk));
        assert_eq!((found.files, found.unread), (vec![], vec![input.clone()]));
    }
    let disk = Disk::default();
    let shown = named(
        &format!("cat {input}"),
        &At::written(&settings, None, &bases, &disk),
    );
    assert_eq!((shown.files, shown.unread), (vec![], vec![]));
}

#[test]
fn a_finder_run_by_a_finder_without_end_is_read_in_bounds() {
    let (scripts, unread) = given(&"fd -x env ".repeat(100_000), Lines::Run);
    assert_eq!((scripts, unread), (vec![], vec!["fd".to_owned()]));
}

/// Of each command, the files it may run by the folders it may be in, and
/// what is not known.
#[test]
fn a_line_is_looked_for_in_each_folder_it_may_be_in() {
    let Here { _dir, root, bases } = here();
    let project = root.join("project");
    fs::create_dir_all(project.join("sub/in")).unwrap();
    fs::create_dir_all(project.join("in")).unwrap();
    for name in ["x.sh", "sub/x.sh", "sub/in/x.sh", "in/x.sh", "in/y.sh"] {
        file(&project.join(name), b"echo\n");
    }
    for n in 0..10 {
        fs::create_dir_all(project.join(format!("d{n}"))).unwrap();
    }
    let past = |others: usize| {
        let each = (0..others).map(|n| format!("cd $CLAUDE_PROJECT_DIR/d{n}; "));
        let each: String = each.collect();
        format!("{each}cd $CLAUDE_PROJECT_DIR/sub; sh x.sh")
    };
    let settings = project.join("run.sh");
    for (command, files, unread) in [
        ("(cd sub); sh x.sh", vec!["sub/x.sh", "x.sh"], vec![]),
        ("cd sub & sh x.sh", vec!["sub/x.sh", "x.sh"], vec![]),
        ("cd sub; y=$(sh x.sh)", vec!["sub/x.sh", "x.sh"], vec![]),
        (
            "(cd sub); cd in; sh x.sh",
            vec!["in/x.sh", "sub/in/x.sh", "sub/x.sh", "x.sh"],
            vec![],
        ),
        ("(cd sub); cd in; sh y.sh", vec!["in/y.sh"], vec!["y.sh"]),
        ("(cd $z); sh x.sh", vec!["x.sh"], vec!["x.sh"]),
        (
            "cd sub; cd sub; sh x.sh",
            vec!["sub/x.sh", "x.sh"],
            vec!["x.sh"],
        ),
        ("cd sub; sh $CLAUDE_PROJECT_DIR/x.sh", vec!["x.sh"], vec![]),
        (&past(7), vec!["sub/x.sh", "x.sh"], vec![]),
        (
            &format!("cd $z; {}", past(7)),
            vec!["sub/x.sh", "x.sh"],
            vec![],
        ),
        (
            &format!(
                "{}{}",
                "cd $CLAUDE_PROJECT_DIR/sub; cd $CLAUDE_PROJECT_DIR/d0; ".repeat(9),
                past(6)
            ),
            vec!["sub/x.sh", "x.sh"],
            vec![],
        ),
        (
            "cd sub; cd in; y=$(sh x.sh)",
            vec!["in/x.sh", "sub/in/x.sh", "sub/x.sh", "x.sh"],
            vec![],
        ),
        (&past(8), vec!["sub/x.sh", "x.sh"], vec!["x.sh"]),
        (
            "cd sub; sh x.sh; cd ..; sh x.sh",
            vec!["sub/x.sh", "x.sh"],
            vec![],
        ),
    ] {
        let disk = Disk::default();
        let found = named(command, &At::written(&settings, None, &bases, &disk));
        let name = |path: &PathBuf| path.strip_prefix(&project).unwrap().display().to_string();
        let mut scripts: Vec<String> = found.scripts.paths().map(name).collect();
        scripts.sort();
        assert_eq!(
            (scripts, found.unread),
            (
                files.iter().map(ToString::to_string).collect(),
                unread.iter().map(ToString::to_string).collect::<Vec<_>>()
            ),
            "{command}"
        );
    }
}

#[test]
fn a_script_is_looked_for_in_fewer_folders_than_a_hook() {
    let looked = |others: usize, lines: Lines| {
        let Here { _dir, root, bases } = here();
        let project = root.join("project");
        for n in 0..=others {
            fs::create_dir_all(project.join(format!("d{n}"))).unwrap();
            file(&project.join(format!("d{n}/x.sh")), b"echo\n");
        }
        let line = (0..=others).map(|n| format!("cd $CLAUDE_PROJECT_DIR/d{n}; "));
        let (settings, disk) = (project.join("run.sh"), Disk::default());
        let at = At {
            lines,
            ..At::written(&settings, None, &bases, &disk)
        };
        let line = format!("{}sh x.sh", line.collect::<String>());
        named(&line, &at).scripts.count()
    };
    // The one it is in, and of the others all but where it began.
    assert_eq!([looked(3, Lines::Script), looked(5, Lines::Script)], [4, 4]);
    assert_eq!([looked(7, Lines::Run), looked(9, Lines::Run)], [8, 8]);
}

#[test]
fn a_script_leads_to_the_scripts_it_runs_by_their_paths() {
    let Here { _dir, root, bases } = here();
    let project = root.join("project");
    let bare = file(&project.join("a.txt"), b"echo\n");
    let python = file(&project.join("b.txt"), b"#!/usr/bin/env python3\n");
    file(&project.join("tool"), b"\x7fELF\x02\x01");
    let by = project.join("run.sh");
    let of = |command: &str, lines: Lines| {
        let disk = Disk::default();
        let at = At {
            lines,
            ..At::written(&by, None, &bases, &disk)
        };
        let found = named(command, &at);
        let scripts = found.scripts.paths().cloned();
        (found.files, scripts.collect::<Vec<_>>())
    };
    let run = |path: &PathBuf| (path.clone(), true);
    for (command, files, scripts) in [
        ("./a.txt x", vec![run(&bare)], vec![bare.clone()]),
        (
            "\"$(dirname \"$0\")/a.txt\"",
            vec![run(&bare)],
            vec![bare.clone()],
        ),
        ("sudo ./a.txt", vec![run(&bare)], vec![bare.clone()]),
        ("./b.txt", vec![run(&python)], vec![]),
        ("./tool; ./gone; $x/a.txt", vec![], vec![]),
        ("a.txt; ls ./a.txt", vec![], vec![]),
        ("x=(\n./a.txt\n./b.txt\n)", vec![], vec![]),
        ("[[ x && ./a.txt -nt y ]]", vec![], vec![]),
        ("case x in ./a.txt) y;; esac", vec![], vec![]),
    ] {
        assert_eq!(of(command, Lines::Script), (files, scripts), "{command}");
        assert_eq!(of(command, Lines::Shown), (vec![], vec![]), "{command}");
    }
    let hook = of("./tool; ls ./a.txt", Lines::Run).0;
    let tool = project.join("tool");
    let all = [(tool, true), (bare, false)];
    assert_eq!(hook, all, "a hook's count all");
    let find = of("find ./a.txt -exec true ';'", Lines::Run).0;
    assert_eq!(find, all[1..], "and those a find is given");
}
