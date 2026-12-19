use std::os::unix::fs::PermissionsExt;

use super::*;

/// Logins held for the services named, none for the rest.
struct Held(&'static [&'static str]);

impl Logins for Held {
    fn find(&self, service: &str, _: Option<&str>) -> Login {
        match self.0.contains(&service) {
            true => Login::Held,
            false => Login::Absent,
        }
    }
}

struct World {
    dir: tempfile::TempDir,
}

impl World {
    /// With the commands named installed.
    fn new(installed: &[&str]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        for command in installed {
            let program = bin.join(command);
            std::fs::write(&program, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        Self { dir }
    }

    fn ground<'a>(&'a self, logins: &'a dyn Logins) -> Ground<'a> {
        Ground {
            home: self.dir.path(),
            path: Some(self.dir.path().join("bin").into()),
            logins,
        }
    }

    fn picked(
        &self,
        settings: &Settings,
        launched: AgentKind,
        logins: &dyn Logins,
    ) -> Option<Result<String, String>> {
        let profile = launched.agent().usual_profile(self.dir.path());
        let picked = judge(settings, launched, &profile, &self.ground(logins));
        picked.map(|it| it.map(|model| model.id()))
    }
}

fn set(judge: Choice, model: Option<&str>) -> Settings {
    Settings {
        judge,
        model: model.map(String::from),
        url: None,
    }
}

const BOTH: Held = Held(&["Codex Auth", "gemini"]);

#[test]
fn a_judge_that_is_off_is_not_looked_for() {
    let world = World::new(&["codex"]);
    assert_eq!(
        world.picked(&set(Choice::Off, None), AgentKind::Codex, &BOTH),
        None
    );
}

#[test]
fn auto_takes_the_agent_that_starts_then_the_others_in_order() {
    let world = World::new(&["claude", "codex", "agy"]);
    let auto = set(Choice::Auto, Some("ignored"));
    let codex = world.picked(&auto, AgentKind::Codex, &BOTH);
    assert_eq!(
        codex,
        Some(Ok("codex:gpt-6-luna".into())),
        "its own model: the setting is for one named"
    );
    // Claude is not signed in here (no account): the next that is.
    let next = world.picked(&auto, AgentKind::Claude, &BOTH);
    assert_eq!(next, Some(Ok("codex:gpt-6-luna".into())));
    let only_agy = Held(&["gemini"]);
    let agy = world.picked(&auto, AgentKind::Claude, &only_agy);
    let agy = agy.unwrap().unwrap();
    assert!(agy.starts_with("agy:"), "{agy}");
    let agy = world
        .picked(&auto, AgentKind::Antigravity, &BOTH)
        .unwrap()
        .unwrap();
    assert!(
        agy.starts_with("agy:"),
        "the one that starts before the others: {agy}"
    );
    let none = world.picked(&auto, AgentKind::Claude, &Held(&[]));
    assert_eq!(none, Some(Err("no judge available".into())));
    let bare = World::new(&[]);
    let none = bare.picked(&auto, AgentKind::Codex, &BOTH);
    assert_eq!(none, Some(Err("no judge available".into())));
}

#[test]
fn an_agent_named_is_used_with_the_model_set_or_said_to_be_missing() {
    let world = World::new(&["codex"]);
    let codex = world.picked(
        &set(Choice::Codex, Some("custom")),
        AgentKind::Claude,
        &BOTH,
    );
    assert_eq!(codex, Some(Ok("codex:custom".into())));
    let unsigned = world.picked(&set(Choice::Codex, None), AgentKind::Claude, &Held(&[]));
    assert_eq!(unsigned, Some(Err("Codex is not signed in".into())));
    let missing = world.picked(&set(Choice::Antigravity, None), AgentKind::Claude, &BOTH);
    let missing = missing.unwrap().unwrap_err();
    assert!(missing.ends_with("is not installed"), "{missing}");
    let claude = world.picked(&set(Choice::Claude, None), AgentKind::Claude, &BOTH);
    assert!(claude.unwrap().is_err());
}

#[test]
fn a_local_judge_needs_a_model_and_an_address_on_this_computer() {
    let world = World::new(&[]);
    let none = world.picked(&set(Choice::Local, None), AgentKind::Claude, &BOTH);
    assert!(none.unwrap().unwrap_err().contains("needs a model"));
    let local = world.picked(&set(Choice::Local, Some("qwen")), AgentKind::Claude, &BOTH);
    assert_eq!(local, Some(Ok("local:qwen".into())));
    let mut away = set(Choice::Local, Some("qwen"));
    away.url = Some("http://example.com/v1".into());
    assert!(
        world
            .picked(&away, AgentKind::Claude, &BOTH)
            .unwrap()
            .is_err()
    );
}

#[test]
fn the_profile_that_starts_is_named_to_its_judge_where_it_is_not_the_usual_one() {
    let world = World::new(&["codex"]);
    let ground = world.ground(&BOTH);
    let other = world.dir.path().join(".codex-work");
    let cli = ready(AgentKind::Codex, AgentKind::Codex, &other, &ground).unwrap();
    assert_eq!(cli.profile, Some(other.clone()));
    let usual = AgentKind::Codex.agent().usual_profile(world.dir.path());
    let cli = ready(AgentKind::Codex, AgentKind::Codex, &usual, &ground).unwrap();
    assert_eq!(cli.profile, None);
    let cli = ready(AgentKind::Codex, AgentKind::Claude, &other, &ground).unwrap();
    assert_eq!(
        cli.profile, None,
        "another agent's judge uses its usual profile"
    );
}

#[test]
fn a_payer_is_the_account_whichever_profile_it_is_in() {
    let of = |email: Option<&str>, company: Option<&str>, profile: &str| {
        let identity = Identity {
            email: email.map(String::from),
            company: company.map(String::from),
            ..Identity::default()
        };
        payer(AgentKind::Claude, &identity, Path::new(profile))
    };
    let mine = of(Some("a@example.com"), None, "/one");
    assert_eq!(mine, of(Some("A@Example.com"), None, "/two"));
    assert_ne!(mine, of(Some("b@example.com"), None, "/one"));
    assert_ne!(mine, of(Some("a@example.com"), Some("Company"), "/one"));
    assert!(!mine.contains("example"), "{mine}");
    // Not known: each profile on its own.
    assert_ne!(of(None, None, "/one"), of(None, None, "/two"));
    let known = Identity {
        email: Some("a@example.com".into()),
        ..Identity::default()
    };
    assert_ne!(mine, payer(AgentKind::Codex, &known, Path::new("/one")));
}
