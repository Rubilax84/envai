mod support;

use std::fs;
use std::path::Path;

use envai::core::config::NestConfig;
use envai::core::confine::walls;
use envai::core::launch::prepare;
use envai::core::nest::Nest;
use envai::core::registry::Record;
use envai::core::servers::{checked, known, take};
use serde_json::{Value, json};
use support::*;

/// A profile with a server of its own, one for a folder, and one for another.
fn profile(world: &World) -> Nest {
    let nest = world.nest();
    let at = |dir: &str| world.home.join(dir).to_str().unwrap().to_owned();
    let server = |command: &str| json!({"command": command, "env": {"TOKEN": "x"}});
    let account = json!({
        "mcpServers": {"git": server("git"), "db": server("db")},
        "projects": {
            at("work/app"): {"mcpServers": {"db": server("db of app"), "local": server("local")}},
            at("work/app/in"): {"mcpServers": {"db": server("db of in")}},
            at("work/other"): {"mcpServers": {"there": server("there")}},
            at("work"): {},
        },
    });
    fs::write(nest.profile().join(".claude.json"), account.to_string()).unwrap();
    nest
}

fn named(names: &[&str]) -> NestConfig {
    NestConfig {
        confine: true,
        allow_mcp: Some(names.iter().map(|name| name.to_string()).collect()),
        ..Default::default()
    }
}

fn given(args: &[String]) -> Value {
    let file = args.last().unwrap().strip_prefix("--mcp-config=").unwrap();
    serde_json::from_slice(&fs::read(file).unwrap()).unwrap()
}

fn commands(args: &[String]) -> Vec<(String, String)> {
    let given = given(args);
    let servers = given["mcpServers"].as_object().unwrap().iter();
    let command = |server: &Value| server["command"].as_str().unwrap().to_owned();
    servers
        .map(|(name, server)| (name.clone(), command(server)))
        .collect()
}

#[test]
fn each_server_is_given_as_the_person_added_it() {
    let world = World::new();
    let nest = profile(&world);
    let taken = |cwd: &str, names: &[&str]| {
        take(
            &nest,
            &named(names),
            &world.paths,
            &world.home.join(cwd),
            &[],
        )
        .unwrap()
    };
    let here = taken("work/app", &["db", "git", "local"]);
    let pairs = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    };
    let expected = [("db", "db of app"), ("git", "git"), ("local", "local")];
    assert_eq!(commands(&here.args), pairs(&expected));
    assert_eq!(here.args[..2], ["--no-chrome", "--strict-mcp-config"]);
    assert_eq!(given(&here.args)["mcpServers"]["git"]["env"]["TOKEN"], "x");
    assert!(here.missing.is_empty());
    let inside = taken("work/app/in/deep", &["db", "local"]);
    let expected = [("db", "db of in"), ("local", "local")];
    assert_eq!(commands(&inside.args), pairs(&expected));
    let elsewhere = taken("work/new", &["db", "local", "there"]);
    assert_eq!(commands(&elsewhere.args), pairs(&[("db", "db")]));
    assert_eq!(elsewhere.missing, ["local", "there"]);
}

#[test]
fn the_file_of_the_servers_is_the_profiles_own() {
    use std::os::unix::fs::PermissionsExt;
    let world = World::new();
    let nest = profile(&world);
    let taken = take(&nest, &named(&["git"]), &world.paths, nest.root(), &[]).unwrap();
    let file = taken.args[2].strip_prefix("--mcp-config=").unwrap();
    assert!(Path::new(file).starts_with(nest.settings_dir()));
    let mode = fs::metadata(file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let shut = walls(&nest, &named(&["git"]), &world.paths);
    let shut = shut["sandbox"]["filesystem"]["denyWrite"]
        .as_array()
        .unwrap();
    assert!(shut.contains(&json!(nest.settings_dir())));
}

#[test]
fn with_none_there_is_nothing_to_give() {
    let world = World::new();
    let nest = profile(&world);
    for names in [&[][..], &["gone"]] {
        let taken = take(&nest, &named(names), &world.paths, nest.root(), &[]).unwrap();
        assert_eq!(taken.args, ["--no-chrome", "--strict-mcp-config"]);
        assert_eq!(taken.missing, names);
    }
    fs::write(nest.profile().join(".claude.json"), "{").unwrap();
    let taken = take(&nest, &named(&["git"]), &world.paths, nest.root(), &[]).unwrap();
    assert_eq!(taken.missing, ["git"]);
    assert!(known(&nest.profile(), &world.paths).is_empty());
}

#[test]
fn named_servers_hold_without_walls_and_without_names_claude_looks_for_itself() {
    let world = World::new();
    let nest = profile(&world);
    let open = NestConfig {
        confine: false,
        ..named(&["git"])
    };
    let any = NestConfig {
        allow_mcp: None,
        ..named(&[])
    };
    let taken = |config| take(&nest, config, &world.paths, nest.root(), &[]).unwrap();
    assert_eq!(
        taken(&open).args[..2],
        ["--no-chrome", "--strict-mcp-config"]
    );
    assert_eq!(commands(&taken(&open).args), [("git".into(), "git".into())]);
    let looks = taken(&any);
    assert!(looks.args.is_empty() && looks.missing.is_empty());
    let connectors = |config: &NestConfig| {
        walls(&nest, config, &world.paths)["disableClaudeAiConnectors"].clone()
    };
    assert_eq!(connectors(&named(&[])), true);
    assert_eq!(connectors(&named(&["git"])), true);
    assert!(connectors(&any).is_null());
}

/// Whatever the base lists; what the person passes counts.
#[test]
fn claude_may_start_the_servers_it_is_given_and_no_others() {
    let world = World::new();
    let (_, mut record) = world.installed("#!/bin/sh\n");
    let nest = profile(&world);
    let more = r#"{"allowedMcpServers": [{"serverName": "x"}]}"#;
    world.write("base/settings.json", more);
    let passed = r#"--mcp-config={"mcpServers": {"p": {"command": "p"}}}"#;
    let allowed = |record: &Record, given: &[&str]| {
        let path = world.sandbox_path();
        let env = env(&[("PATH", &path)]);
        let launch = prepare(&nest, record, &world.paths, nest.root(), &args(given), env);
        let command = launch.unwrap().command;
        let file = command.get_args().nth(1).unwrap().to_owned();
        let settings: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        settings["allowedMcpServers"].clone()
    };
    for (confine, sandbox) in [(true, false), (false, true), (false, false)] {
        record.config = NestConfig {
            confine,
            sandbox_commands: sandbox,
            base: Some(world.home.join("base")),
            ..named(&["git", "gone"])
        };
        let git = json!({"serverCommand": ["git"]});
        assert_eq!(allowed(&record, &["--settings", more]), json!([git]));
        let both = json!([git, {"serverCommand": ["p"]}]);
        assert_eq!(allowed(&record, &[passed]), both);
        record.config.args = vec![passed.into()];
        assert_eq!(allowed(&record, &[]), both, "set for every start");
        record.config = named(&[]);
        assert_eq!(allowed(&record, &[]), json!([]));
        record.config.allow_mcp = None;
        assert!(allowed(&record, &[]).is_null());
    }
}

/// One more word after `--mcp-config` would be taken for another such file.
#[test]
fn what_the_person_asked_comes_after_the_servers() {
    let world = World::new();
    let (_, mut record) = world.installed("#!/bin/sh\n");
    let nest = profile(&world);
    record.config = named(&["git", "gone"]);
    let launch = prepare(
        &nest,
        &record,
        &world.paths,
        nest.root(),
        &args(&["hello"]),
        env(&[("PATH", &world.sandbox_path())]),
    );
    let launch = launch.unwrap();
    let sent: Vec<_> = launch
        .command
        .get_args()
        .map(|arg| arg.to_str().unwrap())
        .collect();
    assert_eq!(sent[2..4], ["--no-chrome", "--strict-mcp-config"]);
    assert!(sent[4].starts_with("--mcp-config=/"));
    assert_eq!(sent[5..], ["hello"]);
    assert_eq!(launch.missing, ["gone"]);
}

#[test]
fn every_server_of_the_profile_can_be_named() {
    let world = World::new();
    let nest = profile(&world);
    let names: Vec<_> = known(&nest.profile(), &world.paths).into_iter().collect();
    assert_eq!(names, ["db", "git", "local", "there"]);
    for name in ["git", "a-b_C9"] {
        assert_eq!(checked(name).unwrap(), name);
    }
    for name in ["a b", "a.b", "a/b", "a:b", "\u{e9}"] {
        assert!(checked(name).is_err(), "{name}");
    }
}

/// A server may be called so, and then it would be named and not meant.
#[test]
fn any_and_none_are_not_names() {
    for raw in ["git,none", "any,git", "git,,db", "git,"] {
        assert!(envai::core::named::parse(raw, checked).is_err(), "{raw}");
    }
}
