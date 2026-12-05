//! What is published of each program, beside what this Mac has.

mod support;

use std::collections::BTreeMap;
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use anyhow::{Result, bail};
use envai::core::agent::AgentKind;
use envai::core::newest::Newest;
use envai::core::npm::{address, version_in};
use envai::core::os::THIS_COMPUTER;
use envai::core::program::{Program, Tool};
use envai::core::release::Version;
use envai::core::remote::{Here, Published, every, listing};
use support::*;

struct Said(Option<&'static str>);

impl Newest for Said {
    fn newest(&self) -> Result<Version> {
        match self.0 {
            Some(version) => Ok(version.parse()?),
            None => bail!("cannot reach the registry"),
        }
    }
}

fn npm(package: &'static str) -> Box<dyn Newest> {
    assert_eq!(
        package, "@openai/codex",
        "asked by the package npm installs"
    );
    Box::new(Said(Some("0.63.0")))
}

fn npm_down(_: &'static str) -> Box<dyn Newest> {
    Box::new(Said(None))
}

fn nothing_installed(_: Tool) -> bool {
    false
}

#[test]
fn every_program_has_its_lines_aligned_and_claude_one_for_each_line() {
    let releases = FakeReleases::of(b"claude");
    let published = Published {
        claude: &releases,
        npm: &npm,
        codeglance: &Said(Some("0.3.5")),
    };
    let claudes = BTreeMap::from([
        (version("2.1.330"), vec!["work".into(), "home".into()]),
        (version("2.1.333"), vec![]),
    ]);
    let installed = |tool: Tool| tool == Tool::Codeglance;
    let here = Here {
        claudes: &claudes,
        installed: &installed,
    };
    assert_eq!(
        listing(&every().unwrap(), &published, &here),
        format!(
            "claude@stable  2.1.330  on {THIS_COMPUTER}, used by work, home\n\
         claude@latest  2.1.333  on {THIS_COMPUTER}\n\
         codex          0.63.0\n\
         agy            its installer brings the newest; no versions are listed\n\
         codeglance     0.3.5  installed"
        )
    );
}

#[test]
fn a_version_this_mac_lacks_is_shown_bare_and_one_that_cannot_be_told_says_why() {
    let releases = FakeReleases::of(b"claude");
    let published = Published {
        claude: &releases,
        npm: &npm_down,
        codeglance: &Said(None),
    };
    let here = Here {
        claudes: &BTreeMap::new(),
        installed: &nothing_installed,
    };
    let programs = [
        Program::Claude(None),
        Program::Tool(Tool::Agent(AgentKind::Codex)),
        Program::Tool(Tool::Codeglance),
    ];
    assert_eq!(
        listing(&programs, &published, &here),
        "claude@stable  2.1.330\n\
         claude@latest  2.1.333\n\
         codex          cannot tell: cannot reach the registry\n\
         codeglance     cannot tell: cannot reach the registry"
    );
}

#[test]
fn one_program_alone_is_one_line() {
    let releases = FakeReleases::of(b"claude");
    let published = Published {
        claude: &releases,
        npm: &npm,
        codeglance: &Said(Some("0.3.5")),
    };
    let here = Here {
        claudes: &BTreeMap::new(),
        installed: &nothing_installed,
    };
    let agy = [Program::Tool(Tool::Agent(AgentKind::Antigravity))];
    assert_eq!(
        listing(&agy, &published, &here),
        "agy  its installer brings the newest; no versions are listed"
    );
}

#[test]
fn npm_names_the_newest_of_a_package() {
    assert_eq!(
        version_in(r#"{"name":"@openai/codex","version":"0.63.0"}"#).unwrap(),
        version("0.63.0")
    );
    assert_eq!(
        version_in("<html>").unwrap_err().to_string(),
        "npm answered in a way envai cannot read"
    );
    assert_eq!(
        version_in(r#"{"version":"soon"}"#).unwrap_err().to_string(),
        "npm names a version envai cannot read: soon"
    );
}

#[test]
fn npm_is_asked_about_a_scoped_package_as_npm_asks() {
    assert_eq!(
        address("@openai/codex"),
        "https://registry.npmjs.org/@openai%2Fcodex/latest"
    );
    assert_eq!(address("tool"), "https://registry.npmjs.org/tool/latest");
}

/// A registry that answers only once the other has been asked too: asked
/// one after the other, the first gives up and its line says so.
struct Meeting<'a> {
    met: &'a (Mutex<u32>, Condvar),
    version: &'static str,
}

impl Newest for Meeting<'_> {
    fn newest(&self) -> Result<Version> {
        let (count, arrived) = self.met;
        let mut count = count.lock().unwrap();
        *count += 1;
        arrived.notify_all();
        let (count, waited) = arrived
            .wait_timeout_while(count, Duration::from_secs(5), |count| *count < 2)
            .unwrap();
        if waited.timed_out() {
            bail!("asked alone after {count} of 2")
        }
        self.version.parse()
    }
}

#[test]
fn the_registries_are_asked_at_the_same_time() {
    let met: &'static _ = Box::leak(Box::new((Mutex::new(0), Condvar::new())));
    let npm = |_: &'static str| {
        Box::new(Meeting {
            met,
            version: "0.63.0",
        }) as Box<dyn Newest>
    };
    let releases = FakeReleases::of(b"claude");
    let published = Published {
        claude: &releases,
        npm: &npm,
        codeglance: &Meeting {
            met,
            version: "0.3.5",
        },
    };
    let here = Here {
        claudes: &BTreeMap::new(),
        installed: &nothing_installed,
    };
    let programs = [
        Program::Tool(Tool::Agent(AgentKind::Codex)),
        Program::Tool(Tool::Codeglance),
    ];
    assert_eq!(
        listing(&programs, &published, &here),
        "codex       0.63.0\ncodeglance  0.3.5"
    );
}
