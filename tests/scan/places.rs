//! Where each agent's instructions are looked for, and what its command
//! line adds.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use envai::core::agent::AgentKind;
use envai::core::scan::Place;

fn files(places: &[Place]) -> Vec<PathBuf> {
    let file = |place: &Place| match place {
        Place::File(path) => Some(path.clone()),
        Place::Tree(_) => None,
    };
    places.iter().filter_map(file).collect()
}

fn trees(places: &[Place]) -> Vec<PathBuf> {
    let tree = |place: &Place| match place {
        Place::Tree(path) => Some(path.clone()),
        Place::File(_) => None,
    };
    places.iter().filter_map(tree).collect()
}

fn words(line: &str) -> Vec<OsString> {
    line.split(' ').map(OsString::from).collect()
}

#[test]
fn claude_reads_its_hooks_servers_every_claude_md_above_and_what_is_managed() {
    let home = Path::new("/u/me");
    let places = AgentKind::Claude.instructions().instructions(
        &home.join(".claude-w"),
        home,
        &home.join("w/app"),
    );
    let (files, trees) = (files(&places), trees(&places));
    for file in [
        "/u/me/.claude-w/.claude.json",
        "/u/me/w/app/CLAUDE.md",
        "/u/me/CLAUDE.md",
        "/u/me/CLAUDE.local.md",
        "/u/CLAUDE.md",
        "/CLAUDE.local.md",
    ] {
        assert!(files.contains(&PathBuf::from(file)), "{file}: {files:?}");
    }
    for tree in [
        "/u/me/.claude-w/hooks",
        "/u/me/w/app/.claude/hooks",
        "/u/me/w/.claude/hooks",
    ] {
        assert!(trees.contains(&PathBuf::from(tree)), "{tree}");
    }
    assert!(
        files
            .iter()
            .any(|file| file.ends_with("managed-settings.json"))
    );
    assert!(files.iter().any(|file| file.ends_with("managed-mcp.json")));
    let usual =
        AgentKind::Claude
            .instructions()
            .instructions(&home.join(".claude"), home, &home.join("w"));
    let beside = self::files(&usual);
    assert!(
        beside.contains(&PathBuf::from("/u/me/.claude.json")),
        "beside the usual profile"
    );
}

#[test]
fn codex_and_antigravity_read_their_hooks_and_servers() {
    let home = Path::new("/u/me");
    let codex = AgentKind::Codex
        .instructions()
        .instructions(&home.join(".codex"), home, home);
    assert!(files(&codex).contains(&PathBuf::from("/u/me/.codex/hooks.json")));
    let agy = AgentKind::Antigravity.instructions().instructions(
        &home.join(".gemini/antigravity-cli"),
        home,
        home,
    );
    for file in [
        "/u/me/.gemini/config/mcp_config.json",
        "/u/me/.gemini/config/hooks.json",
    ] {
        assert!(files(&agy).contains(&PathBuf::from(file)), "{file}");
    }
    let agy = AgentKind::Antigravity.instructions().instructions(
        &home.join(".gemini/antigravity-cli"),
        home,
        &home.join("w/app"),
    );
    for root in ["/u/me/w/app/.agents", "/u/me/w/_agent"] {
        assert!(files(&agy).contains(&Path::new(root).join("hooks.json")));
        assert!(trees(&agy).contains(&Path::new(root).join("plugins")));
    }
    let own = Path::new("/u/me/.agents/hooks.json");
    assert!(!files(&agy).contains(&own.into()), "the home is no project");
}

#[test]
fn the_command_line_adds_folders_to_work_in_and_files_to_load() {
    let cwd = Path::new("/p");
    let claude = AgentKind::Claude.instructions();
    let named = claude.named(
        &words("--add-dir a /b --settings s.json --plugin-dir pl -p hi"),
        cwd,
    );
    assert_eq!(named.projects, [PathBuf::from("/p/a"), PathBuf::from("/b")]);
    assert_eq!(
        named.places,
        [Place::File("/p/s.json".into()), Place::Tree("/p/pl".into())]
    );
    let inline = claude.named(
        &[OsString::from("--settings"), OsString::from("{\"a\": 1}")],
        cwd,
    );
    assert!(
        inline.places.is_empty(),
        "settings written on the line are no file"
    );
    let codex = AgentKind::Codex
        .instructions()
        .named(&words("exec -C d --cd=/e"), cwd);
    assert_eq!(codex.projects, [PathBuf::from("/p/d"), PathBuf::from("/e")]);
    assert!(codex.places.is_empty());
    let agy = AgentKind::Antigravity
        .instructions()
        .named(&words("--add-dir x -C y"), cwd);
    assert_eq!(agy, Default::default());
    let claude_c = claude.named(&words("-C d"), cwd);
    assert!(claude_c.projects.is_empty(), "-C is Codex's");
}

#[test]
fn below_the_project_git_lists_its_instructions_and_the_folders_of_nested_claude_folders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let env: Vec<(OsString, OsString)> = vec![
        ("PATH".into(), "/usr/bin:/bin".into()),
        ("HOME".into(), root.clone().into()),
    ];
    let init = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(&root)
        .env_clear()
        .envs(env.clone())
        .output()
        .unwrap();
    assert!(init.status.success());
    for file in [
        ".claude/skills/own/SKILL.md",
        "pkg/CLAUDE.md",
        "pkg/.claude/skills/x/SKILL.md",
        "pkg/.claude/skills/x/run.sh",
        "pkg/.claude/commands/c.md",
        "pkg/deep/.claude/agents/a.md",
        "pkg/deep/.claude/rules/r.md",
        "pkg/.claude/settings.json",
        "ignored/.claude/skills/y/SKILL.md",
    ] {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    }
    std::fs::write(root.join(".gitignore"), "ignored/\n").unwrap();
    let listed = |names: &[&str]| envai::core::git::listed(&root, names, 300, env.clone());
    let (places, short) = envai::core::scan::below(listed);
    assert_eq!(short, None);
    assert_eq!(files(&places), [root.join("pkg/CLAUDE.md")]);
    let mut nested = trees(&places);
    nested.sort();
    let want: Vec<PathBuf> = [
        "pkg/.claude/commands",
        "pkg/.claude/skills",
        "pkg/deep/.claude/agents",
        "pkg/deep/.claude/rules",
    ]
    .iter()
    .map(|it| root.join(it))
    .collect();
    assert_eq!(
        nested, want,
        "the project's own and ignored ones are not listed"
    );
}
