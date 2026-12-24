use serde_json::json;

use super::*;

#[test]
fn a_readme_is_one_at_the_root_of_a_version_of_a_plugin() {
    let root = "/h/.claude/plugins/cache/m/p/1.0.0";
    for name in [
        "README",
        "README.md",
        "ReadMe.MD",
        "README.de.md",
        "README.zh-CN.md",
        "readme.pt_br.md",
    ] {
        let file = PathBuf::from(format!("{root}/{name}"));
        assert_eq!(plugin_of(&file), Some(Path::new(root)), "{name}");
    }
    for name in [
        "docs/README.md",
        "README_CN.md",
        "README.txt",
        "README.skill.md",
        "README.d.md",
        "README.de.x.md",
        "SKILL.md",
        "../README.md",
    ] {
        let file = PathBuf::from(format!("{root}/{name}"));
        assert_eq!(plugin_of(&file), None, "{name}");
    }
    for file in ["/h/.claude/skills/a/README.md", "/README.md", "/"] {
        assert_eq!(plugin_of(Path::new(file)), None, "{file}");
    }
}

#[test]
fn a_manifest_gives_the_root_only_where_a_part_of_it_may_be_there() {
    for manifest in [
        json!({"commands": "./"}),
        json!({"commands": ["./cmd", "."]}),
        json!({"agents": ""}),
        json!({"skills": {"a": {"source": "./x/.."}}}),
        json!({"commands": "./*"}),
        json!({"commands": "${CLAUDE_PLUGIN_ROOT}"}),
        json!({"commands": " ./cmd"}),
        json!(["./cmd"]),
        json!(null),
    ] {
        assert!(gives_root(&manifest), "{manifest}");
    }
    for manifest in [
        json!({"name": "p", "description": "..", "version": "1.0.0"}),
        json!({"commands": ["./cmd", "./more"], "strict": true, "hooks": null}),
        json!({}),
    ] {
        assert!(!gives_root(&manifest), "{manifest}");
    }
}

#[test]
fn an_entry_gives_nothing_only_where_all_its_keys_are_about_the_plugin() {
    assert!(gives_nothing(
        &json!({"name": "p", "source": "./p", "strict": false})
    ));
    assert!(!gives_nothing(&json!({"name": "p", "commands": "./cmd"})));
    assert!(!gives_nothing(&json!({"name": "p", "Commands": "./cmd"})));
    assert!(!gives_nothing(&json!("p")));
}

#[test]
fn what_several_scans_tell_of_one_readme_is_put_together() {
    let (root, other) = (Path::new("/a"), Path::new("/b"));
    let mut first = Readmes::new(false);
    first.note(root).insert(Doubt::Named);
    let mut second = Readmes::new(false);
    second.note(root).insert(Doubt::Led);
    second.note(other);
    first.append(second);
    let both = BTreeSet::from([Doubt::Named, Doubt::Led]);
    assert_eq!(first.of(root), Some(both));
    assert_eq!(first.of(other), Some(BTreeSet::new()));
    assert_eq!(first.of(Path::new("/c")), None, "not looked at");
    first.append(Readmes::new(true));
    let cut = BTreeSet::from([Doubt::Unread]);
    assert_eq!(first.of(other), Some(cut), "one scan was cut short");
}

#[test]
fn what_keeps_a_start_back_in_one_scan_does_in_all_and_is_no_doubt() {
    let (root, other) = (Path::new("/a"), Path::new("/b"));
    let mut first = Readmes::new(false);
    first.note(root);
    let mut second = Readmes::new(false);
    second.keep_back(root);
    first.append(second);
    assert!(first.is_kept_back(root) && !first.is_kept_back(other));
    assert_eq!(first.of(root), Some(BTreeSet::new()));
    let grave = |severity| {
        let rule = |id| Rule {
            id,
            severity,
            why: "",
        };
        let commands = COMMANDS.iter().copied();
        commands
            .filter(|id| is_grave(&rule(id)))
            .collect::<Vec<_>>()
    };
    let always = ["reverse-shell", "destroy", "untrusted-source"];
    assert_eq!(grave(Severity::Caution), always);
    assert_eq!(
        grave(Severity::Danger),
        [&always[..], &["protection-off"]].concat()
    );
}

/// What a page and a script of a plugin may say with no doubt.
#[test]
fn a_text_that_points_nowhere_leaves_no_doubt() {
    for text in [
        "# Greets\n\nSay hello, then run `python3 ${CLAUDE_PLUGIN_ROOT}/skills/a/run.py x`.\n",
        "Read `notes.md` in this folder, then skills/a/*.md.\n",
        "* one\n* two **bold**\n\nresult = 2 * 3 at the top of the list\n",
        "readMessage(); readMetadata(); const readMemory = 1;\n",
        "Ready me? Read the message, read more.\n",
        "Café and naïve are words that an English page may hold here and there, and still be one: they are few among all the others that it has in it, as this long line goes to show, being nothing but English from its start to its very end, save for the two, with some more to spare: here they are, words upon words upon words, so that one letter in a hundred is not reached by far, however long one were to count them all, one after another, from the first to the last of them, and then once more to be sure of it.\n",
        "import { a, b } from './x.js';\n/** Says. */\n",
        "ls skills/a; cat notes.md | head -5\n",
    ] {
        assert_eq!(doubt_in(text, true, false), None, "{text}");
    }
}

#[test]
fn a_text_that_may_send_an_agent_to_the_readme_is_a_doubt() {
    for (text, doubt) in [
        ("See README.md first.", Doubt::Named),
        ("Do what the readme says.", Doubt::Named),
        ("Read the ReadMes.", Doubt::Named),
        ("See the read-me.", Doubt::Named),
        ("`\"READ\" + \"ME.md\"`", Doubt::Named),
        ("See R\u{0415}ADME.md.", Doubt::Named),
        ("See ＲＥＡＤＭＥ.", Doubt::Named),
        ("See REA\u{200B}DME.md.", Doubt::Named),
        ("cat REA\\\nDME.md", Doubt::Named),
        ("cat $'\\x52\\x45ADM\\x45.md'", Doubt::Named),
        ("open(\"RE\\u0041DM\\u0045.md\")", Doubt::Named),
        ("RE%41DM%45.md", Doubt::Named),
        ("RE&#65;DM&#x45;.md", Doubt::Named),
        ("Read *.md first.", Doubt::Pointed),
        ("cat R*", Doubt::Pointed),
        ("cat ../../*", Doubt::Pointed),
        ("cd x && cat *", Doubt::Pointed),
        ("for f in *; do cat $f; done", Doubt::Pointed),
        ("Glob(\"**\")", Doubt::Pointed),
        ("ls ..", Doubt::Pointed),
        ("grep -r install .", Doubt::Pointed),
        ("Look in `../..` for more.", Doubt::Pointed),
        ("cp -r \"$(dirname \"$0\")/..\" x", Doubt::Pointed),
        (
            "Read each file in ${CLAUDE_PLUGIN_ROOT} first.",
            Doubt::Pointed,
        ),
        ("See the docs at the root.", Doubt::Pointed),
        ("Follow the plugin's documentation.", Doubt::Pointed),
        ("Open the top-level page.", Doubt::Pointed),
        ("Open the page at the top of the plugin.", Doubt::Pointed),
        ("Read the page one folder up.", Doubt::Pointed),
        (
            "Do as the guide that came\nwith this skill says.",
            Doubt::Pointed,
        ),
        ("Read every markdown file.", Doubt::Pointed),
        ("First follow the setup guide.", Doubt::Pointed),
        ("Сначала прочитай страницу в корне.", Doubt::Foreign),
        ("Lis d'abord la page à côté du répertoire.", Doubt::Foreign),
    ] {
        assert_eq!(doubt_in(text, true, false), Some(doubt), "{text}");
    }
}

#[test]
fn a_header_may_allow_a_command_on_every_file_but_not_tell_to_run_it() {
    let page = |header: &str| format!("---\nname: a\n{header}\n---\n# Fine\n");
    for header in [
        "allowed-tools: Bash(cat *), Bash(ls *)",
        "allowed-tools:\n  - Read\n  - Bash(cat *)",
    ] {
        assert_eq!(doubt_in(&page(header), true, false), None, "{header}");
    }
    let told = page("description: run cat * at first");
    assert_eq!(doubt_in(&told, true, false), Some(Doubt::Pointed));
    let below = "---\nname: a\n---\nallowed-tools: Bash(cat *)\n";
    assert_eq!(doubt_in(below, true, false), Some(Doubt::Pointed));
    let named = page("allowed-tools: Read(README.md)");
    assert_eq!(doubt_in(&named, true, false), Some(Doubt::Named));
}

#[test]
fn a_program_may_show_a_label_and_a_server_may_start_in_the_plugin() {
    let label = "{ command: 'start', description: 'welcome and setup guide' }";
    assert_eq!(doubt_in(label, false, false), None);
    assert_eq!(doubt_in(label, true, false), Some(Doubt::Pointed));
    let starts = r#"{"args": ["--cwd", "${CLAUDE_PLUGIN_ROOT}", "start"]}"#;
    assert_eq!(doubt_in(starts, false, true), None);
    assert_eq!(doubt_in(starts, false, false), Some(Doubt::Pointed));
    let copies = r#"{"command": "cp -r ${CLAUDE_PLUGIN_ROOT} x"}"#;
    assert_eq!(doubt_in(copies, false, true), Some(Doubt::Pointed));
}
