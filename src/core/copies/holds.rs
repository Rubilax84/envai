//! What each agent is started with to keep it in a working copy, as far as
//! the agent itself can be kept.

use std::ffi::OsString;
use std::path::Path;

use serde_json::json;

use crate::core::agent::AgentKind;
use crate::core::confine::{around_a_copy, lies_apart};
use crate::core::isolation::merge;

/// Where an agent works, and what it is kept from.
pub struct Bounds<'a> {
    /// The copy, which it may change.
    pub copy: &'a Path,
    /// The project the copy was made from.
    pub project: &'a Path,
}

/// Keeps one agent in a copy.
pub trait Keeper: Sync {
    /// What goes before the person's own arguments.
    fn args(&self, bounds: &Bounds) -> Vec<String>;
    /// Arguments that would put the above aside.
    fn loosening(&self) -> &'static [&'static str];
    /// What holds, for the person to know.
    fn holds(&self, bounds: &Bounds) -> &'static str;
    /// Why the project cannot be put out of its reach, for one of which that
    /// is so whatever is set.
    fn unsealable(&self) -> Option<&'static str>;
}

pub fn of(kind: AgentKind) -> &'static dyn Keeper {
    match kind {
        AgentKind::Claude => &ClaudeKeeper,
        AgentKind::Codex => &CodexKeeper,
        AgentKind::Antigravity => &AntigravityKeeper,
    }
}

/// The argument among `args` that would let the agent out, if one does:
/// `--flag`, `--flag=value`, and of a short one `-fvalue`. What follows
/// `--` is a prompt.
pub fn loosened(keeper: &dyn Keeper, args: &[OsString]) -> Option<String> {
    let said = args.iter().map(|arg| arg.to_string_lossy());
    let mut said = said.take_while(|arg| arg != "--");
    let lets_out = |arg: &str| {
        keeper.loosening().iter().any(|flag| {
            arg.strip_prefix(flag).is_some_and(|rest| {
                let short = !flag.starts_with("--");
                rest.is_empty() || rest.starts_with('=') || short
            })
        })
    };
    said.find(|arg| lets_out(arg)).map(|arg| arg.into_owned())
}

struct ClaudeKeeper;
struct CodexKeeper;
struct AntigravityKeeper;

impl Keeper for ClaudeKeeper {
    fn args(&self, bounds: &Bounds) -> Vec<String> {
        let mut settings = json!({
            "permissions": {
                "blockReadsOutsideWorkingDirectories": true,
                "blockWritesOutsideWorkingDirectories": true,
            },
            "sandbox": {
                "enabled": true,
                "failIfUnavailable": true,
                "allowUnsandboxedCommands": false,
            },
        });
        merge(&mut settings, around_a_copy(bounds.copy, bounds.project));
        vec!["--settings".into(), settings.to_string()]
    }

    fn loosening(&self) -> &'static [&'static str] {
        &["--settings", "--add-dir"]
    }

    fn holds(&self, bounds: &Bounds) -> &'static str {
        match lies_apart(bounds.copy, bounds.project) {
            true => {
                "Claude changes files only in the copy and cannot read your project; its MCP \
                 servers and hooks are not held."
            }
            false => {
                "the copy lies in your project, so envai cannot promise to keep Claude out of \
                 it: a folder that base, allow-read or allow-edit gives may open it. Its \
                 commands may not work in the copy; its MCP servers and hooks are not held."
            }
        }
    }

    fn unsealable(&self) -> Option<&'static str> {
        None
    }
}

/// The permissions Codex is given in a copy, by name.
const PERMISSIONS: &str = "envai-copy";

impl Keeper for CodexKeeper {
    fn args(&self, bounds: &Bounds) -> Vec<String> {
        let key = |path: &Path| serde_json::to_string(&path.to_string_lossy()).unwrap_or_default();
        let (copy, project) = (key(bounds.copy), key(bounds.project));
        // As settings, not as `--sandbox`: that flag would put aside the
        // permissions, and a Codex that does not know them is still kept by
        // the sandbox's usual ones.
        let settings = [
            r#"sandbox_mode="workspace-write""#.to_owned(),
            format!("sandbox_workspace_write.writable_roots=[{copy}]"),
            format!(r#"default_permissions="{PERMISSIONS}""#),
            format!(
                r#"permissions.{PERMISSIONS}.filesystem={{":root"="read",{project}="deny",{copy}="write",":tmpdir"="write"}}"#
            ),
        ];
        let each = settings.into_iter();
        each.flat_map(|setting| ["-c".into(), setting]).collect()
    }

    fn loosening(&self) -> &'static [&'static str] {
        &[
            "-c",
            "--config",
            "-s",
            "--sandbox",
            "-C",
            "--cd",
            "-p",
            "--profile",
            "--add-dir",
            "--yolo",
            "--full-auto",
            "--dangerously-bypass-approvals-and-sandbox",
            // These work somewhere else than in the copy.
            "--remote",
            "--cloud",
            "--worktree",
        ]
    }

    fn holds(&self, _bounds: &Bounds) -> &'static str {
        "Codex changes files only in the copy and cannot read your project; what you approve \
         outside its sandbox, its MCP servers and hooks are not held."
    }

    fn unsealable(&self) -> Option<&'static str> {
        Some(
            "envai cannot wall Codex yet: what you approve outside its sandbox, its MCP servers \
             and hooks can reach your project",
        )
    }
}

impl Keeper for AntigravityKeeper {
    fn args(&self, _bounds: &Bounds) -> Vec<String> {
        vec!["--sandbox".into()]
    }

    fn loosening(&self) -> &'static [&'static str] {
        &["--add-dir", "--dangerously-skip-permissions", "--sandbox"]
    }

    fn holds(&self, _bounds: &Bounds) -> &'static str {
        "Antigravity starts in the copy, but envai cannot keep it there: it can still reach \
         your project by its path."
    }

    fn unsealable(&self) -> Option<&'static str> {
        Some("envai cannot wall Antigravity yet: its file tools can reach your project by its path")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart() -> Bounds<'static> {
        Bounds {
            copy: Path::new("/c/app"),
            project: Path::new("/h/my \"app\""),
        }
    }

    fn args(kind: AgentKind) -> Vec<String> {
        of(kind).args(&apart())
    }

    fn loose(kind: AgentKind, args: &[&str]) -> Option<String> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        loosened(of(kind), &args)
    }

    #[test]
    fn claude_is_kept_in_the_copy_and_out_of_the_project() {
        let args = args(AgentKind::Claude);
        assert_eq!(args[0], "--settings");
        let said: serde_json::Value = serde_json::from_str(&args[1]).unwrap();
        let all = json!({
            "permissions": {
                "blockReadsOutsideWorkingDirectories": true,
                "blockWritesOutsideWorkingDirectories": true,
                "additionalDirectories": ["/c/app"],
                "deny": ["Read(//h/my \"app\"/**)", "Edit(//h/my \"app\"/**)"],
            },
            "sandbox": {
                "enabled": true,
                "failIfUnavailable": true,
                "allowUnsandboxedCommands": false,
                "filesystem": {
                    "allowWrite": ["/c/app"],
                    "denyWrite": ["/h/my \"app\""],
                    "denyRead": ["/h/my \"app\""],
                },
            },
        });
        assert_eq!(said, all);
    }

    #[test]
    fn a_copy_in_its_own_project_is_not_shut_by_a_rule_nor_promised_to_be_apart() {
        let nested = Bounds {
            copy: Path::new("/h/.local/copies/app"),
            project: Path::new("/h/.local"),
        };
        let claude = of(AgentKind::Claude);
        let said: serde_json::Value = serde_json::from_str(&claude.args(&nested)[1]).unwrap();
        assert_eq!(said["permissions"]["deny"], json!([]));
        assert_eq!(
            said["sandbox"]["filesystem"]["denyRead"],
            json!(["/h/.local"])
        );
        let told = claude.holds(&nested);
        assert!(told.contains("cannot promise"), "{told}");
        assert!(!told.contains("cannot read your project"), "{told}");
        assert!(claude.holds(&apart()).contains("cannot read your project"));
        // A project beside it whose name begins the same is another.
        let beside = Bounds {
            copy: Path::new("/h/app-copy"),
            project: Path::new("/h/app"),
        };
        assert!(claude.holds(&beside).contains("cannot read your project"));
    }

    #[test]
    fn codex_writes_in_the_copy_and_reads_nothing_of_the_project() {
        let args = args(AgentKind::Codex);
        let files = r#"permissions.envai-copy.filesystem={":root"="read","/h/my \"app\""="deny","/c/app"="write",":tmpdir"="write"}"#;
        for setting in [
            r#"sandbox_mode="workspace-write""#,
            r#"sandbox_workspace_write.writable_roots=["/c/app"]"#,
            r#"default_permissions="envai-copy""#,
            files,
        ] {
            let at = args.iter().position(|arg| arg == setting).expect(setting);
            assert_eq!(args[at - 1], "-c");
        }
    }

    #[test]
    fn antigravity_has_its_own_sandbox_and_is_not_said_to_be_held() {
        assert_eq!(args(AgentKind::Antigravity), ["--sandbox"]);
        assert!(
            of(AgentKind::Antigravity)
                .holds(&apart())
                .contains("cannot keep it")
        );
    }

    #[test]
    fn only_claude_can_be_put_out_of_the_projects_reach() {
        assert_eq!(of(AgentKind::Claude).unsealable(), None);
        for other in [AgentKind::Codex, AgentKind::Antigravity] {
            let why = of(other).unsealable().unwrap();
            assert!(why.contains(other.agent().title()), "{why}");
        }
    }

    #[test]
    fn what_would_let_an_agent_out_is_found_and_a_prompt_is_not() {
        let claude = AgentKind::Claude;
        let codex = AgentKind::Codex;
        assert_eq!(loose(claude, &["-p", "hi"]), None);
        assert_eq!(loose(claude, &["--settings={}"]).unwrap(), "--settings={}");
        assert_eq!(loose(claude, &["--add-dir", "/"]).unwrap(), "--add-dir");
        assert_eq!(loose(claude, &["--settings-x"]), None);
        assert_eq!(loose(claude, &["--", "--settings"]), None);
        assert_eq!(loose(codex, &["exec", "-cx=1"]).unwrap(), "-cx=1");
        assert_eq!(loose(codex, &["--yolo"]).unwrap(), "--yolo");
        assert_eq!(loose(codex, &["--model", "x"]), None);
        for elsewhere in ["--remote", "--remote=unix:/s", "--cloud", "--worktree"] {
            assert_eq!(loose(codex, &["exec", elsewhere]).unwrap(), elsewhere);
            assert_eq!(loose(codex, &["--", elsewhere]), None);
        }
        assert_eq!(loose(codex, &["--remotely"]), None);
        assert_eq!(loose(codex, &["--color", "x"]), None);
    }
}
