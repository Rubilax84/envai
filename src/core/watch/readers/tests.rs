use std::fs;
use std::os::unix::fs::symlink;

use super::*;
use crate::core::agent::AgentKind;

struct Here(tempfile::TempDir);

impl Here {
    fn home(&self) -> PathBuf {
        self.0.path().canonicalize().unwrap()
    }

    fn folder(&self, name: &str) -> PathBuf {
        let path = self.home().join(name);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn readers(&self, profiles: &[(AgentKind, &str)]) -> Readers {
        let watched = profiles.iter().map(|(agent, profile)| Watched {
            agent: *agent,
            profile: self.home().join(profile),
        });
        Readers::of(&watched.collect::<Vec<_>>(), &self.home())
    }
}

#[test]
fn a_unit_is_missed_by_its_own_profile_alone_and_told_of_after_it_is_gone() {
    let here = Here(tempfile::tempdir().unwrap());
    let unit = here.folder(".one/skills/bad");
    here.folder(".two/skills/good");
    let readers = here.readers(&[(AgentKind::Claude, ".one"), (AgentKind::Claude, ".two")]);
    let one = [here.home().join(".one")];
    assert_eq!(readers.profiles(&unit), one);
    fs::remove_dir(&unit).unwrap();
    assert_eq!(readers.profiles(&unit), one, "gone");
    assert!(
        readers
            .profiles(&here.home().join("elsewhere/x"))
            .is_empty()
    );
    assert!(
        readers.profiles(Path::new("/")).len() == 2,
        "all lies below it"
    );
}

#[test]
fn every_agent_that_reads_a_shared_folder_misses_what_was_in_it() {
    let here = Here(tempfile::tempdir().unwrap());
    for kind in AgentKind::ALL {
        let places = kind.agent().usual_profile(&here.home());
        let read = kind.instructions();
        let mut read_any = false;
        for place in read.instructions(&places, &here.home(), &here.home()) {
            let Place::Tree(tree) = place else { continue };
            // What an administrator sets lies outside the test's own folder.
            if !tree.starts_with(here.home()) {
                continue;
            }
            read_any = true;
            fs::create_dir_all(tree.join("bad")).unwrap();
            let watched = [Watched {
                agent: kind,
                profile: places.clone(),
            }];
            let readers = Readers::of(&watched, &here.home());
            assert_eq!(readers.profiles(&tree.join("bad")), [&places], "{tree:?}");
        }
        assert!(read_any, "{kind:?} reads no folder");
    }
}

#[test]
fn a_profile_that_reaches_it_through_a_link_misses_it_too() {
    let here = Here(tempfile::tempdir().unwrap());
    let unit = here.folder(".one/skills/bad");
    let two = here.folder(".two");
    symlink(here.home().join(".one/skills"), two.join("skills")).unwrap();
    let three = here.folder(".three/skills");
    symlink(&unit, three.join("mine")).unwrap();
    let four = here.folder(".four/skills");
    symlink(here.folder("other/bad"), four.join("bad")).unwrap();
    let claude = |name| (AgentKind::Claude, name);
    let readers = here.readers(&[".one", ".two", ".three", ".four"].map(claude));
    let missed = [".one", ".two", ".three"].map(|name| here.home().join(name));
    assert_eq!(readers.profiles(&unit), missed);
    let named = two.join("skills/bad");
    assert_eq!(readers.profiles(&named), missed, "named through a link");
}
