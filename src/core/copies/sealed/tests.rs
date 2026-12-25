use std::fs;
use std::iter;

use super::*;
use crate::core::confine::of_project;
use crate::core::scan::Managed;
use crate::core::strictness::Strictness;

struct Place {
    dir: tempfile::TempDir,
    config: NestConfig,
}

/// A project beside its copy, on a profile with nothing open.
fn sealed() -> Place {
    let dir = tempfile::tempdir().unwrap();
    let place = Place {
        dir,
        config: NestConfig {
            confine: true,
            strict: Strictness::Whole,
            allow_net: Some(Vec::new()),
            allow_mcp: Some(Vec::new()),
            ..NestConfig::default()
        },
    };
    fs::create_dir_all(place.at("work/app/.git")).unwrap();
    fs::create_dir_all(place.at("copies/app")).unwrap();
    place
}

impl Place {
    fn at(&self, path: &str) -> PathBuf {
        self.dir.path().canonicalize().unwrap().join(path)
    }

    fn unsealed(&self) -> Unsealed {
        self.asked("profile", &self.at("work/app"))
    }

    fn asked(&self, profile: &str, project: &Path) -> Unsealed {
        let paths = Paths::new(&self.at(""), None);
        let nest = Nest::on_profile(&self.at("copies/app"), &self.at(profile), &paths);
        let nest = nest.copy_of(project);
        let sealing = Sealing {
            project,
            start: outside::Start {
                nest: &nest,
                config: &self.config,
                project: &of_project(&nest, nest.root()),
                args: &[],
                managed: &Managed {
                    settings: vec![self.at("managed-settings.json")],
                    servers: self.at("managed-mcp.json"),
                },
            },
            doors: &Doors::of(&self.at("envai"), iter::empty()),
            paths: &paths,
        };
        sealing.unsealed()
    }

    #[track_caller]
    fn is_open(&self, what: &str, why: &str) {
        let Unsealed { loose, by } = self.unsealed();
        assert_eq!(loose.len(), 1, "{loose:?}");
        assert_eq!(loose[0].what, what);
        assert!(loose[0].why.contains(why), "{loose:?}");
        assert!(by.is_empty(), "{by:?}");
    }
}

#[test]
fn a_project_nothing_reaches_is_sealed() {
    let place = sealed();
    assert_eq!(place.unsealed().loose, []);
}

#[test]
fn what_an_administrator_sets_keeps_a_copy_from_being_sealed() {
    let place = sealed();
    fs::write(place.at("managed-mcp.json"), "{}").unwrap();
    place.is_open("MCP servers", "managed-mcp.json");
    fs::remove_file(place.at("managed-mcp.json")).unwrap();
    fs::write(place.at("managed-settings.json"), "{}").unwrap();
    let Unsealed { loose, .. } = place.unsealed();
    let names: Vec<_> = loose.iter().map(|one| one.what).collect();
    assert_eq!(names, ["MCP servers", "hooks"]);
    let named = |one: &Loose| one.why.contains("managed-settings.json");
    assert!(loose.iter().all(named), "{loose:?}");
}

#[test]
fn a_profile_kept_in_the_project_is_in_it() {
    let place = sealed();
    let Unsealed { loose, .. } = place.asked("work/app/logins/work", &place.at("work/app"));
    assert!(
        loose
            .iter()
            .any(|one| one.what == PROJECT && one.why.contains("logins/work open")),
        "{loose:?}"
    );
}

/// As the logins among the toolchains are: shut by a path of its own.
#[test]
fn a_project_in_a_folder_that_builds_read_can_be_sealed() {
    let place = sealed();
    fs::rename(place.at("work"), place.at("go")).unwrap();
    let project = place.at("go/app");
    let paths = Paths::new(&place.at(""), None);
    assert!(readable(&Nest::at(&project), &place.config, &paths).contains(&place.at("go")));
    let Unsealed { loose, .. } = place.asked("profile", &project);
    assert_eq!(loose, []);
}

#[test]
fn each_setting_is_named_once_and_in_its_order() {
    let mut place = sealed();
    let work = place.at("work");
    place.config.base = Some(work.clone());
    place.config.allow_read = vec![work.clone(), place.at("else"), work.join("app")];
    place.config.allow_edit = vec![work];
    let Unsealed { loose, by } = place.unsealed();
    assert_eq!(by, [Key::Base, Key::AllowRead, Key::AllowEdit]);
    let of_project = loose.iter().filter(|one| one.what == PROJECT);
    assert_eq!(of_project.count(), 4, "{loose:?}");
}

#[test]
fn a_project_kept_elsewhere_or_gone_cannot_be_sealed() {
    let place = sealed();
    let git = place.at("work/app/.git");
    fs::remove_dir(&git).unwrap();
    fs::write(&git, "gitdir: /x").unwrap();
    place.is_open(PROJECT, "its commits are kept in another folder");
    fs::remove_dir_all(place.at("work/app")).unwrap();
    place.is_open(PROJECT, "no longer at");
    fs::write(place.at("work/app"), "").unwrap();
    place.is_open(PROJECT, "no longer at");
}
