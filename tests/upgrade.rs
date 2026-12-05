mod support;

use std::cell::Cell;
use std::fs;
use std::io::{Cursor, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{Result, bail};
use envai::core::newest::Newest;
use envai::core::os::Os;
use envai::core::release::Version;
use envai::core::upgrade::{OwnReleases, Place, asset, known as envai_known, sum_in, version_in};
use sha2::{Digest, Sha256};
use support::*;

const NEXT: &str = "#!/bin/sh\necho envai 9.0.0\n";

struct Published {
    newest: Option<&'static str>,
    body: &'static str,
    sum: String,
    asked: Cell<u32>,
}

impl Published {
    fn of(body: &'static str) -> Self {
        Self {
            newest: Some("9.0.0"),
            body,
            sum: hex::encode(Sha256::digest(body)),
            asked: Cell::new(0),
        }
    }
}

impl Newest for Published {
    fn newest(&self) -> Result<Version> {
        self.asked.set(self.asked.get() + 1);
        match self.newest {
            Some(newest) => newest.parse(),
            None => bail!("no network"),
        }
    }
}

impl OwnReleases for Published {
    fn checksum(&self, _: &Version) -> Result<String> {
        Ok(self.sum.clone())
    }

    fn open(&self, _: &Version) -> Result<Box<dyn Read>> {
        Ok(Box::new(Cursor::new(self.body)))
    }
}

fn old(world: &World) -> PathBuf {
    world.write("bin/envai", "the old one")
}

fn replaced(world: &World, published: &Published) -> Result<PathBuf> {
    Place::File(old(world)).replace(published, &version("9.0.0"))
}

#[test]
fn a_newer_one_takes_the_place_of_the_file() {
    let world = World::new();
    let file = replaced(&world, &Published::of(NEXT)).unwrap();
    assert_eq!(file, world.home.join("bin/envai"));
    assert_eq!(fs::read_to_string(&file).unwrap(), NEXT);
    let mode = fs::metadata(&file).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    assert!(leftovers(&world.home.join("bin")).is_empty());
}

#[test]
fn what_is_not_it_leaves_the_old_one_there() {
    let mut altered = Published::of(NEXT);
    altered.sum = "0".repeat(64);
    let other = Published::of("#!/bin/sh\necho envai 8.0.0\n");
    let broken = Published::of("not a program");
    for (published, why) in [
        (altered, "checksum"),
        (other, "not envai 9.0.0"),
        (broken, "nothing was installed"),
    ] {
        let world = World::new();
        let error = format!("{:#}", replaced(&world, &published).unwrap_err());
        assert!(error.contains(why), "{error}");
        let kept = fs::read_to_string(world.home.join("bin/envai")).unwrap();
        assert_eq!(kept, "the old one");
        assert!(leftovers(&world.home.join("bin")).is_empty());
    }
}

#[test]
fn a_folder_that_may_not_be_written_is_said_by_name() {
    let world = World::new();
    old(&world);
    let dir = world.home.join("bin");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let place = Place::File(dir.join("envai"));
    let replaced = place.replace(&Published::of(NEXT), &version("9.0.0"));
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    let error = format!("{:#}", replaced.unwrap_err());
    assert!(error.contains(dir.to_str().unwrap()), "{error}");
}

#[test]
fn who_put_it_here_is_told_by_where_it_is() {
    let home = Path::new("/Users/x");
    let place = |program: &str| Place::of(Path::new(program), home);
    for prefix in ["/opt/homebrew", "/usr/local", "/Users/x/brew"] {
        let brewed = place(&format!("{prefix}/Cellar/envai/0.2.4/bin/envai"));
        let prefix = prefix.into();
        assert_eq!(brewed, Place::Brew { prefix });
    }
    assert_eq!(place("/Users/x/.cargo/bin/envai"), Place::Cargo);
    for file in [
        "/Users/x/.local/bin/envai",
        "/Users/y/.cargo/bin/envai",
        "/opt/Cellar/other/bin/envai",
    ] {
        assert_eq!(place(file), Place::File(file.into()));
    }
    let error = Place::Cargo.replace(&Published::of(NEXT), &version("9.0.0"));
    let error = error.unwrap_err().to_string();
    assert!(
        error.contains("cargo install --locked envai@9.0.0"),
        "{error}"
    );
}

/// A `brew` that notes what it was asked, and an envai beside it.
fn brewed(world: &World, brew: &str, envai: &str) -> Place {
    for (name, text) in [("brew", brew), ("envai", envai)] {
        let file = world.write(&format!("brew/bin/{name}"), text);
        fs::set_permissions(file, fs::Permissions::from_mode(0o755)).unwrap();
    }
    Place::Brew {
        prefix: world.home.join("brew"),
    }
}

#[test]
fn homebrew_brings_what_it_put_here() {
    let world = World::new();
    let brew = "#!/bin/sh\necho \"$* $HOMEBREW_NO_AUTOREMOVE\" >> \"$0.asked\"\n";
    let place = brewed(&world, brew, NEXT);
    let program = place.replace(&Published::of(""), &version("9.0.0"));
    assert_eq!(program.unwrap(), world.home.join("brew/bin/envai"));
    let asked = fs::read_to_string(world.home.join("brew/bin/brew.asked")).unwrap();
    assert_eq!(asked, "update --quiet 1\nupgrade rubilax84/tap/envai 1\n");
    let error = place.replace(&Published::of(""), &version("9.1.0"));
    let error = error.unwrap_err().to_string();
    assert!(error.contains("does not have envai 9.1.0 yet"), "{error}");
    for (brew, why) in [
        ("#!/bin/sh\nexit 1\n", "brew update --quiet failed"),
        ("#!/bin/sh\n[ $1 = update ]\n", "brew upgrade rubilax84"),
    ] {
        let place = brewed(&world, brew, NEXT);
        let error = place.replace(&Published::of(""), &version("9.0.0"));
        let error = error.unwrap_err().to_string();
        assert!(error.contains(why), "{error}");
    }
}

#[test]
fn only_an_address_of_its_own_names_the_newest() {
    let own = "https://gitlab.com/dryaglin.andrei/envai/-/releases";
    assert_eq!(
        version_in(&format!("{own}/v9.0.0")).unwrap(),
        version("9.0.0")
    );
    for address in [
        "",
        "/v9.0.0",
        "https://example.com/v9.0.0",
        &format!("{own}/9.0.0"),
        &format!("{own}/v9.0"),
        &format!("{own}/v9.0.0/../../x"),
    ] {
        assert!(version_in(address).is_err(), "{address}");
    }
}

#[test]
fn a_checksum_is_the_first_word_and_nothing_else_will_do() {
    let sum = "a1".repeat(32);
    assert_eq!(sum_in(&format!("{sum}  envai-macos\n")).unwrap(), sum);
    for text in [
        "",
        "a1a1",
        &"A1".repeat(32),
        &"a1".repeat(33),
        &"zz".repeat(32),
    ] {
        assert!(sum_in(text).is_err(), "{text}");
    }
}

#[test]
fn what_is_newest_is_asked_once_a_day() {
    let world = World::new();
    let known = envai_known(&world.paths);
    let now = SystemTime::now();
    assert!(known.is_stale(now) && known.newer_than(&version("0.1.0")).is_none());
    assert_eq!(known.learn(&Published::of("")).unwrap(), version("9.0.0"));
    let later = |hours: u64| SystemTime::now() + Duration::from_secs(hours * 3600);
    assert!(!known.is_stale(later(0)) && !known.is_stale(later(23)));
    assert!(known.is_stale(later(25)));
    assert!(
        known.is_stale(now - Duration::from_secs(3600)),
        "the clock was moved"
    );
    for (current, newer) in [("8.9.9", true), ("9.0.0", false), ("9.0.1", false)] {
        assert_eq!(
            known.newer_than(&version(current)).is_some(),
            newer,
            "{current}"
        );
    }
}

#[test]
fn without_an_answer_what_was_known_stays_and_is_not_asked_again_at_once() {
    let world = World::new();
    let known = envai_known(&world.paths);
    let mut silent = Published::of("");
    silent.newest = None;
    assert!(known.learn(&silent).is_err());
    assert!(!known.is_stale(SystemTime::now()));
    assert!(known.newer_than(&version("0.1.0")).is_none());
    known.learn(&Published::of("")).unwrap();
    assert!(known.learn(&silent).is_err());
    assert_eq!(known.newer_than(&version("0.1.0")), Some(version("9.0.0")));
    assert_eq!(silent.asked.get(), 2);
}

/// What install.sh and the release pipeline name each file too.
#[test]
fn each_computer_takes_the_file_built_for_it() {
    for (os, arch, file) in [
        (Os::Mac, "aarch64", "envai-macos"),
        (Os::Mac, "x86_64", "envai-macos"),
        (Os::Linux, "x86_64", "envai-linux-x64"),
        (Os::Linux, "aarch64", "envai-linux-arm64"),
    ] {
        assert_eq!(asset(os, arch).unwrap(), file, "{os:?} {arch}");
    }
    for (os, arch) in [(Os::Linux, "riscv64"), (Os::Mac, "powerpc")] {
        let said = asset(os, arch).unwrap_err().to_string();
        assert!(
            said.contains(&format!("no envai is published for {arch}")),
            "{said}"
        );
    }
}
