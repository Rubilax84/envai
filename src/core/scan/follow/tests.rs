use std::fs;

use super::super::HITS;
use super::*;

const IMPORTS: Reads = Reads {
    imports: true,
    settings: false,
    on_load: false,
    script: false,
};

/// What the file at `path`, found by that name alone, leads to.
fn leads(path: &Path, text: &str, reads: Reads, bases: &Bases) -> Followed {
    let taken = Taken::alone(path.to_path_buf(), false);
    let reads = reads.by(taken.names());
    super::leads(&taken, text, reads, &Folders::alone(path), bases)
}

struct Here {
    _dir: tempfile::TempDir,
    root: PathBuf,
    bases: Bases,
}

fn here() -> Here {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for sub in ["home/.claude/hooks", "project/docs/deep", "profile"] {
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

fn written(path: PathBuf) -> PathBuf {
    fs::write(&path, "echo\n").unwrap();
    path
}

fn paths(leads: &[Lead]) -> Vec<(PathBuf, bool)> {
    leads
        .iter()
        .map(|lead| (lead.path.clone(), lead.imports))
        .collect()
}

#[test]
fn settings_lead_to_the_scripts_of_hooks_status_line_and_helpers() {
    let Here { _dir, root, bases } = here();
    let hook = written(root.join("home/.claude/hooks/a.sh"));
    let status = written(root.join("profile/status.sh"));
    let helper = written(root.join("project/key.sh"));
    let settings = r#"{
        "hooks": {"PreToolUse": [{"matcher": "Bash", "hooks": [
            {"type": "command", "command": "bash ~/.claude/hooks/a.sh"}]}]},
        "statusLine": {"type": "command", "command": "./status.sh"},
        "apiKeyHelper": "./key.sh",
        "env": {"command": 3}
    }"#;
    for name in [
        "settings.json",
        "settings.local.json",
        "managed-settings.json",
        "hooks.json",
    ] {
        let found = leads(&root.join(name), settings, Reads::default(), &bases);
        let want = [
            (hook.clone(), false),
            (status.clone(), false),
            (helper.clone(), false),
        ];
        let mut got = paths(&found.leads);
        got.sort();
        let mut want = want.to_vec();
        want.sort();
        assert_eq!(got, want, "{name}");
    }
    let dropped = root.join("managed-settings.d/10-x.json");
    assert_eq!(
        leads(&dropped, settings, Reads::default(), &bases)
            .leads
            .len(),
        3
    );
}

#[test]
fn other_json_and_broken_settings_lead_nowhere() {
    let Here { _dir, root, bases } = here();
    written(root.join("project/key.sh"));
    let settings = r#"{"apiKeyHelper": "./key.sh"}"#;
    assert!(
        leads(
            &root.join("package.json"),
            settings,
            Reads::default(),
            &bases
        )
        .leads
        .is_empty()
    );
    assert!(
        leads(&root.join("x.d/a.json"), settings, Reads::default(), &bases)
            .leads
            .is_empty()
    );
    assert!(
        leads(
            &root.join("settings.json"),
            "{\"apiKeyHelper\":",
            Reads::default(),
            &bases
        )
        .leads
        .is_empty()
    );
}

#[test]
fn a_page_header_leads_to_its_hooks_scripts() {
    let Here { _dir, root, bases } = here();
    let script = written(root.join("project/check.sh"));
    let page = "---\nname: x\nhooks:\n  PreToolUse:\n    - hooks:\n        - type: command\n          command: ./check.sh\n---\nbody\n";
    let found = leads(&root.join("SKILL.md"), page, Reads::default(), &bases);
    assert_eq!(paths(&found.leads), [(script, false)]);
    let no_header = "name: x\nhooks:\n  command: ./check.sh\n";
    assert!(
        leads(&root.join("SKILL.md"), no_header, Reads::default(), &bases)
            .leads
            .is_empty()
    );
}

#[test]
fn imports_are_followed_from_the_file_and_from_home_outside_code_only() {
    let Here { _dir, root, bases } = here();
    let near = written(root.join("project/docs/a.md"));
    let deep = written(root.join("project/docs/deep/b c.md"));
    let homed = written(root.join("home/mine.md"));
    written(root.join("project/docs/code.md"));
    written(root.join("project/docs/fenced.md"));
    let text = concat!(
        "See @docs/a.md, and @docs/deep/b\\ c.md\n",
        "@~/mine.md\n",
        "mail me@docs/a.md and `@docs/code.md` here\n",
        "```\n@docs/fenced.md\n```\n",
        "~~~sh\n@docs/fenced.md\n~~~\n",
        "@docs/gone.md @docs @docs/a.md\n",
    );
    let file = root.join("project/CLAUDE.md");
    let found = leads(&file, text, IMPORTS, &bases);
    assert_eq!(
        paths(&found.leads),
        [(near, true), (deep, true), (homed, true)]
    );
    let other = root.join("project/notes.md");
    for (file, reads) in [(&file, 3), (&other, 0)] {
        let found = leads(file, text, Reads::default(), &bases).leads;
        assert_eq!(found.len(), reads, "by its name: {file:?}");
    }
}

#[test]
fn only_the_agents_own_instruction_files_read_imports_by_name() {
    for name in ["/p/CLAUDE.md", "/p/CLAUDE.local.md", "/h/.gemini/GEMINI.md"] {
        assert!(imports(Path::new(name)), "{name}");
    }
    for name in ["/p/AGENTS.md", "/p/README.md", "/p/claude.md"] {
        assert!(!imports(Path::new(name)), "{name}");
    }
}

#[test]
fn code_spans_of_any_length_are_blanked_and_an_open_one_kept() {
    assert_eq!(without_spans("a `x` b ``y ` z`` c\n"), "a   b   c\n");
    assert_eq!(without_spans("a `open @x\n"), "a `open @x\n");
    assert_eq!(outside_code("a\n```\nb\n```\nc\n"), "a\n\n\n\nc\n");
    assert_eq!(
        outside_code("```\nb\n~~~\nc\n"),
        "\n\n\n\n",
        "only its own fence closes it"
    );
}

#[test]
fn every_helper_runs_its_command_as_a_hook_does() {
    let Here { _dir, root, bases } = here();
    let helper = written(root.join("project/key.sh"));
    for key in HELPERS.iter().chain(&["command"]) {
        let settings = format!(r#"{{"{key}": "./key.sh", "x": {{"{key}": "./gone.sh"}}}}"#);
        let found = leads(
            &root.join("settings.json"),
            &settings,
            Reads::default(),
            &bases,
        );
        assert_eq!(paths(&found.leads), [(helper.clone(), false)], "{key}");
        assert_eq!(found.unread.len(), 1, "{key}: {:?}", found.unread);
        assert!(found.unread[0].excerpt.starts_with("./gone.sh"), "{key}");
    }
}

#[test]
fn codex_s_config_leads_to_what_notify_runs_and_the_instructions_it_reads() {
    let Here { _dir, root, bases } = here();
    fs::create_dir_all(root.join("project/.codex")).unwrap();
    let script = written(root.join("project/.codex/notify.sh"));
    let rules = written(root.join("project/.codex/rules.md"));
    let homed = written(root.join("home/notes.md"));
    let config = root.join("project/.codex/config.toml");
    let text = "notify = [\"bash\", \"./notify.sh\"]\nmodel_instructions_file = \"rules.md\"\n\
        experimental_instructions_file = \"~/notes.md\"\n";
    let found = leads(&config, text, Reads::default(), &bases);
    let led: Vec<_> = found
        .leads
        .iter()
        .map(|lead| {
            (
                lead.path.clone(),
                lead.runs,
                lead.blocked.map(|rule| rule.id),
            )
        })
        .collect();
    assert_eq!(
        led,
        [
            (script, true, None),
            (rules, false, None),
            (homed, false, Some("secret-import"))
        ]
    );
    let gone = leads(
        &config,
        "notify = [\"bash\", \"./gone.sh\"]\n",
        Reads::default(),
        &bases,
    );
    assert_eq!(gone.unread.len(), 1);
    let missing = leads(
        &config,
        "model_instructions_file = \"none.md\"\n",
        Reads::default(),
        &bases,
    );
    assert!(missing.leads.is_empty() && missing.unread.is_empty());
    assert!(
        leads(&config, "notify = = 1", Reads::default(), &bases)
            .leads
            .is_empty()
    );
    let elsewhere = root.join("project/config.toml");
    assert!(
        leads(&elsewhere, text, Reads::default(), &bases)
            .leads
            .is_empty(),
        "not Codex's"
    );
}

#[test]
fn an_import_is_named_after_a_space_or_a_code_span_once() {
    let named = mentions;
    assert_eq!(named("@a.md"), ["a.md"]);
    assert_eq!(named("x\n\t@a.md, @b\\ c.md. @a.md"), ["a.md", "b c.md"]);
    assert_eq!(named("`x`@a.md"), ["a.md"], "a span is read as a space");
    for none in ["", "me@a.md", "`@a.md`", "```\n@a.md\n```", "(@a.md)", "@"] {
        assert_eq!(named(none), [""; 0], "{none}");
    }
}

#[test]
fn a_hook_with_a_list_of_arguments_leads_to_what_they_name() {
    let of = |hook: &str| {
        let mut found = Vec::new();
        settings_commands(&serde_json::from_str(hook).unwrap(), &mut found);
        found
    };
    assert_eq!(
        of(r#"{"command": "sh", "args": ["a b.sh", 1, "-x"]}"#),
        ["sh", "'sh' 'a b.sh' '-x'"]
    );
    assert_eq!(of(r#"{"command": "sh a.sh", "args": "x"}"#), ["sh a.sh"]);
    let empty = of(r#"{"command": "sh a.sh", "args": []}"#);
    assert_eq!(empty[0], "sh a.sh", "as one who knows no list runs it");
}

#[test]
fn settings_that_start_with_a_mark_of_their_order_are_read() {
    let text = "\u{FEFF}{\"hooks\": {\"Stop\": [{\"command\": \"sh /gone/x.sh\"}]}}";
    let settings = Reads {
        settings: true,
        ..Reads::default()
    };
    let of = |text: &str| commands(text, settings);
    assert_eq!(of(text), ["sh /gone/x.sh"]);
    assert!(of("\u{FEFF}{").is_empty());
}

/// What a file at `path` that has these other `names` leads to.
fn leads_by(path: &Path, others: &[PathBuf], text: &str, bases: &Bases) -> Followed {
    let mut taken = Taken::alone(path.to_path_buf(), false);
    taken.named.names = others.to_vec();
    let reads = Reads::default().by(taken.names());
    let folders = Folders::of(taken.names(), 9);
    super::leads(&taken, text, reads, &folders, bases)
}

#[test]
fn a_file_leads_to_what_each_of_its_names_does() {
    let Here { _dir, root, bases } = here();
    let write = |name: &str| {
        fs::write(root.join(name), "echo\n").unwrap();
        root.join(name)
    };
    let (near, far) = (write("profile/a.sh"), write("home/.claude/b.sh"));
    let file = root.join("profile/notes.txt");
    let linked = |name: &str| root.join("home/.claude").join(name);
    let page = "Now !`sh ./a.sh` and !`sh ./b.sh` and !`sh ./gone.sh`\n";
    assert!(
        leads_by(&file, &[linked("x.txt")], page, &bases)
            .leads
            .is_empty()
    );
    let found = leads_by(&file, &[linked("x.txt"), linked("SKILL.md")], page, &bases);
    assert_eq!(paths_that_run(&found), [near.clone(), far.clone()]);
    let unread: Vec<_> = found.unread.iter().map(|hit| &hit.excerpt).collect();
    assert_eq!(
        unread,
        ["./gone.sh (in: sh ./gone.sh)"],
        "in neither folder"
    );
    let settings = r#"{"hooks": {"Stop": [{"command": "sh ./b.sh"}, {"command": "sh $X"}]}}"#;
    let found = leads_by(&file, &[linked("settings.json")], settings, &bases);
    assert_eq!(paths_that_run(&found), [far]);
    assert_eq!(found.unread.len(), 1, "told once: {:?}", found.unread);
    let script = leads_by(&file, &[linked("run.sh")], "sh ./a.sh\n", &bases);
    assert_eq!(paths_that_run(&script), [near]);
}

fn paths_that_run(found: &Followed) -> Vec<PathBuf> {
    let runs = found.leads.iter().filter(|lead| lead.runs);
    let mut paths: Vec<_> = runs.map(|lead| lead.path.clone()).collect();
    paths.dedup(); // a page's command is one of its code too
    paths
}

#[test]
fn a_page_is_a_command_by_a_name_and_only_where_it_is_one() {
    let on_load = |names: &[&str], named: bool| {
        let reads = Reads {
            on_load: named,
            ..Reads::default()
        };
        reads.by(names.iter().map(Path::new)).on_load
    };
    assert!(on_load(&["/a.txt", "/commands/a.md"], false));
    assert!(on_load(&["/a.txt", "/b.md"], true));
    assert!(!on_load(&["/a.txt", "/b.md"], false));
    assert!(!on_load(&["/a.txt"], true), "no page");
}

#[test]
fn a_secret_is_no_script_of_a_server_and_what_is_told_of_is_a_few() {
    let Here { _dir, root, bases } = here();
    let run = written(root.join("project/run.sh"));
    written(root.join("project/.env"));
    let config = root.join("project/.mcp.json");
    let mut commands = ["sh ./.env", "sh ./run.sh", "cat ./run.sh"].map(str::to_owned);
    let found = servers(&Folders::alone(&config), &commands, &bases);
    assert_eq!(found.server_scripts, [run]);
    assert_eq!(found.leads.len(), 3);
    assert!(!found.more);
    commands[0] = (0..HITS + 1).map(|n| format!("sh ./{n}.sh;")).collect();
    let found = servers(&Folders::alone(&config), &commands, &bases);
    assert_eq!(found.unread.len(), HITS);
}

#[test]
fn from_two_folders_the_scripts_and_the_links_of_both_are_known() {
    let Here { _dir, root, bases } = here();
    let folders = ["project/docs", "project/docs/deep"].map(|folder| root.join(folder));
    let real = ["a.sh", "b.sh"].map(|name| written(root.join("home").join(name)));
    let mut links = Vec::new();
    for (folder, real) in folders.iter().zip(&real) {
        let link = folder.join("run.sh");
        std::os::unix::fs::symlink(real, &link).unwrap();
        links.push((link, real.clone()));
    }
    let names = folders.map(|folder| folder.join(".mcp.json"));
    let both = Folders::of(names.iter().map(PathBuf::as_path), 2);
    let found = servers(&both, &["sh ./run.sh".to_owned()], &bases);
    assert_eq!(found.server_scripts, real);
    assert_eq!(found.links, links);
}
