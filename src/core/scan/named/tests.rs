use std::fs;

use super::*;

/// Every shell knows conditions, as on a Mac.
const KNOWING: Shells = Shells {
    now: true,
    sh: true,
};

struct Here {
    _dir: tempfile::TempDir,
    root: PathBuf,
    bases: Bases,
}

fn here() -> Here {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for sub in [
        "home/.claude/hooks",
        "home/.cache",
        "project/scripts",
        "profile/hooks",
        "plugin/.claude-plugin",
        "plugin/hooks",
    ] {
        fs::create_dir_all(root.join(sub)).unwrap();
    }
    let bases = Bases {
        home: root.join("home"),
        project: Some(root.join("project")),
        dirs: vec![root.join("project"), root.join("profile")],
    };
    Here {
        _dir: dir,
        root,
        bases,
    }
}

fn file(path: &Path, bytes: &[u8]) -> PathBuf {
    fs::write(path, bytes).unwrap();
    path.to_path_buf()
}

/// What `command`, written in the profile's settings, names.
fn of(command: &str, root: &Path, bases: &Bases) -> Named {
    let settings = root.join("profile/settings.json");
    let at = At {
        bases,
        disk: &Disk::default(),
        file: &settings,
        plugin: None,
        lines: Lines::Run,
        shells: KNOWING,
    };
    named(command, &at)
}

fn scripts(command: &str, root: &Path, bases: &Bases) -> Vec<PathBuf> {
    let found = of(command, root, bases).files.into_iter();
    found.map(|(path, _)| path).collect()
}

#[test]
fn a_skill_folder_is_put_in_only_in_the_page_of_a_skill() {
    let Here { _dir, root, bases } = here();
    let run = file(&root.join("plugin/hooks/h.sh"), b"echo\n");
    let found = |name: &str, lines: Lines, command: &str| {
        let page = root.join("plugin/hooks").join(name);
        let disk = Disk::default();
        let written = At::written(&page, None, &bases, &disk);
        let found = named(command, &At { lines, ..written });
        let files: Vec<_> = found.files.into_iter().map(|(path, _)| path).collect();
        (files, found.unread)
    };
    let command = r#"sh "${CLAUDE_SKILL_DIR}/h.sh""#;
    let unread = |path: &str| (vec![], vec![path.to_owned()]);
    let read = (vec![run], vec![]);
    assert_eq!(found("SKILL.md", Lines::Run, command), read);
    assert_eq!(found("SKILL.md", Lines::Shown, command), read);
    let unknown = unread("${CLAUDE_SKILL_DIR}/h.sh");
    assert_eq!(found("SKILL.md", Lines::Script, command), unknown);
    assert_eq!(found("other.md", Lines::Run, command), unknown);
    assert_eq!(
        found("SKILL.md", Lines::Run, "sh ${CLAUDE_SKILL_DIR}/gone.sh"),
        unread("${CLAUDE_SKILL_DIR}/gone.sh")
    );
    let set = "CLAUDE_SKILL_DIR=/x; sh ${CLAUDE_SKILL_DIR}/h.sh";
    assert_eq!(found("SKILL.md", Lines::Run, set).1, unknown.1);
}

#[test]
fn a_path_is_found_from_home_the_project_or_the_profile() {
    let Here { _dir, root, bases } = here();
    let home = file(&root.join("home/.claude/hooks/a.sh"), b"echo\n");
    let project = file(&root.join("project/scripts/b.py"), b"print()\n");
    let profile = file(&root.join("profile/hooks/c.sh"), b"echo\n");
    let absolute = file(&root.join("d.sh"), b"echo\n");
    let command = format!(
        "bash ~/.claude/hooks/a.sh && python3 \"$CLAUDE_PROJECT_DIR\"/scripts/b.py; hooks/c.sh|X={} ${{HOME}}/.claude/hooks/a.sh",
        absolute.display()
    );
    let found = of(&command, &root, &bases);
    assert_eq!(
        found.files,
        [
            (home, true),
            (project, true),
            (profile, true),
            (absolute, false)
        ]
    );
    assert!(found.unread.is_empty(), "{:?}", found.unread);
}

#[test]
fn what_runs_and_cannot_be_read_is_told_and_what_is_no_script_left_out() {
    let Here { _dir, root, bases } = here();
    file(&root.join("home/.cache/x"), b"\xCF\xFA\xED\xFE program");
    file(&root.join("profile/hooks/elf"), b"\x7fELF program");
    let brought = file(&root.join("project/scripts/elf"), b"\x7fELF program");
    let command = "~/.cache/x; hooks/elf; scripts/elf; scripts; /dev/null; $OTHER/a.sh; bash -c 'echo'; ./gone.sh; ~other/a; cat ./gone.txt $Y/z";
    let found = of(command, &root, &bases);
    assert_eq!(
        found.files,
        [(brought, true)],
        "only the program the project brings"
    );
    assert_eq!(
        found.unread,
        ["/dev/null", "$OTHER/a.sh", "./gone.sh", "~other/a"]
    );
}

#[test]
fn of_the_programs_in_the_project_only_the_running_envai_is_left_alone() {
    let Here { _dir, root, .. } = here();
    let running = std::env::current_exe().unwrap().canonicalize().unwrap();
    let bin = running.parent().unwrap();
    let bases = |project: &Path| Bases {
        home: root.join("home"),
        project: Some(project.to_path_buf()),
        dirs: vec![project.to_path_buf()],
    };
    let command = format!("{} room serve", running.display());
    let found = of(&command, &root, &bases(bin));
    assert_eq!(found, Named::default(), "neither read nor told of");
    let copy = root.join("project").join(running.file_name().unwrap());
    fs::copy(&running, &copy).unwrap();
    let command = format!("{} room serve", copy.display());
    let found = of(&command, &root, &bases(&root.join("project")));
    assert_eq!(found.files, [(copy, true)], "another file of that name");
}

#[test]
fn a_file_an_interpreter_runs_must_be_found_even_without_a_slash() {
    let Here { _dir, root, bases } = here();
    let guard = file(&root.join("project/guard.sh"), b"echo\n");
    let found = of(
        "bash guard.sh; sh missing.sh; sh x.s[h]; sh $XDG_CONFIG_HOME/x.sh; node $(pwd)/s.js",
        &root,
        &bases,
    );
    assert_eq!(found.files, [(guard, true)]);
    assert_eq!(
        found.unread,
        [
            "missing.sh",
            "x.s[h]",
            "$XDG_CONFIG_HOME/x.sh",
            "$(pwd)/s.js"
        ]
    );
}

#[test]
fn a_cd_moves_where_the_rest_of_the_line_is_looked_for() {
    let Here { _dir, root, bases } = here();
    let cached = file(&root.join("home/.cache/x.sh"), b"echo\n");
    let left = file(&root.join("project/y.sh"), b"echo\n");
    let found = of("cd ~/.cache && sh x.sh && sh y.sh", &root, &bases);
    let files = [(cached, true), (left, true)];
    assert_eq!(found.files, files, "that of the folder left is read too");
    assert_eq!(found.unread, ["y.sh"], "not in the folder gone to");
    let found = of("cd $SOMEWHERE && sh y.sh", &root, &bases);
    assert_eq!(found.unread, ["y.sh"]);
    let found = of("cd; sh .cache/x.sh", &root, &bases);
    assert_eq!(found.files.len(), 1, "cd alone goes home");
}

#[test]
fn a_command_given_as_text_or_inside_another_is_read_too() {
    let Here { _dir, root, bases } = here();
    let a = file(&root.join("project/a.sh"), b"echo\n");
    let found = of(
        "sh -c 'bash a.sh; bash b.sh'; echo $(bash c.sh)",
        &root,
        &bases,
    );
    assert_eq!(found.files, [(a, true)]);
    assert_eq!(found.unread, ["b.sh", "c.sh"]);
}

#[test]
fn a_plugin_names_its_own_folder_and_a_script_its_own() {
    let Here { _dir, root, bases } = here();
    let hook = file(&root.join("plugin/hooks/h.sh"), b"echo\n");
    let hooks = root.join("plugin/hooks/hooks.json");
    let at = At {
        bases: &bases,
        disk: &Disk::default(),
        file: &hooks,
        plugin: None,
        lines: Lines::Run,
        shells: KNOWING,
    };
    let found = named(
        "bash \"${CLAUDE_PLUGIN_ROOT}/hooks/h.sh\" && sh $CLAUDE_PLUGIN_ROOT/hooks/gone.sh",
        &at,
    );
    assert_eq!(found.files, [(hook.clone(), true)]);
    assert_eq!(found.unread, ["$CLAUDE_PLUGIN_ROOT/hooks/gone.sh"]);
    let outside = root.join("profile/settings.json");
    let at = At {
        bases: &bases,
        disk: &Disk::default(),
        file: &outside,
        plugin: None,
        lines: Lines::Run,
        shells: KNOWING,
    };
    assert_eq!(
        named("bash ${CLAUDE_PLUGIN_ROOT}/hooks/h.sh", &at).unread,
        ["${CLAUDE_PLUGIN_ROOT}/hooks/h.sh"],
        "no plugin around it"
    );
    let lib = file(&root.join("plugin/hooks/lib.sh"), b"echo\n");
    let at = At {
        bases: &bases,
        disk: &Disk::default(),
        file: &hook,
        plugin: None,
        lines: Lines::Script,
        shells: KNOWING,
    };
    let found = named("source \"$(dirname \"$0\")/lib.sh\"; . lib.sh", &at);
    assert_eq!(found.files, [(lib, true)]);
    let not_a_script = At {
        lines: Lines::Run,
        shells: KNOWING,
        ..at
    };
    assert_eq!(
        named("source \"$(dirname \"$0\")/lib.sh\"", &not_a_script).unread,
        ["$(dirname \"$0\")/lib.sh"]
    );
}

#[test]
fn without_a_project_what_names_it_is_left_for_a_start() {
    let Here {
        _dir,
        root,
        mut bases,
    } = here();
    file(&root.join("project/scripts/b.sh"), b"echo\n");
    bases.project = None;
    bases.dirs = vec![root.join("profile")];
    let found = of(
        "bash $CLAUDE_PROJECT_DIR/scripts/b.sh; bash .claude/hooks/x.sh; bash /abs/gone.sh",
        &root,
        &bases,
    );
    assert!(found.files.is_empty());
    assert_eq!(
        found.unread,
        ["/abs/gone.sh"],
        "an absolute path is known all the same"
    );
    let home_alone = Bases {
        home: root.join("home"),
        ..Bases::default()
    };
    file(&root.join("home/h.sh"), b"echo\n");
    assert_eq!(
        scripts("~ ~/h.sh", &root, &home_alone),
        [root.join("home/h.sh")]
    );
}

#[test]
fn a_script_named_twice_or_through_a_link_is_taken_once() {
    let Here { _dir, root, bases } = here();
    let real = file(&root.join("project/scripts/b.sh"), b"echo\n");
    std::os::unix::fs::symlink(&real, root.join("project/link.sh")).unwrap();
    assert_eq!(
        of(
            "cat scripts/b.sh; ./link.sh scripts/b.sh scripts/b.sh",
            &root,
            &bases
        )
        .files,
        [(real, true)],
        "named, then run: it runs"
    );
}

#[test]
fn the_settings_of_another_project_name_no_project_of_this_start() {
    let here = here();
    let (home, project, plugin) = (
        &here.bases.home,
        here.root.join("project"),
        here.root.join("plugin"),
    );
    let script = file(&project.join("scripts/a.sh"), b"echo");
    let command = r#"bash "${GEMINI_PROJECT_DIR}/scripts/a.sh"; bash ./b.sh"#;
    let named_in = |holder: PathBuf| {
        let at = At {
            disk: &Disk::default(),
            bases: &here.bases,
            file: &holder,
            plugin: None,
            lines: Lines::Run,
            shells: KNOWING,
        };
        named(command, &at)
    };
    let theirs = named_in(plugin.join(".gemini/settings.json"));
    assert_eq!(
        (theirs.files.len(), theirs.unread.len()),
        (0, 0),
        "{theirs:?}"
    );
    for holder in [
        project.join(".claude/settings.json"),
        home.join(".gemini/settings.json"),
        plugin.join(".claude/skills/x/SKILL.md"),
        plugin.join("hooks/hooks.json"),
    ] {
        let found = named_in(holder.clone());
        assert_eq!(found.files, [(script.clone(), true)], "{holder:?}");
        assert_eq!(found.unread, ["./b.sh"], "{holder:?}");
    }
}

#[test]
fn a_condition_runs_no_file_and_what_it_guards_is_still_read() {
    let Here { _dir, root, bases } = here();
    let guarded = file(&root.join("project/scripts/g.sh"), b"echo\n");
    for line in [
        r#"[ "$REMOTE" != "true" ] || { if [ -f poetry.lock ]; then npm ci; fi; }"#,
        r#"[[ "$REMOTE" == "true" ]] && npm ci"#,
    ] {
        assert_eq!(of(line, &root, &bases), Named::default(), "{line}");
    }
    let found = of("[ -n x ] && bash scripts/g.sh", &root, &bases);
    assert_eq!(found.files, [(guarded, true)]);
    for (line, unread) in [
        ("[ -n x ] && bash gone.sh", "gone.sh"),
        ("[ -n x ] && ./[g].sh", "./[g].sh"),
        ("[ -n x ] && $TOOL/run", "$TOOL/run"),
        ("bash [", "["),
    ] {
        assert_eq!(of(line, &root, &bases).unread, [unread], "{line}");
    }
}

#[test]
fn what_a_shell_reads_as_a_value_a_pattern_or_a_text_is_not_told_of() {
    let Here { _dir, root, bases } = here();
    for line in [
        "X=$(case $A in a) echo 1;; *) echo 2;; esac); npm ci",
        "X=${A%%;*}; npm ci",
        "echo ${A%)*}",
        "npm ci ${A:-*.js b}",
        "ARR[0]=x; npm ci",
        "PATH+=\":/usr/x\"; npm ci",
        "git commit -m \"$(cat <<'EOF'\nit's $A (one\n$B/x\nEOF\n)\"",
        "cat <<'EOF'\n$(nope $X) `$Y`\nsource of truth\ncd /nowhere\nEOF\nnpm ci",
        "cat <<-EOF | jq .\n\t$A\n\tEOF",
        "python3 - <<EOF\n[a, b] = x\nEOF",
        "[[ $A =~ ^(a|b.*)$ && ! $B == *.js ]] || exit",
        "[[ a &&\n $B == 1 ]] && npm ci",
        "for ((i=$A; $i<3; i++)); do npm ci; done",
        "echo $(( (1 << 2) + $A ))\nnpm ci",
        "(( ($A+1) * $B ))",
        "case $A\nin\n (a|*.js) npm ci;;\n *) ;;\nesac",
        "while [[ $A != x || $B ]]; do sleep 1; done",
        "case $A in a) case $B in *) x;; esac;; *) y;; esac; npm ci",
        "[[ a && $B == 1 ]] && npm ci",
        "[[ -n $A || $B == 1 ]] && npm ci",
        "[[ ( $A == 1 ) && $B == 2 ]] && npm ci",
        "[[ $A =~ ^(a|b)$ ]] && npm ci",
        "[[ $A < $B ]] && npm ci",
        "if [[ $A == x && $B == y ]]; then npm ci; fi",
        "[[ ! -f a && ! -f $B ]] || npm ci",
        "(( $A > 1 && $B < 2 )) && npm ci",
        "(( A++ ))",
        "X=$(( $A + 1 )); npm ci",
        "echo $(($A+1))",
        "echo $((A * 2))",
        "case $A in a) npm ci;; *) npm test;; esac",
        "case \"$A\" in a|b) npm ci;; $B) npm test;; esac",
        "case $A in\n  *.js) npm ci ;;\n  [a-z]*) npm test ;;\nesac",
        "for f in *.js; do echo $f; done",
        "while read -r l; do echo \"$l\"; done",
        "test $A = 1 && npm ci",
        "[ $A = 1 -a $B = 2 ] && npm ci",
        "f() { npm ci; }; f",
        "A=(a $B c); npm ci",
        "A=*.js; npm ci",
        "echo a 2>/dev/null",
        "npm ci || true",
        "cat <<EOF\n$A b\n*x\nEOF",
        "select x in a b; do echo $x; done",
        "echo \"${A:-b}\"",
        "until [ -f x ]; do sleep 1; done",
        "! [ -f x ] && npm ci",
        "{ [ -f x ]; } && npm ci",
    ] {
        assert_eq!(
            of(line, &root, &bases).unread,
            Vec::<String>::new(),
            "{line}"
        );
    }
}

#[test]
fn what_runs_beside_or_inside_such_a_block_is_still_told_of() {
    let Here { _dir, root, bases } = here();
    for line in [
        "cat <<EOF | bash\n$X/run\nEOF",
        "{ cat <<EOF\n$X/run\nEOF\n} | bash",
        "cat <<EOF > >(bash)\n$X/run\nEOF",
        "cat <<EOF\ndon't\nEOF\n$X/run",
        "cat <<EOF\n'$($X/run)'\nEOF",
        "git -c alias.x=!sh x <<EOF\n$X/run\nEOF",
        "\"[[\" a || $X/run ]]",
        "\\[[ a || $X/run ]]",
        "[[ a; $X/run ]]",
        "[[ a & $X/run ]]",
        "[[ a\n$X/run ]]",
        "[[ a || bash gone.sh ]]",
        "(( a ) ; $X/run )",
        "echo ${A:-\\${x}; $X/run",
        "echo ${A:-\"}\"}; $X/run",
        "echo $'it\\'s'; $X/run",
        "case a in a) find . -exec ls \\;; $X/run;; esac",
        "case a in a) ;; esac; $X/run",
        "case a in a) ;; \"esac\") $X/run;; esac",
        "case a in a) ;; b) $X/run;; esac",
        "echo case a in $X) ; $X/run",
        "echo $(( 1 )); $X/run",
        "(( 1 << 2 ))\n$X/run\n2",
        "echo $(echo a) && $X/run",
        "[[ -n \"$($X/run)\" ]]",
        "(( $($X/run) ))",
        "case $($X/run) in a) ;; esac",
        "case a in $($X/run)) ;; esac",
        "A[0]=1 $X/run",
        "echo \"$(case a in a) $X/run;; esac)\"",
        "bash <<EOF\ndon't\nEOF\n$X/run",
        "sudo bash <<EOF\n$X/run\nEOF",
        "cat <<\"A B\"\nA\nA B\n$X/run",
        "[ a ] && $X/run",
        "[[ a && b ]] && ./$X",
        "[[ a && b ]] && bash gone.sh",
        "[[ a && $(bash gone.sh) ]]",
        "[[ a ]]; $X",
        "[[ a && b ]]; $X",
        "[[ a\n$X",
        "echo [[ a && $X ]]",
        "case a in a) bash gone.sh;; esac",
        "case a in a) $X/run;; esac",
        "(( 1 )) && bash gone.sh",
        "echo $(( $(bash gone.sh) ))",
        "$($X)",
        "(bash gone.sh)",
        "( ( $X/y ) )",
        "[[ a ]] && [[ b ]] && bash gone.sh",
        "[[ \"]]\" && a ]] && bash gone.sh",
        "[[ ']]' ]] && $X/run",
        "bash <<EOF\n$X\nEOF",
    ] {
        assert_ne!(
            of(line, &root, &bases).unread,
            Vec::<String>::new(),
            "{line}"
        );
    }
}

#[test]
fn a_file_a_condition_names_is_read_as_one_that_runs_and_one_in_a_text_is_not() {
    let Here { _dir, root, bases } = here();
    let g = file(&root.join("project/scripts/g.sh"), b"echo\n");
    let found = of("[[ a || ./scripts/g.sh ]]", &root, &bases);
    assert_eq!(
        found.files,
        [(g.clone(), true)],
        "a shell without [[ runs it"
    );
    let found = of("cat <<EOF\nbash scripts/g.sh\nEOF", &root, &bases);
    assert_eq!(found.files, [(g.clone(), false)]);
    let found = of("cat <<EOF\ncd home\nEOF\nbash scripts/g.sh", &root, &bases);
    assert_eq!(found.files, [(g, true)], "a cd in a text goes nowhere");
}

#[test]
fn a_shell_without_conditions_runs_what_one_of_them_leads_to() {
    let Here { _dir, root, bases } = here();
    let settings = root.join("profile/settings.json");
    let unread = |line: &str, now: bool| {
        let shells = Shells { now, sh: now };
        let at = At {
            bases: &bases,
            disk: &Disk::default(),
            file: &settings,
            plugin: None,
            lines: Lines::Run,
            shells,
        };
        named(line, &at).unread
    };
    for (line, word) in [
        ("[[ a || $X/run ]]", "$X/run"),
        ("[[ a || b && $X ]]", "$X"),
        ("[[ a && b || $X ]]", "$X"),
        ("[[ ( a && $X ) ]]", "$X"),
        ("! [[ a && $X ]]", "$X"),
        ("! time [[ a && $X ]]", "$X"),
        ("(( 1 && $X ))", "$X"),
        ("sh -c '[[ a || $X ]]'", "$X"),
        ("bash -c \"sh -c '[[ a || $X ]]'\"", "$X"),
        ("eval [[ a || $X ]]", "$X"),
        ("echo $(( 1 + $($X) ))", "$X"),
        ("echo $((a) || ($X))", "$X"),
        ("echo $((a); ($X))", "$X"),
    ] {
        assert_eq!(unread(line, false), [word], "{line}");
    }
    for line in [
        "[[ a && $B == 1 ]]",
        "[[ a && b &&\n $B == 1 ]] && npm ci",
        "! npm ci; [[ a && $B ]]",
        "bash -c '[[ a || $X ]]'",
        "/bin/zsh -c '(( 1 || $X ))'",
        "case $A in a|$B) npm ci;; esac",
        "echo $(( $A || $B ))",
        "[ -n $A ] || [ $B = 1 ]",
    ] {
        assert!(unread(line, false).is_empty(), "{line}");
    }
    assert!(unread("[[ a || $X/run ]]", true).is_empty());
    assert_eq!(unread("dash -c '[[ a || $X ]]'", true), ["$X"]);
    assert_eq!(unread("[[ a && b ]] && bash gone.sh", false), ["gone.sh"]);
}

#[test]
fn the_folder_of_a_plugin_of_codex_is_known_to_its_hooks_and_not_to_a_script() {
    let Here { _dir, root, bases } = here();
    fs::create_dir_all(root.join("deck/.codex-plugin")).unwrap();
    let hook = file(&root.join("deck/run.sh"), b"echo\n");
    let manifest = file(&root.join("deck/.codex-plugin/plugin.json"), b"{}");
    let found = |lines: Lines| {
        let at = At {
            bases: &bases,
            disk: &Disk::default(),
            file: &manifest,
            plugin: None,
            lines,
            shells: KNOWING,
        };
        named("sh ${PLUGIN_ROOT}/run.sh; sh $PLUGIN_ROOT/run.sh", &at).files
    };
    assert_eq!(found(Lines::Run), [(hook, true)]);
    assert_eq!(found(Lines::Script), [], "a variable of the script's own");
}

#[test]
fn what_a_variable_the_line_sets_itself_names_is_not_known() {
    let Here { _dir, root, bases } = here();
    let hooks = root.join("plugin/hooks/hooks.json");
    fs::create_dir_all(root.join("plugin/.codex-plugin")).unwrap();
    for dir in ["home", "project", "plugin"] {
        file(&root.join(dir).join("a.sh"), b"echo\n");
    }
    let found = |line: &str| named(line, &At::written(&hooks, None, &bases, &Disk::default()));
    for (name, dir) in [
        ("CLAUDE_PLUGIN_ROOT", "plugin"),
        ("PLUGIN_ROOT", "plugin"),
        ("CLAUDE_PROJECT_DIR", "project"),
        ("GEMINI_PROJECT_DIR", "project"),
        ("HOME", "home"),
    ] {
        let there = [(root.join(dir).join("a.sh"), true)];
        let known = found(&format!("sh ${name}/a.sh; {name}=/x"));
        assert_eq!((&*known.files, &*known.unread), (&there[..], &[][..]));
        for before in [
            format!("{name}=/x; "),
            format!("export {name}=/x && "),
            format!("env {name}=/x "),
            format!("{name}=/x "),
        ] {
            let set = found(&format!("{before}sh ${name}/a.sh"));
            assert_eq!(set.unread, [format!("${name}/a.sh")], "{before}");
            assert_eq!(set.files, there, "read all the same");
        }
        let within = found(&format!("{name}=/x; sh -c 'sh ${{{name}}}/a.sh'"));
        assert_eq!(within.unread, [format!("${{{name}}}/a.sh")], "a line in it");
        let around = found(&format!("{name}=/x; echo $(sh ${name}/a.sh)"));
        assert_eq!(around.unread, [format!("${name}/a.sh")], "one run for it");
    }
    let tilde = found("HOME=/x; sh ~/a.sh");
    assert_eq!(tilde.unread, ["~/a.sh"]);
    let program = found("HOME=/x; $HOME/a.sh");
    assert_eq!(program.unread, ["$HOME/a.sh"]);
    let only_named = found("HOME=/x; cat $HOME/a.sh");
    assert!(only_named.unread.is_empty(), "it does not run");
    let asked = found("HOME=/x; [[ -n x && $HOME/a.sh ]]");
    assert!(asked.unread.is_empty(), "only asked for");
}

#[test]
fn a_folder_gone_to_by_a_variable_the_line_sets_is_not_known() {
    let Here { _dir, root, bases } = here();
    let settings = root.join("profile/settings.json");
    fs::create_dir_all(root.join("home/sub")).unwrap();
    for at in ["home/a.sh", "home/sub/a.sh", "project/scripts/a.sh"] {
        file(&root.join(at), b"echo\n");
    }
    let found = |line: &str| {
        named(
            line,
            &At::written(&settings, None, &bases, &Disk::default()),
        )
    };
    for line in [
        "HOME=/x; cd $HOME && sh a.sh",
        "HOME=/x; cd && sh a.sh",
        "HOME=/x; cd ~ && cd sub && sh a.sh",
    ] {
        let found = found(line);
        assert_eq!(found.unread, ["a.sh"], "{line}");
        assert!(!found.files.is_empty(), "read all the same: {line}");
    }
    let back = format!("HOME=/x; cd; cd {}; sh a.sh", root.join("home").display());
    for line in ["cd && sh a.sh", "HOME=/x; cd scripts && sh a.sh", &back] {
        assert!(found(line).unread.is_empty(), "{line}");
    }
    let whole = format!("HOME=/x; cd; sh {}", root.join("home/a.sh").display());
    assert!(found(&whole).unread.is_empty(), "a whole path is known");
}

#[test]
fn a_script_that_sets_a_variable_is_still_followed_by_what_it_was() {
    let Here { _dir, root, bases } = here();
    let hook = file(&root.join("home/a.sh"), b"echo\n");
    let script = root.join("project/scripts/run.sh");
    let disk = Disk::default();
    let at = At {
        lines: Lines::Script,
        ..At::written(&script, None, &bases, &disk)
    };
    let found = named("HOME=/x; sh $HOME/a.sh", &at);
    assert_eq!((found.files, found.unread), (vec![(hook, true)], vec![]));
}

#[test]
fn a_file_named_through_a_link_is_told_with_the_link() {
    let Here { _dir, root, bases } = here();
    let real = file(&root.join("project/scripts/real.sh"), b"echo\n");
    let link = root.join("project/link.sh");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let found = of("sh link.sh; sh scripts/real.sh", &root, &bases);
    assert_eq!(found.files, [(real.clone(), true)]);
    assert_eq!(found.links, [(link, real)]);
}

#[test]
fn a_file_in_no_plugin_by_one_name_is_in_that_of_another() {
    let Here { _dir, root, bases } = here();
    let run = file(&root.join("plugin/run.sh"), b"echo\n");
    let other = file(&root.join("home/hooks.json"), b"{}");
    let plugin = root.join("plugin");
    let found = |plugin| {
        named(
            "sh $CLAUDE_PLUGIN_ROOT/run.sh",
            &At::written(&other, plugin, &bases, &Disk::default()),
        )
    };
    assert_eq!(found(Some(plugin.as_path())).files, [(run, true)]);
    assert_eq!(found(None).unread, ["$CLAUDE_PLUGIN_ROOT/run.sh"]);
}

#[test]
fn the_disk_is_asked_of_a_file_once_however_many_lines_name_it() {
    let Here { _dir, root, bases } = here();
    file(&root.join("project/there.sh"), b"echo\n");
    let settings = root.join("profile/settings.json");
    let asked = |command: &str, lines: Lines| {
        let disk = Disk::default();
        let at = At {
            lines,
            ..At::written(&settings, None, &bases, &disk)
        };
        let found = named(command, &at);
        (disk.asked(), found)
    };
    for line in [
        "sh ./gone.sh",
        "sh ./there.sh",
        "source gone.sh",
        "python3 './gone.py'",
        "cd sub && sh gone.sh",
        "sh -c 'sh ./gone.sh'",
        "x=$(sh ./gone.sh)",
        "sh ${CLAUDE_PLUGIN_ROOT}/gone.sh",
        "sh <<A\nsh ./there.sh\nA",
    ] {
        for lines in [Lines::Run, Lines::Script] {
            let once = asked(&format!("{line}\n"), lines);
            let often = asked(&format!("{line}\n").repeat(500), lines);
            assert!(once.0 <= 8, "{line}: {}", once.0);
            assert_eq!(once, often, "{line}");
        }
    }
}

#[test]
fn a_file_that_runs_in_two_ways_is_a_script_where_one_of_them_is_a_shell() {
    let Here { _dir, root, bases } = here();
    let a = file(&root.join("project/a.txt"), b"echo\n");
    let of = |command: &str| of(command, &root, &bases);
    let scripts = |command: &str| of(command).scripts.paths().cloned().collect::<Vec<_>>();
    let both = scripts("python3 ./a.txt; sh ./a.txt; jq ./a.txt");
    assert_eq!(both, std::slice::from_ref(&a));
    assert_eq!(
        scripts("python3 ./a.txt; jq ./a.txt"),
        <[PathBuf; 0]>::default()
    );
    let fed = of("cat <<E\nsh ./a.txt\nE");
    assert_eq!(fed.files, [(a, false)], "a text runs nothing");
    assert!(fed.scripts.count() == 0);
    assert_eq!(of("bash < ./gone.txt").unread, ["./gone.txt"]);
    assert!(of("cat < ./gone.txt").unread.is_empty());
    assert_eq!(of("[[ a && sh ./gone.txt ]]").unread, ["./gone.txt"]);
}

#[test]
fn a_folder_with_no_name_is_not_known() {
    let Here { _dir, root, bases } = here();
    let left = file(&root.join("profile/a.sh"), b"echo\n");
    let found = of("cd '' && sh a.sh", &root, &bases);
    assert_eq!(found.files, [(left, true)], "that of the folder left");
    assert_eq!(found.unread, ["a.sh"]);
}

#[test]
fn commands_deeper_inside_one_another_than_are_read_are_told_of() {
    let Here { _dir, root, bases } = here();
    let run = file(&root.join("profile/a.sh"), b"echo\n");
    let nested = |open: &str, deep: usize, close: &str| {
        let command = format!("{}sh ./a.sh{}", open.repeat(deep), close.repeat(deep));
        let found = of(&command, &root, &bases);
        (found.files, found.deep)
    };
    let read = (vec![(run, true)], false);
    assert_eq!(nested("echo $(", 8, ")"), read);
    assert_eq!(nested("echo $(", 9, ")"), (vec![], true));
    // The way a script finds a folder far above its own.
    let dirname = nested("echo \"$(dirname ", 5, ")\"");
    assert!(!dirname.1);
    // Each level is held in two ways: that costs no more than so many times
    // the length of it all.
    let twice = |inside: &str| {
        let command = format!("{}{inside}{}", "sh -c \"$(".repeat(4), ")\"".repeat(4));
        of(&command, &root, &bases).deep
    };
    assert!(!twice("echo a"));
    assert!(twice(&"echo a;".repeat(10_000)));
    // So is what is printed as a file, time after time.
    let printed = |deep: usize| {
        let (open, close) = ("cat <(".repeat(deep), ")".repeat(deep));
        let found = of(&format!("{open}cat a.sh{close} | sh"), &root, &bases);
        (found.scripts.count(), found.deep)
    };
    assert_eq!(printed(7), (1, false));
    assert_eq!(printed(9), (0, true));
}

mod fed;
mod given;
