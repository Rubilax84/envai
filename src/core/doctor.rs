use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::base::{self, Memory};
use super::confine::guarantees::{self, Walls};
use super::doors::Doors;
use super::fsutil::{pasteable, tilde};
use super::install::{AnthropicSignature, SignatureCheck, sha256_of};
use super::isolation;
use super::nest::Nest;
use super::os::Os;
use super::paths::Paths;
use super::registry::{Record, RegistryStore};
use super::sandbox;
use super::shell::Terminal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Attention,
    Broken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub verdict: Verdict,
    pub title: String,
    pub detail: String,
}

impl Finding {
    pub fn new(verdict: Verdict, title: &str, detail: impl Into<String>) -> Self {
        Self {
            verdict,
            title: title.into(),
            detail: detail.into(),
        }
    }
}

pub struct Examined<'a> {
    pub nest: &'a Nest,
    pub record: &'a Record,
    pub paths: &'a Paths,
    pub terminal: Option<Terminal>,
    /// Inside Claude's sandbox macOS calls every signature broken.
    pub sandboxed: bool,
    /// The `PATH` Claude is started with, where its sandbox's programs are.
    pub path: Option<OsString>,
}

/// One question each. A new check is a new function in the list.
type Check = fn(&Examined) -> Finding;
pub const CHECKS: [Check; 9] = [
    installed,
    signed,
    walls_can_stand,
    guarantees_hold,
    untracked,
    private,
    base_linked,
    hooked,
    parent_skills,
];

pub fn examine(examined: &Examined) -> Vec<Finding> {
    side_by_side(&CHECKS, examined)
}

/// Every check at once, each on a thread of its own, the findings in the
/// order of the list. They only read, and the slow ones wait on other
/// programs or the disk (the binary's hash, codesign, codeglance), so the
/// doctor takes as long as the slowest, not all of them added up.
pub fn side_by_side<T: Sync, C: Fn(&T) -> Finding + Sync>(
    checks: &[C],
    subject: &T,
) -> Vec<Finding> {
    std::thread::scope(|scope| {
        let running: Vec<_> = checks
            .iter()
            .map(|check| scope.spawn(move || check(subject)))
            .collect();
        running
            .into_iter()
            .map(|check| {
                check
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

fn installed(e: &Examined) -> Finding {
    const TITLE: &str = "Claude is the one that was installed";
    let Some(installed) = &e.record.installed else {
        return Finding::new(Verdict::Broken, TITLE, "not installed; run envai update");
    };
    match sha256_of(&e.nest.binary()) {
        Ok(sha) if sha == installed.sha256 => {
            Finding::new(Verdict::Good, TITLE, format!("{}", installed.version))
        }
        Ok(_) => Finding::new(Verdict::Broken, TITLE, "replaced; run envai update"),
        Err(_) => Finding::new(Verdict::Broken, TITLE, "missing; run envai update"),
    }
}

fn signed(e: &Examined) -> Finding {
    const TITLE: &str = "Signed by Anthropic";
    if e.paths.places.os == Os::Linux {
        return Finding::new(
            Verdict::Good,
            TITLE,
            "Linux builds are not signed one by one; this one matched a manifest Anthropic signed",
        );
    }
    match AnthropicSignature.check(&e.nest.binary()) {
        Ok(()) => Finding::new(Verdict::Good, TITLE, "macOS confirms it"),
        Err(_) if e.sandboxed => Finding::new(
            Verdict::Attention,
            TITLE,
            "macOS cannot tell from inside a sandbox; use a terminal of your own",
        ),
        Err(_) => Finding::new(Verdict::Broken, TITLE, "no valid signature"),
    }
}

/// What envai makes hold for Claude here; for the agents it only starts,
/// nothing but the scan yet.
fn guarantees_hold(e: &Examined) -> Finding {
    const TITLE: &str = "What envai makes hold here";
    let config = e.record.config.in_folder(e.nest.root());
    let walls = Walls::around(e.nest, &config, e.nest.root(), &[]);
    let registry = RegistryStore::new(e.paths.registry_file()).load();
    let Ok(registry) = registry else {
        return Finding::new(Verdict::Broken, TITLE, "envai's list cannot be read");
    };
    let rows = guarantees::rows(walls.as_ref(), &Doors::known(&registry, e.paths));
    let unheld: Vec<String> = guarantees::unheld(&rows)
        .iter()
        .map(|row| format!("{} ({})", row.guarantee.name(), row.why))
        .collect();
    let others = match config.strict {
        true => "Codex and Antigravity are not started here: envai cannot wall them yet",
        false => "Codex and Antigravity: only the scan",
    };
    match (unheld.is_empty(), config.strict) {
        (true, _) => Finding::new(
            Verdict::Good,
            TITLE,
            format!("everything for Claude; {others}"),
        ),
        (false, false) => Finding::new(
            Verdict::Good,
            TITLE,
            format!("not strict; for Claude not {}; {others}", unheld.join(", ")),
        ),
        (false, true) => Finding::new(
            Verdict::Broken,
            TITLE,
            format!(
                "strict, so Claude is not started: not {}; {others}",
                unheld.join(", ")
            ),
        ),
    }
}

fn walls_can_stand(e: &Examined) -> Finding {
    const TITLE: &str = "Claude's sandbox can be built";
    if !e.record.config.holds_commands() {
        return Finding::new(
            Verdict::Good,
            TITLE,
            "not needed: the commands here are not held in it",
        );
    }
    let os = e.paths.places.os;
    match sandbox::missing(os, e.path.clone()).as_slice() {
        [] if os == Os::Mac => Finding::new(Verdict::Good, TITLE, "macOS has it built in"),
        [] => Finding::new(Verdict::Good, TITLE, "bubblewrap and socat are installed"),
        missing => Finding::new(Verdict::Broken, TITLE, sandbox::advice(missing)),
    }
}

fn untracked(e: &Examined) -> Finding {
    const TITLE: &str = "Out of git's reach";
    match e.nest.refuse_if_tracked() {
        Ok(()) => Finding::new(Verdict::Good, TITLE, "nothing of it is committed"),
        Err(error) => Finding::new(Verdict::Broken, TITLE, error.to_string()),
    }
}

fn private(e: &Examined) -> Finding {
    use std::os::unix::fs::PermissionsExt;
    const TITLE: &str = "Profile is yours alone";
    match std::fs::metadata(e.nest.profile()) {
        Ok(meta) if meta.permissions().mode() & 0o077 == 0 => {
            Finding::new(Verdict::Good, TITLE, "no other user can read it")
        }
        Ok(_) => Finding::new(
            Verdict::Attention,
            TITLE,
            format!(
                "others can read it; run chmod 700 {}",
                pasteable(&e.nest.profile(), &e.paths.home)
            ),
        ),
        Err(_) => Finding::new(Verdict::Broken, TITLE, "missing; run envai update"),
    }
}

fn base_linked(e: &Examined) -> Finding {
    const TITLE: &str = "Base is within reach";
    let Some(base) = &e.record.config.base else {
        return Finding::new(Verdict::Good, TITLE, "this folder has no base");
    };
    let checked = base::check(base)
        .and_then(|()| base::settings(base).map(drop))
        .and_then(|()| isolation::memory_of(base, e.nest, &e.record.config, e.paths));
    match checked {
        Ok(Memory::Link | Memory::AlreadyRead) => Finding::new(
            Verdict::Good,
            TITLE,
            base::BaseContents::read(base).summary(),
        ),
        Err(error) => Finding::new(Verdict::Broken, TITLE, error.to_string()),
    }
}

fn hooked(e: &Examined) -> Finding {
    const TITLE: &str = "Typing claude here starts this one";
    let Some(terminal) = &e.terminal else {
        return Finding::new(
            Verdict::Attention,
            TITLE,
            "not in this shell; use envai run",
        );
    };
    if terminal.is_hooked() {
        return Finding::new(Verdict::Good, TITLE, "in every new terminal");
    }
    Finding::new(Verdict::Attention, TITLE, "not yet; run envai update")
}

/// Claude has no setting that shuts a parent's skills out, so the person is
/// at least told. They stop at the repository root.
fn parent_skills(e: &Examined) -> Finding {
    const TITLE: &str = "No skills from the parent folders";
    let found = parents_with_skills(e.nest.root(), &e.paths.home);
    match found.first() {
        None => Finding::new(Verdict::Good, TITLE, "none found"),
        Some(dir) => Finding::new(
            Verdict::Attention,
            TITLE,
            format!(
                "{} is read too; git init in this folder stops it",
                tilde(dir, &e.paths.home)
            ),
        ),
    }
}

fn parents_with_skills(root: &Path, home: &Path) -> Vec<PathBuf> {
    if root.join(".git").exists() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for dir in root.ancestors().skip(1).take_while(|dir| *dir != home) {
        let skills = dir.join(".claude/skills");
        if skills.is_dir() {
            found.push(skills);
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    found
}
