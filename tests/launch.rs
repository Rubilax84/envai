mod support;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;

use envai::core::confine::passing;
use envai::core::folders::Folders;
use envai::core::launch::{Launch, passes, prepare};
use envai::core::nest::Nest;
use envai::core::recall::earlier::{VAR, place};
use envai::core::registry::Record;
use serde_json::Value;
use support::*;

const PRINT_ENV: &str = "#!/bin/sh\nenv\n";

fn ready(world: &World, nest: &Nest, record: &Record, list: &[&str]) -> anyhow::Result<Launch> {
    prepare(
        nest,
        record,
        &world.paths,
        nest.root(),
        &args(list),
        env(&[("PATH", &world.sandbox_path())]),
    )
}

fn sent(launch: &Launch) -> Vec<String> {
    launch
        .command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn settings_of(launch: &Launch) -> Value {
    let sent = sent(launch);
    assert_eq!(sent[0], "--settings");
    assert_eq!(
        sent.iter()
            .filter(|arg| arg.starts_with("--settings"))
            .count(),
        1,
        "{sent:?}"
    );
    serde_json::from_slice(&fs::read(&sent[1]).unwrap()).unwrap()
}

#[test]
fn runs_the_folders_binary_on_the_folders_profile() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let mut launch = ready(&world, &nest, &record, &["-p", "hi"]).unwrap();
    assert_eq!(Path::new(launch.command.get_program()), nest.binary());
    assert_eq!(sent(&launch)[2..], ["-p", "hi"]);
    let output = fresh(&mut launch.command);
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains(&format!("CLAUDE_CONFIG_DIR={}", nest.profile().display())),
        "{text}"
    );
    assert!(text.contains("DISABLE_UPDATES=1"));
    assert!(launch.moved.is_none());
}

#[test]
fn no_key_of_the_outer_shell_gets_in() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    record.config.env = BTreeMap::from([
        ("LANG".into(), "C".into()),
        ("CLAUDE_CODE_USE_VERTEX".into(), "own".into()),
    ]);
    record.config.env_keep = vec!["ANTHROPIC_BASE_URL".into()];
    let outer = env(&[
        ("ANTHROPIC_API_KEY", "leak"),
        ("ANTHROPIC_AUTH_TOKEN", "leak"),
        ("CLAUDE_CODE_OAUTH_TOKEN", "leak"),
        ("CLAUDE_CONFIG_DIR", "leak"),
        ("CLAUDECODE", "leak"),
        ("ANTHROPIC_BASE_URL", "kept"),
        ("EDITOR", "vim"),
        ("LANG", "outer"),
    ]);
    let mut launch = prepare(&nest, &record, &world.paths, nest.root(), &[], outer).unwrap();
    let text = String::from_utf8(fresh(&mut launch.command).stdout).unwrap();
    assert!(!text.contains("leak"), "{text}");
    assert!(
        !text.contains("CARGO_MANIFEST_DIR"),
        "only what was handed over: {text}"
    );
    for wanted in [
        "ANTHROPIC_BASE_URL=kept",
        "EDITOR=vim",
        "LANG=C",
        "CLAUDE_CODE_USE_VERTEX=own",
    ] {
        assert!(text.contains(wanted), "{wanted} in {text}");
    }
}

#[test]
fn the_profile_cannot_be_moved_by_the_registry_itself() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    record.config.env = BTreeMap::from([("CLAUDE_CONFIG_DIR".into(), "/elsewhere".into())]);
    let mut launch = ready(&world, &nest, &record, &[]).unwrap();
    let text = String::from_utf8(fresh(&mut launch.command).stdout).unwrap();
    assert!(
        text.contains(&format!("CLAUDE_CONFIG_DIR={}\n", nest.profile().display())),
        "{text}"
    );
}

#[test]
fn names_that_only_look_alike_pass() {
    for (name, passed) in [
        ("ANTHROPIC_API_KEY", false),
        ("CLAUDE_X", false),
        ("CLAUDECODE", false),
        ("CLAUDECODE_X", true),
        ("MY_CLAUDE_X", true),
        ("PATH", true),
    ] {
        assert_eq!(passes(name.as_ref(), &[]), passed, "{name}");
    }
    assert!(passes("CLAUDE_X".as_ref(), &["CLAUDE_X".into()]));
}

#[test]
fn refuses_outside_the_folder_and_accepts_below_it() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let start = |cwd: &Path| prepare(&nest, &record, &world.paths, cwd, &[], Vec::new());
    let below = world.root().join("src/deep");
    fs::create_dir_all(&below).unwrap();
    assert_eq!(
        start(&below).unwrap().command.get_current_dir(),
        Some(below.as_path())
    );
    for outside in [
        world.home.clone(),
        world.home.join("work"),
        world.home.join("work/app2"),
    ] {
        assert!(
            start(&outside)
                .err()
                .unwrap()
                .to_string()
                .contains("works only in")
        );
    }
}

#[test]
fn claudes_own_update_is_stopped_only_as_a_command() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    for own in ["update", "upgrade", "install"] {
        let error = ready(&world, &nest, &record, &[own]).err().unwrap();
        assert!(error.to_string().contains("envai update"), "{error}");
    }
    for typed in [&["--verbose", "update"][..], &["--debug", "-c", "install"]] {
        let error = ready(&world, &nest, &record, typed).err().unwrap();
        assert!(
            error.to_string().contains("claude update")
                || error.to_string().contains("claude install"),
            "{error}"
        );
    }
    for prompt in [
        &["-p", "update"][..],
        &["--print", "--verbose", "upgrade"],
        &["fix", "update"],
    ] {
        assert!(ready(&world, &nest, &record, prompt).is_ok(), "{prompt:?}");
    }
}

#[test]
fn an_unfinished_or_tampered_install_does_not_run() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    fs::write(nest.binary(), "#!/bin/sh\nevil\n").unwrap();
    assert!(ready(&world, &nest, &record, &[]).is_err());
    record.installed = None;
    assert!(
        ready(&world, &nest, &record, &[])
            .err()
            .unwrap()
            .to_string()
            .contains("envai update")
    );
}

#[test]
fn a_restored_binary_runs_and_its_new_stamp_is_reported() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    fs::copy(nest.binary(), nest.dir().join("backup")).unwrap();
    fs::rename(nest.dir().join("backup"), nest.binary()).unwrap();
    assert!(ready(&world, &nest, &record, &[]).unwrap().moved.is_some());
}

#[test]
fn a_committed_nest_does_not_run() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    git(nest.root(), &["init", "-q"]);
    assert!(
        ready(&world, &nest, &record, &[]).is_ok(),
        "ignored by its own .gitignore"
    );
    git(nest.root(), &["add", "-f", ".envai/bin/claude"]);
    assert!(
        ready(&world, &nest, &record, &[])
            .err()
            .unwrap()
            .to_string()
            .contains("git")
    );
}

#[test]
fn base_settings_then_the_callers_then_the_isolation() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    world.write(
        "base/settings.json",
        r#"{"model":"base","theme":"base","claudeMdExcludes":["/base"]}"#,
    );
    record.config.base = Some(world.home.join("base"));
    record.config.confine = true;
    let own = r#"{"model":"own","sandbox":{"enabled":false},"permissions":{"blockReadsOutsideWorkingDirectories":false}}"#;
    let file = world.write("work/app/own.json", own);
    for list in [
        vec!["--settings", own, "-p", "hi"],
        vec!["-p", "hi", "--settings", "own.json"],
        vec!["--settings", file.to_str().unwrap(), "-p", "hi"],
    ] {
        let launch = ready(&world, &nest, &record, &list).unwrap();
        let settings = settings_of(&launch);
        assert_eq!(settings["model"], "own");
        assert_eq!(settings["theme"], "base");
        assert_eq!(
            settings["sandbox"]["enabled"], true,
            "the isolation has the last word"
        );
        assert_eq!(
            settings["permissions"]["blockReadsOutsideWorkingDirectories"],
            true
        );
        assert!(settings["claudeMdExcludes"].as_array().unwrap().len() > 3);
        assert_eq!(sent(&launch)[2..], ["-p", "hi"]);
    }
    let joined = format!("--settings={own}");
    assert_eq!(
        settings_of(&ready(&world, &nest, &record, &[&joined]).unwrap())["model"],
        "own"
    );
}

#[test]
fn bad_settings_stop_the_launch() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    world.write("work/app/list.json", "[]");
    world.write("work/app/broken.json", "{");
    for list in [
        vec!["--settings"],
        vec!["--settings", "{"],
        vec!["--settings", "gone.json"],
        vec!["--settings", "list.json"],
        vec!["--settings", "broken.json"],
    ] {
        assert!(ready(&world, &nest, &record, &list).is_err(), "{list:?}");
    }
}

#[test]
fn what_follows_two_dashes_is_the_prompt() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let launch = ready(&world, &nest, &record, &["-p", "--", "--settings", "x"]).unwrap();
    assert_eq!(sent(&launch)[2..], ["-p", "--", "--settings", "x"]);
}

#[test]
fn the_folders_arguments_come_before_the_callers() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    record.config.args = vec!["--model".into(), "opus".into()];
    let launch = ready(&world, &nest, &record, &["hi"]).unwrap();
    assert_eq!(sent(&launch)[2..], ["--model", "opus", "hi"]);
}

/// Claude takes the last `--settings`, and the isolation is in ours.
#[test]
fn the_profiles_own_settings_argument_is_merged_too() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    for args in [
        vec!["--settings", r#"{"model":"kept"}"#, "-p"],
        vec![r#"--settings={"model":"kept"}"#, "-p"],
    ] {
        record.config.args = args.into_iter().map(Into::into).collect();
        let launch = ready(&world, &nest, &record, &["hi"]).unwrap();
        let settings = settings_of(&launch);
        assert_eq!(settings["model"], "kept");
        assert!(settings["claudeMdExcludes"].is_array());
        assert_eq!(sent(&launch)[2..], ["-p", "hi"]);
        let launch = ready(&world, &nest, &record, &["--settings", "{}"]).unwrap();
        assert!(
            settings_of(&launch).get("model").is_none(),
            "the caller's is the last"
        );
    }
}

#[test]
fn only_a_confined_folder_is_kept_from_opening_doors() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    world.write(
        "base/settings.json",
        r#"{"sandbox":{"excludedCommands":["x"]}}"#,
    );
    record.config.base = Some(world.home.join("base"));
    let own = r#"{"permissions":{"additionalDirectories":["/own"]}}"#;
    for (confine, opened) in [(true, false), (false, true)] {
        record.config.confine = confine;
        let launch = ready(&world, &nest, &record, &["--settings", own]).unwrap();
        let settings = settings_of(&launch);
        assert_eq!(
            settings["sandbox"].get("excludedCommands").is_some(),
            opened
        );
        let dirs = settings["permissions"]["additionalDirectories"]
            .as_array()
            .unwrap();
        assert_eq!(dirs.contains(&"/own".into()), opened);
    }
}

#[test]
fn a_group_is_told_only_to_the_sessions_in_it() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    record.config.confine = true;
    let api = world.home.join("api");
    let group = Folders {
        read: vec![world.home.join("docs")],
        edit: vec![nest.root().into(), api.clone()],
    };
    record.config.groups.insert("back".into(), group);
    let told = |record: &Record| {
        let settings = settings_of(&ready(&world, &nest, record, &[]).unwrap());
        ["api", "docs"].map(|dir| {
            let dir = world.home.join(dir).to_str().unwrap().to_owned();
            let sandbox = settings["sandbox"]["filesystem"].to_string();
            let edit = settings["permissions"]["additionalDirectories"].to_string();
            (sandbox.contains(&dir), edit.contains(&dir))
        })
    };
    assert_eq!(told(&record), [(true, true), (true, true)]);
    let group = record.config.groups.get_mut("back").unwrap();
    group.edit = vec![api];
    assert_eq!(told(&record), [(false, false), (false, false)]);
}

#[test]
fn only_a_confined_folder_gets_a_place_and_notes_of_its_own() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    let place = passing(&nest);
    for confine in [false, true] {
        record.config.confine = confine;
        let launch = ready(&world, &nest, &record, &[]).unwrap();
        let mut env = launch.command.get_envs();
        let told = env.find(|(name, _)| *name == "CLAUDE_CODE_TMPDIR");
        let place = confine.then(|| place.as_os_str());
        assert_eq!(told.and_then(|(_, place)| place), place);
        let notes = settings_of(&launch).get("plansDirectory").is_some();
        assert_eq!(notes, confine);
    }
    let mode = fs::metadata(&place).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    ready(&world, &nest, &record, &[]).expect("the second start finds it there");

    fs::set_permissions(&place, fs::Permissions::from_mode(0o755)).unwrap();
    let refused = ready(&world, &nest, &record, &[]).err().unwrap();
    assert!(refused.to_string().contains("yours alone"), "{refused}");
    fs::remove_dir(&place).unwrap();
}

#[test]
fn what_claude_is_started_from_is_not_its_to_edit() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let settings = settings_of(&ready(&world, &nest, &record, &[]).unwrap());
    let deny = settings["permissions"]["deny"].as_array().unwrap();
    for dir in ["bin", "settings"] {
        let rule = format!("Edit(/{}/**)", nest.dir().join(dir).display());
        assert!(deny.contains(&rule.clone().into()), "{rule} in {deny:?}");
    }
}

#[test]
fn settings_no_claude_was_started_with_for_a_month_go() {
    use envai::core::launch::UNUSED;
    use std::time::SystemTime;
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let current = sent(&ready(&world, &nest, &record, &[]).unwrap())[1].clone();
    let dir = nest.settings_dir();
    let long_ago = SystemTime::now() - UNUSED - std::time::Duration::from_secs(60);
    let lately = SystemTime::now() - UNUSED / 2;
    let at = |name: &str, when: SystemTime| {
        let file = dir.join(name);
        if !file.exists() {
            fs::write(&file, "{}").unwrap();
        }
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(when)
            .unwrap();
        file
    };
    let old = at("0123456789ab.json", long_ago);
    let tokens = at("mcp-0123456789ab.json", long_ago);
    let notes = at("notes.txt", long_ago);
    let recent = at("mcp-recent.json", lately);
    let reused = at(
        Path::new(&current).file_name().unwrap().to_str().unwrap(),
        long_ago,
    );
    fs::create_dir_all(dir.join("old.json")).unwrap();
    ready(&world, &nest, &record, &[]).unwrap();
    assert!(!old.exists() && !tokens.exists());
    assert!(reused.exists(), "used again, so used lately");
    assert!(recent.exists() && notes.exists() && dir.join("old.json").exists());
    ready(&world, &nest, &record, &[]).unwrap();
    assert!(reused.exists());
}

#[test]
fn the_same_settings_are_one_private_file() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let first = sent(&ready(&world, &nest, &record, &[]).unwrap())[1].clone();
    let again = sent(&ready(&world, &nest, &record, &[]).unwrap())[1].clone();
    assert_eq!(first, again);
    assert_eq!(fs::read_dir(nest.settings_dir()).unwrap().count(), 1);
    assert_eq!(
        fs::metadata(&first).unwrap().permissions().mode() & 0o777,
        0o600
    );
    fs::write(&first, "{}").unwrap();
    let launch = ready(&world, &nest, &record, &[]).unwrap();
    assert!(
        settings_of(&launch)["claudeMdExcludes"].is_array(),
        "an edited file is written again"
    );
}

#[test]
fn the_base_is_synced_on_every_start_and_a_lost_one_stops_it() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    world.write("base/skills/one/SKILL.md", "x");
    record.config.base = Some(world.home.join("base"));
    ready(&world, &nest, &record, &[]).unwrap();
    world.write("base/skills/two/SKILL.md", "x");
    ready(&world, &nest, &record, &[]).unwrap();
    assert!(nest.profile().join("skills/two").exists());
    fs::create_dir_all(nest.profile().join("skills/three")).unwrap();
    world.write("base/skills/three/SKILL.md", "x");
    assert_eq!(
        ready(&world, &nest, &record, &[]).unwrap().shadowed,
        ["skills/three"]
    );
    fs::remove_dir_all(world.home.join("base")).unwrap();
    assert!(ready(&world, &nest, &record, &[]).is_err());
}

#[test]
fn arguments_that_are_not_unicode_arrive_as_they_were() {
    use std::os::unix::ffi::OsStringExt;
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let raw = vec![OsString::from_vec(vec![0xff, b'x'])];
    let launch = prepare(&nest, &record, &world.paths, nest.root(), &raw, Vec::new()).unwrap();
    assert_eq!(launch.command.get_args().nth(2).unwrap(), raw[0]);
}

/// The usual profile lies where the project of the home folder keeps its
/// settings, and its hooks have no business in another profile.
#[test]
fn the_usual_settings_stay_out_of_a_profile_at_home() {
    let world = World::new();
    let profile = world.home.join(".claude-other");
    let nest = Nest::on_profile(&world.home, &profile, &world.paths);
    nest.create().unwrap();
    let record = world.install(&nest, PRINT_ENV);
    let sources = |cwd: &Path, list: &[&str]| {
        let args = args(list);
        let launch = prepare(&nest, &record, &world.paths, cwd, &args, env(&[])).unwrap();
        sent(&launch)[2..].to_vec()
    };
    assert_eq!(sources(&world.home, &["hi"]), ["hi"], "there is none yet");
    world.write(".claude/settings.json", "{}");
    assert_eq!(
        sources(&world.home, &["hi"]),
        ["--setting-sources", "user", "hi"]
    );
    assert_eq!(
        sources(&world.home, &["--setting-sources", "project"])[2..],
        ["--setting-sources", "project"],
        "what the person asks for comes last and wins"
    );
    assert_eq!(sources(&world.root(), &["hi"]), ["hi"]);
    world.write("work/app/.claude/settings.json", "{}");
    assert_eq!(
        sources(&world.root(), &["hi"]),
        ["hi"],
        "a project keeps its settings"
    );
    std::os::unix::fs::symlink(world.home.join(".claude"), world.home.join("work/.claude"))
        .unwrap();
    assert_eq!(
        sources(&world.home.join("work"), &["hi"]),
        ["--setting-sources", "user", "hi"],
        "the same place by another name"
    );
}

/// A profile with a GitHub login of its own takes none from the shell, and
/// one without it is left the shell's.
#[test]
fn a_github_login_of_its_own_shuts_out_the_shells() {
    let world = World::new();
    let (nest, record) = world.installed(PRINT_ENV);
    let outer = || {
        env(&[
            ("GH_TOKEN", "personal"),
            ("GITHUB_TOKEN", "personal"),
            ("GH_CONFIG_DIR", "/personal/gh"),
            ("GIT_CONFIG_COUNT", "1"),
            ("GIT_CONFIG_KEY_0", "user.name"),
            ("GIT_CONFIG_VALUE_0", "kept"),
        ])
    };
    let printed = |nest: &Nest| {
        let mut launch = prepare(nest, &record, &world.paths, nest.root(), &[], outer()).unwrap();
        String::from_utf8(fresh(&mut launch.command).stdout).unwrap()
    };
    let without = printed(&nest);
    for kept in [
        "GH_TOKEN=personal",
        "GH_CONFIG_DIR=/personal/gh",
        "GIT_CONFIG_COUNT=1",
    ] {
        assert!(without.contains(kept), "{kept} in {without}");
    }
    let gh = envai::core::github::dir(&nest);
    fs::create_dir_all(&gh).unwrap();
    fs::write(gh.join("hosts.yml"), "github.com:\n    user: octo\n").unwrap();
    let with = printed(&nest);
    assert!(!with.contains("personal"), "{with}");
    for wanted in [
        format!("GH_CONFIG_DIR={}", gh.display()),
        "GIT_CONFIG_KEY_0=user.name".into(),
        "GIT_CONFIG_VALUE_0=kept".into(),
        "GIT_CONFIG_KEY_2=credential.https://github.com.helper".into(),
        "GIT_CONFIG_VALUE_2=!gh auth git-credential".into(),
        "GIT_CONFIG_COUNT=5".into(),
    ] {
        assert!(with.contains(&wanted), "{wanted} in {with}");
    }
}

#[test]
fn commands_held_alone_run_in_the_sandbox_and_nothing_else_is_walled() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    let free = settings_of(&ready(&world, &nest, &record, &[]).unwrap());
    assert!(free.get("sandbox").is_none(), "{free}");
    let more = world.home.join("more");
    record.config.sandbox_commands = true;
    record.config.allow_edit = vec![more.clone()];
    let own = r#"{"sandbox":{"enabled":false,"allowUnsandboxedCommands":true,
        "failIfUnavailable":false,"excludedCommands":["curl"],
        "filesystem":{"allowWrite":["/"],"denyRead":["/x"]},
        "network":{"allowedDomains":["example.com"],"allowAllUnixSockets":true}},
        "permissions":{"additionalDirectories":["/y"]}}"#;
    let launch = ready(&world, &nest, &record, &["--settings", own]).unwrap();
    let settings = settings_of(&launch);
    assert_eq!(
        settings["sandbox"],
        serde_json::json!({
            "enabled": true,
            "failIfUnavailable": true,
            "allowUnsandboxedCommands": false,
            "filesystem": {"denyRead": ["/x"], "allowWrite": [more]},
            "network": {"allowedDomains": ["example.com"]},
        })
    );
    let permissions = &settings["permissions"];
    assert!(
        permissions
            .get("blockReadsOutsideWorkingDirectories")
            .is_none()
    );
    assert_eq!(
        permissions["additionalDirectories"],
        serde_json::json!(["/y"])
    );
    record.config.allow_net = Some(vec!["docs.example".into()]);
    let launch = ready(&world, &nest, &record, &["--settings", own]).unwrap();
    let settings = settings_of(&launch);
    assert_eq!(
        settings["sandbox"]["network"],
        serde_json::json!({"strictAllowlist": true, "allowedDomains": ["docs.example"]})
    );
    let deny = settings["permissions"]["deny"].as_array().unwrap();
    assert!(deny.contains(&"WebFetch".into()) && deny.contains(&"WebSearch".into()));
}

#[test]
fn what_opens_the_sandbox_besides_is_told_where_it_is_the_only_wall() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    world.write(
        "work/app/.claude/settings.json",
        r#"{"sandbox":{"excludedCommands":["x"],"network":{"httpProxyPort":1}}}"#,
    );
    let opened =
        |record: &Record, args: &[&str]| ready(&world, &nest, record, args).unwrap().opened;
    assert!(opened(&record, &[]).is_empty(), "nothing is held");
    record.config.sandbox_commands = true;
    let files = opened(&record, &[]);
    assert_eq!(files.len(), 1, "any site is open: {files:?}");
    assert!(
        files[0].ends_with("sets sandbox.excludedCommands"),
        "{files:?}"
    );
    assert_eq!(opened(&record, &["--add-dir", "/x"]).len(), 2);
    record.config.allow_net = Some(Vec::new());
    assert!(opened(&record, &[])[1].ends_with("httpProxyPort"));
    record.config.confine = true;
    assert!(
        opened(&record, &[]).is_empty(),
        "the doctor tells of the walls"
    );
}

/// What a session's hooks are told, whatever the one around it was told.
#[test]
fn a_start_says_where_the_earlier_sessions_are_only_behind_walls() {
    let world = World::new();
    let (nest, mut record) = world.installed(PRINT_ENV);
    let copies = place(&world.paths, nest.root(), &nest.profile());
    let mut started = |confine: bool, allow_recall: bool| {
        record.config.confine = confine;
        record.config.allow_recall = allow_recall;
        let outer = env(&[("PATH", &world.sandbox_path()), (VAR, "/outer")]);
        let launch = prepare(&nest, &record, &world.paths, nest.root(), &[], outer).unwrap();
        let said = launch.command.get_envs().find(|(name, _)| *name == VAR);
        let said = said.and_then(|(_, value)| value.map(|value| value.to_owned()));
        let hooked = settings_of(&launch)["hooks"]["SessionStart"].is_array();
        (said, hooked)
    };
    assert_eq!(started(false, false), (None, false));
    assert_eq!(started(false, true), (None, false));
    assert_eq!(started(true, false), (Some("".into()), false));
    assert_eq!(started(true, true), (Some(copies.into()), true));
    let _ = fs::remove_dir(passing(&nest));
}
