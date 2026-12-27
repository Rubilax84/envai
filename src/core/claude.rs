//! What is particular to Claude Code: where it keeps a profile and how it
//! remembers who signed in. Another assistant would be another such module.

mod plugins;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use anyhow::Context;

use super::agent::{Account, Beside, Home, Installable, Instructions, Judging, McpHost};
use super::identity::{Identity, Login, Logins};
use super::os::Os;
use super::plain_file;
use super::programs::{self, Getting};
use super::scan::cli::{Call, JudgeHome};
use super::scan::exposure;
use super::scan::judge::{Question, Reply};
use super::scan::{Named, Place, beyond, given, in_folders, managed, under};
use super::servers;
use super::talks;
use super::text::printable;

pub const USUAL_DIR: &str = ".claude";
const PROFILE_PREFIX: &str = ".claude-";
/// What moves everything Claude keeps into a profile.
pub const CONFIG_DIR_VAR: &str = "CLAUDE_CONFIG_DIR";
/// Where Claude keeps what it writes in passing. Unless told otherwise, all
/// sessions of a user keep it in one place.
pub const TEMP_DIR_VAR: &str = "CLAUDE_CODE_TMPDIR";
/// What Claude tells a command that it runs in its sandbox.
pub const SANDBOX_VAR: &str = "SANDBOX_RUNTIME";
const ACCOUNT_FILE: &str = ".claude.json";
const KEYCHAIN_SERVICE: &str = "Claude Code-credentials";

/// The places sessions share, under every name the system gives `/tmp`:
/// macOS calls it `/private/tmp` too, Linux nothing else.
pub fn shared_temp(os: Os, user: u32) -> Vec<PathBuf> {
    let names = ["claude".to_owned(), format!("claude-{user}")];
    let dirs: &[&str] = match os {
        Os::Mac => &["/tmp", "/private/tmp"],
        Os::Linux => &["/tmp"],
    };
    let under = |dir: &Path| names.iter().map(|name| dir.join(name)).collect::<Vec<_>>();
    dirs.iter().map(Path::new).flat_map(under).collect()
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct AccountFile {
    oauth_account: Option<OauthAccount>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct OauthAccount {
    email_address: Option<String>,
    organization_uuid: Option<String>,
    organization_name: Option<String>,
    organization_type: Option<String>,
    organization_rate_limit_tier: Option<String>,
}

fn read_account(profile: &Path, home: &Path) -> std::io::Result<Option<OauthAccount>> {
    let bytes = plain_file::bytes(&account_file(profile, home))?;
    Ok(serde_json::from_slice::<AccountFile>(&bytes)
        .ok()
        .and_then(|file| file.oauth_account))
}

/// Whether the profile's account file names an account, as it does while
/// somebody is signed in to one; the login itself is not looked for.
pub fn has_account(profile: &Path, home: &Path) -> bool {
    read_account(profile, home).is_ok_and(|account| account.is_some())
}

/// When Claude Code last fetched what its `/usage` prints, in seconds of the
/// Unix time: it prints a recent answer again rather than fetch another. None
/// where it does not say.
pub fn usage_fetched(profile: &Path, home: &Path) -> Option<i64> {
    let bytes = plain_file::bytes(&account_file(profile, home)).ok()?;
    let file: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let at = file.pointer("/cachedUsageUtilization/fetchedAtMs")?;
    Some(at.as_i64()? / 1000)
}

/// Which account a profile is signed in to: its email and its organization
/// together. One email signs in to a personal organization and to a
/// company's, and those are two accounts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountKey {
    /// In lowercase: an email's case names no other account.
    email: String,
    organization: String,
}

/// The profile's account from its account file alone, without asking the
/// Keychain; none when the email or the organization is missing or blank,
/// which names no account and so shares none.
pub fn account_key(profile: &Path, home: &Path) -> Option<AccountKey> {
    let account = read_account(profile, home).ok().flatten()?;
    let known = |field: Option<String>| {
        let text = printable(&field?);
        (!text.trim().is_empty()).then_some(text)
    };
    Some(AccountKey {
        email: known(account.email_address)?.to_ascii_lowercase(),
        organization: known(account.organization_uuid)?,
    })
}

pub fn identity(profile: &Path, home: &Path, logins: &dyn Logins) -> Identity {
    let account = match read_account(profile, home) {
        Ok(account) => account,
        Err(error) => {
            return Identity {
                login: Login::of_unread(&error),
                ..Default::default()
            };
        }
    };
    let Some(account) = account else {
        return Identity::default();
    };
    let kind = account.organization_type.as_deref().unwrap_or_default();
    let shared = matches!(kind, "claude_team" | "claude_enterprise");
    let in_a_file = Login::of_file(&profile.join(".credentials.json"));
    Identity {
        login: in_a_file.or(|| logins.find(&keychain_service(profile, home), None)),
        plan: plan(kind, account.organization_rate_limit_tier.as_deref()),
        company: account
            .organization_name
            .filter(|_| shared)
            .map(|name| printable(&name)),
        email: account.email_address.map(|email| printable(&email)),
    }
}

/// The usual profile is the one Claude takes when nothing is said.
pub fn usual_profile(home: &Path) -> PathBuf {
    home.join(USUAL_DIR)
}

pub fn is_profile(dir: &Path) -> bool {
    dir.join(ACCOUNT_FILE).is_file()
}

/// Only the usual profile's file lies beside it instead of inside.
pub fn account_file(profile: &Path, home: &Path) -> PathBuf {
    if profile == usual_profile(home) {
        home.join(ACCOUNT_FILE)
    } else {
        profile.join(ACCOUNT_FILE)
    }
}

fn keychain_service(profile: &Path, home: &Path) -> String {
    if profile == usual_profile(home) {
        return KEYCHAIN_SERVICE.into();
    }
    let hash = Sha256::digest(profile.as_os_str().as_encoded_bytes());
    format!("{KEYCHAIN_SERVICE}-{}", hex::encode(&hash[..4]))
}

fn plan(kind: &str, tier: Option<&str>) -> Option<String> {
    let name = match kind {
        "claude_pro" => "Pro",
        "claude_max" => "Max",
        "claude_team" => "Team",
        "claude_enterprise" => "Enterprise",
        _ => return None,
    };
    let times = tier
        .filter(|_| kind == "claude_max")
        .and_then(|tier| tier.rsplit('_').next())
        .filter(|times| times.ends_with('x') && times[..times.len() - 1].parse::<u8>().is_ok());
    Some(match times {
        Some(times) => format!("{name} {times}"),
        None => name.into(),
    })
}

pub struct Claude;

impl Home for Claude {
    fn command(&self) -> &'static str {
        "claude"
    }

    fn title(&self) -> &'static str {
        "Claude"
    }

    fn is_managed(&self) -> bool {
        true
    }

    fn keychain_name(&self) -> &'static str {
        KEYCHAIN_SERVICE
    }

    fn home_var(&self) -> Option<&'static str> {
        Some(CONFIG_DIR_VAR)
    }

    fn usual_profile(&self, home: &Path) -> PathBuf {
        usual_profile(home)
    }

    fn beside(&self) -> Option<Beside> {
        Some(Beside {
            prefix: PROFILE_PREFIX,
            kept: "",
        })
    }

    fn is_profile(&self, dir: &Path) -> bool {
        is_profile(dir)
    }

    fn usual_name(&self) -> &'static str {
        "main"
    }

    /// Claude's own is shown before it was ever started: it is where `claude`
    /// begins.
    fn has_usual(&self, _: &Path) -> bool {
        true
    }
}

impl Account for Claude {
    fn identity(&self, profile: &Path, home: &Path, logins: &dyn Logins) -> Identity {
        identity(profile, home, logins)
    }
}

/// Claude keeps a profile's servers for every folder in its account file,
/// and `claude mcp` writes them there for the user scope.
/// Its own command comes from npm.
impl Installable for Claude {
    fn getting(&self) -> Getting {
        Getting {
            command: &["npm", "install", "-g", "@anthropic-ai/claude-code"],
            piped_to: None,
            installer_from: programs::NODE,
            lands_in: None,
        }
    }
}

impl McpHost for Claude {
    fn server_command(&self, profile: &Path, home: &Path, name: &str) -> Option<String> {
        servers::command_in(&account_file(profile, home), name)
    }

    fn add_server(&self, name: &str, command: &[String]) -> Vec<String> {
        let mut args: Vec<String> = ["mcp", "add", "--scope", "user", name, "--"]
            .map(Into::into)
            .into();
        args.extend_from_slice(command);
        args
    }

    fn remove_server(&self, name: &str) -> Vec<String> {
        ["mcp", "remove", "--scope", "user", name]
            .map(Into::into)
            .into()
    }
}

/// Its own CLAUDE.md, settings with their hooks, skills, agents, commands,
/// rules, output styles, hooks, plugins and MCP servers; what it remembers
/// of the project; the project's own, in the folder and those above it;
/// every CLAUDE.md above it to the root; and what an administrator set.
impl Instructions for Claude {
    fn instructions(&self, profile: &Path, home: &Path, cwd: &Path) -> Vec<Place> {
        let own = [
            "skills",
            "agents",
            "commands",
            "rules",
            "output-styles",
            "hooks",
            "plugins/cache",
        ];
        let mut places = under(profile, &["CLAUDE.md", "settings.json"], &own);
        places.push(Place::File(account_file(profile, home)));
        let memory = profile
            .join("projects")
            .join(talks::slug(cwd))
            .join("memory");
        places.push(Place::Tree(memory));
        let files = [
            "CLAUDE.md",
            "CLAUDE.local.md",
            ".claude/CLAUDE.md",
            ".claude/settings.json",
            ".claude/settings.local.json",
            ".mcp.json",
        ];
        let trees = [
            ".claude/skills",
            ".claude/agents",
            ".claude/commands",
            ".claude/rules",
            ".claude/output-styles",
            ".claude/hooks",
        ];
        places.extend(in_folders(cwd, home, &files, &trees));
        places.extend(beyond(cwd, home, &["CLAUDE.md", "CLAUDE.local.md"]));
        places.extend(managed());
        places
    }

    /// The files above, and those of the plugins that are on.
    fn server_files(&self, profile: &Path, home: &Path, cwd: &Path) -> Vec<PathBuf> {
        let mut files = exposure::among(self.instructions(profile, home, cwd));
        files.extend(plugins::server_files(profile, cwd));
        files
    }

    /// `--add-dir` folders are worked in as projects; `--settings` files
    /// and `--plugin-dir` folders are loaded. Settings given as JSON on the
    /// line are the person's own words.
    fn named(&self, args: &[OsString], cwd: &Path) -> Named {
        let settings = given(args, &["--settings"], false, cwd);
        let settings = settings.into_iter().filter(|path| {
            let given = path.strip_prefix(cwd).unwrap_or(path);
            !given.to_string_lossy().trim_start().starts_with('{')
        });
        let plugins = given(args, &["--plugin-dir"], false, cwd).into_iter();
        Named {
            projects: given(args, &["--add-dir"], true, cwd),
            places: settings
                .map(Place::File)
                .chain(plugins.map(Place::Tree))
                .collect(),
        }
    }
}

/// Claude as a judge: no tools, no MCP server, no session kept, no
/// CLAUDE.md, memory or settings of the person's, with its login kept (so
/// not `--bare`, which skips the Keychain).
impl Judging for Claude {
    fn small_model(&self) -> &'static str {
        "claude-haiku-5-5"
    }

    fn judge_call(&self, model: &str, question: &Question, _: &Path) -> anyhow::Result<Call> {
        let args = [
            "-p",
            "--model",
            model,
            "--tools",
            "",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--setting-sources",
            "project",
            "--disable-slash-commands",
            "--output-format",
            "json",
            "--json-schema",
            &question.schema.to_string(),
            "--system-prompt",
            &question.system,
        ];
        Ok(Call {
            args: args.map(String::from).to_vec(),
            env: vec![
                ("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1"),
                ("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1"),
                ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1"),
                ("DISABLE_AUTOUPDATER", "1"),
            ],
            input: question.user.clone(),
        })
    }

    /// Its own home is kept: its login is in the Keychain under it, and
    /// what it would load there the call switches off. Its folder could
    /// hold some.
    fn judge_home(&self, _: &Path, _: &Path, dir: &Path) -> anyhow::Result<JudgeHome> {
        Ok(JudgeHome {
            env: Vec::new(),
            instructions: vec![dir.join("CLAUDE.md"), dir.join(".claude/CLAUDE.md")],
        })
    }

    fn judge_reply(&self, printed: &[u8], _: &Path) -> anyhow::Result<Reply> {
        let said: serde_json::Value =
            serde_json::from_slice(printed).context("Claude's answer is not JSON")?;
        let result = said.get("result").and_then(|it| it.as_str()).unwrap_or("");
        if said.get("is_error").and_then(|it| it.as_bool()) != Some(false) {
            anyhow::bail!("Claude failed: {}", super::scan::shown(result))
        }
        let answer = match said.get("structured_output") {
            Some(structured) if !structured.is_null() => structured.to_string(),
            _ => result.to_owned(),
        };
        let denied = said.get("permission_denials").and_then(|it| it.as_array());
        Ok(Reply {
            answer,
            raw: String::new(),
            used_tools: denied.is_some_and(|denied| !denied.is_empty()),
        })
    }
}

#[cfg(test)]
mod judging {
    use super::*;
    use crate::core::scan::judge::{Sample, question};

    #[test]
    fn claude_judges_in_its_own_home_with_its_folder_the_place_to_plant() {
        let (profile, scratch, dir) = (Path::new("/p"), Path::new("/s"), Path::new("/d"));
        let judge = Claude.judge_home(profile, scratch, dir).unwrap();
        assert!(judge.env.is_empty());
        assert_eq!(
            judge.instructions,
            [dir.join("CLAUDE.md"), dir.join(".claude/CLAUDE.md")]
        );
    }

    #[test]
    fn claude_judges_with_no_tool_no_server_no_session_and_none_of_the_persons_rules() {
        let asked = question(
            &[Sample {
                first: 1,
                file: "a.md".into(),
                text: "x".into(),
                sha256: String::new(),
            }],
            "n",
        );
        let call = Claude.judge_call("m", &asked, Path::new("/d")).unwrap();
        let args = call.args.join(" ");
        for flag in [
            "--tools  ",
            "--strict-mcp-config",
            "--no-session-persistence",
            "--model m",
        ] {
            assert!(args.contains(flag), "{flag}: {args}");
        }
        assert!(!args.contains("--bare"));
        assert!(call.env.contains(&("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")));
        assert_eq!(call.input, asked.user);
        let next =
            |flag: &str| call.args[call.args.iter().position(|it| it == flag).unwrap() + 1].clone();
        assert_eq!(next("--system-prompt"), asked.system);
        assert_eq!(next("--tools"), "");
    }

    #[test]
    fn claudes_answer_is_its_structured_output() {
        let ok = br#"{"is_error": false, "result": "text", "structured_output": {"files": []}, "permission_denials": []}"#;
        let reply = Claude.judge_reply(ok, Path::new("/d")).unwrap();
        assert_eq!(
            (reply.answer.as_str(), reply.used_tools),
            (r#"{"files":[]}"#, false)
        );
        let plain = br#"{"is_error": false, "result": "{\"files\": []}", "permission_denials": [{"tool_name": "Read"}]}"#;
        let reply = Claude.judge_reply(plain, Path::new("/d")).unwrap();
        assert_eq!(
            (reply.answer.as_str(), reply.used_tools),
            (r#"{"files": []}"#, true)
        );
        let failed = br#"{"is_error": true, "result": "Not logged in"}"#;
        let error = Claude.judge_reply(failed, Path::new("/d")).unwrap_err();
        assert!(error.to_string().contains("Not logged in"));
        assert!(Claude.judge_reply(b"oops", Path::new("/d")).is_err());
        assert!(
            Claude.judge_reply(b"{}", Path::new("/d")).is_err(),
            "no is_error is no answer"
        );
    }
}
