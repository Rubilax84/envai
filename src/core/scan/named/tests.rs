use std::fs;

use super::*;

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
        file: &settings,
        script: false,
    };
    named(command, &at)
}

fn scripts(command: &str, root: &Path, bases: &Bases) -> Vec<PathBuf> {
    let found = of(command, root, bases).files.into_iter();
    found.map(|(path, _)| path).collect()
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
    file(&root.join("project/y.sh"), b"echo\n");
    let found = of("cd ~/.cache && sh x.sh && sh y.sh", &root, &bases);
    assert_eq!(found.files, [(cached, true)]);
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
        file: &hooks,
        script: false,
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
        file: &outside,
        script: false,
    };
    assert_eq!(
        named("bash ${CLAUDE_PLUGIN_ROOT}/hooks/h.sh", &at).unread,
        ["${CLAUDE_PLUGIN_ROOT}/hooks/h.sh"],
        "no plugin around it"
    );
    let lib = file(&root.join("plugin/hooks/lib.sh"), b"echo\n");
    let at = At {
        bases: &bases,
        file: &hook,
        script: true,
    };
    let found = named("source \"$(dirname \"$0\")/lib.sh\"; . lib.sh", &at);
    assert_eq!(found.files, [(lib, true)]);
    let not_a_script = At {
        script: false,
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
            bases: &here.bases,
            file: &holder,
            script: false,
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
