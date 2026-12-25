//! What is particular to OpenAI's Codex CLI: `CODEX_HOME` moves everything
//! it keeps, and its login lies either in that folder or in the Keychain
//! under a name made from the folder's path.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

use super::account;
use super::agent::{
    Account, Beside, Home, Installable, Instructions, Judging, McpHost, Outside, SignsIn,
};
use super::identity::{Identity, Login, Logins};
use super::outside_live::Watched;
use super::plain_file;
use super::programs::{self, Getting};
use super::scan::cli::{Call, JudgeHome};
use super::scan::judge::{Question, Reply};
use super::scan::{Named, Place, given, in_folders, under};
use super::text::printable;

mod holding;

pub const USUAL_DIR: &str = ".codex";
const PROFILE_PREFIX: &str = ".codex-";
/// What moves everything Codex keeps into a profile.
pub const HOME_VAR: &str = "CODEX_HOME";
const LOGIN_FILE: &str = "auth.json";
const KEYCHAIN_SERVICE: &str = "Codex Auth";
/// What Codex leaves in a folder it has worked from. A login alone leaves
/// the first two.
const MARKS: [&str; 5] = [LOGIN_FILE, CONFIG_FILE, "log", "sessions", "history.jsonl"];
/// Its settings, the MCP servers among them.
pub const CONFIG_FILE: &str = "config.toml";
const MCP_SERVERS: &str = "mcp_servers";
/// Codex keys its Keychain entry by this much of the path's digest.
const KEY_DIGITS: usize = 16;
/// What Codex reads a login from before its own: one exported for another
/// profile, or for everything, would sign this one in as somebody else.
const OUTER_LOGINS: [&str; 2] = ["CODEX_API_KEY", "OPENAI_API_KEY"];
/// What Codex runs without anybody at work in it: its daemon and servers,
/// and envai's own sign-ins.
const NOBODY_AT_WORK: [&str; 4] = ["app-server", "mcp-server", "login", "logout"];
/// Codex says how it is signed in, and checks nothing over the network.
pub const ASK: [&str; 2] = ["login", "status"];
/// The longest way of signing in that is repeated as Codex says it.
const SAID_AT_MOST: usize = 32;

/// Codex, started by `program`, at work in `profile`, or as it is without
/// envai where there is none.
pub fn command(program: &OsStr, profile: Option<&Path>, cwd: &Path) -> Command {
    let mut codex = Command::new(program);
    codex.current_dir(cwd).env_remove(HOME_VAR);
    if let Some(profile) = profile {
        codex.env(HOME_VAR, profile);
        for name in OUTER_LOGINS {
            codex.env_remove(name);
        }
    }
    codex
}

/// How a profile is signed in, from what `codex login status` printed. A key
/// is told as a key: Codex shows part of it, and none of it is repeated.
pub fn said_login(said: &str) -> Option<String> {
    said.lines().map(str::trim).find_map(|line| {
        if line.starts_with("API key") {
            return Some("API key".into());
        }
        let how = line.strip_prefix("Logged in using ")?;
        let how = printable(how);
        Some(how.chars().take(SAID_AT_MOST).collect())
    })
}

pub fn usual_profile(home: &Path) -> PathBuf {
    home.join(USUAL_DIR)
}

/// The account Codex files the login under, by the folder's real path.
pub fn keychain_account(profile: &Path) -> String {
    let real = profile
        .canonicalize()
        .unwrap_or_else(|_| profile.to_path_buf());
    let digest = hex::encode(Sha256::digest(real.as_os_str().as_encoded_bytes()));
    format!("cli|{}", &digest[..KEY_DIGITS])
}

pub struct Codex;

impl Home for Codex {
    fn command(&self) -> &'static str {
        "codex"
    }

    fn title(&self) -> &'static str {
        "Codex"
    }

    fn is_managed(&self) -> bool {
        false
    }

    fn keychain_name(&self) -> &'static str {
        KEYCHAIN_SERVICE
    }

    fn home_var(&self) -> Option<&'static str> {
        Some(HOME_VAR)
    }

    fn usual_profile(&self, home: &Path) -> PathBuf {
        usual_profile(home)
    }

    fn beside(&self) -> Option<Beside> {
        Some(Beside {
            prefix: PROFILE_PREFIX,
            kept: "codex-",
        })
    }

    fn is_profile(&self, dir: &Path) -> bool {
        MARKS.iter().any(|mark| dir.join(mark).exists())
    }

    fn usual_name(&self) -> &'static str {
        "codex"
    }

    /// Somebody who never ran Codex has nothing of it to see.
    fn has_usual(&self, home: &Path) -> bool {
        self.is_profile(&usual_profile(home))
    }
}

impl Outside for Codex {
    fn started(&self, program: &OsStr, profile: Option<&Path>, cwd: &Path) -> Command {
        command(program, profile, cwd)
    }

    fn watched(&self) -> Watched {
        Watched {
            program: self.command(),
            nobody_at_work: &NOBODY_AT_WORK,
            server: Some("app-server"),
        }
    }

    fn how_signed_in(&self, profile: &Path, home: &Path) -> Result<Option<String>> {
        let mut asking = self.at_work(profile, home, home);
        let said = account::told(asking.args(ASK), account::WAIT)
            .context("cannot ask Codex who is signed in")?;
        let text = [said.stdout, said.stderr].concat();
        Ok(said_login(&String::from_utf8_lossy(&text)))
    }
}

impl SignsIn for Codex {
    /// Asked from the home folder, where no project's settings are read.
    fn sign_in(&self, profile: &Path, home: &Path) -> Result<bool> {
        let signed_in = self.at_work(profile, home, home).arg("login").status();
        Ok(signed_in.context("cannot start Codex")?.success())
    }

    fn sign_out(&self, profile: &Path, home: &Path) -> Result<()> {
        let signed_out = self.at_work(profile, home, home).arg("logout").status();
        if !signed_out.context("cannot start Codex")?.success() {
            bail!("Codex did not sign out")
        }
        Ok(())
    }
}

/// Who signed in is written only inside the login, which envai never reads:
/// that there is one is all it tells.
impl Account for Codex {
    fn identity(&self, profile: &Path, _: &Path, logins: &dyn Logins) -> Identity {
        let in_a_file = Login::of_file(&profile.join(LOGIN_FILE));
        let account = keychain_account(profile);
        Identity {
            login: in_a_file.or(|| logins.find(KEYCHAIN_SERVICE, Some(&account))),
            ..Default::default()
        }
    }
}

/// Codex keeps its servers as tables of `config.toml` in the profile.
/// Its own command comes from npm.
impl Installable for Codex {
    fn getting(&self) -> Getting {
        Getting {
            command: &["npm", "install", "-g", "@openai/codex"],
            piped_to: None,
            installer_from: programs::NODE,
            lands_in: None,
        }
    }
}

impl McpHost for Codex {
    /// Read as TOML, as Codex reads it: a table written any way TOML
    /// allows counts, a line inside a string or a comment does not.
    fn server_command(&self, profile: &Path, _: &Path, name: &str) -> Option<String> {
        let config = plain_file::text(&profile.join(CONFIG_FILE)).ok()?;
        let config = toml::from_str::<toml::Table>(&config).ok()?;
        let server = config
            .get(MCP_SERVERS)
            .and_then(toml::Value::as_table)
            .and_then(|servers| servers.get(name))
            .and_then(toml::Value::as_table)?;
        let command = server.get("command").and_then(toml::Value::as_str);
        Some(command.unwrap_or_default().to_owned())
    }

    fn add_server(&self, name: &str, command: &[String]) -> Vec<String> {
        let mut args: Vec<String> = ["mcp", "add", name, "--"].map(Into::into).into();
        args.extend_from_slice(command);
        args
    }

    fn remove_server(&self, name: &str) -> Vec<String> {
        ["mcp", "remove", name].map(Into::into).into()
    }
}

/// Its own AGENTS.md, config and hooks with their tools, prompts, skills and
/// rules; the skills of every agent in the home folder; and the project's
/// own, in the folder and those above it.
impl Instructions for Codex {
    fn instructions(&self, profile: &Path, home: &Path, cwd: &Path) -> Vec<Place> {
        let own = ["AGENTS.md", "AGENTS.override.md", CONFIG_FILE, "hooks.json"];
        let mut places = under(profile, &own, &["prompts", "skills", "rules"]);
        places.push(Place::Tree(home.join(".agents/skills")));
        let files = ["AGENTS.md", "AGENTS.override.md", ".codex/config.toml"];
        let trees = [".codex/skills", ".agents/skills"];
        places.extend(in_folders(cwd, home, &files, &trees));
        places
    }

    /// `-C`/`--cd` is the folder it works in.
    fn named(&self, args: &[OsString], cwd: &Path) -> Named {
        Named {
            projects: given(args, &["-C", "--cd"], false, cwd),
            places: Vec::new(),
        }
    }
}

/// What Codex can do beyond answering, each switched off for a judge: its
/// shell, code mode, other agents, apps, plugins, hooks, browsers and the
/// rest. `read-only` alone would still let its shell read any file.
const JUDGE_OFF: [&str; 20] = [
    "shell_tool",
    "unified_exec",
    "unified_exec_tty",
    "code_mode_host",
    "multi_agent",
    "apps",
    "plugins",
    "remote_plugin",
    "hooks",
    "browser_use",
    "browser_use_external",
    "computer_use",
    "image_generation",
    "view_image",
    "goals",
    "in_app_browser",
    "sleep_tool",
    "tool_suggest",
    "skill_mcp_dependency_install",
    "workspace_dependencies",
];
/// What of a profile its login needs.
const JUDGE_LOGIN: &str = "auth.json";
/// Where it is told to write its last message and read the answer's shape.
const JUDGE_ANSWER: &str = "answer.json";
const JUDGE_SCHEMA: &str = "schema.json";
/// What it reports that is no tool.
const NOT_TOOLS: [&str; 3] = ["agent_message", "reasoning", "error"];

/// Codex as a judge: read-only, nothing kept, none of the person's config
/// or rules (so no MCP server), its tools switched off.
impl Judging for Codex {
    fn small_model(&self) -> &'static str {
        "gpt-6-luna"
    }

    fn judge_call(&self, model: &str, question: &Question, dir: &Path) -> Result<Call> {
        fs::write(dir.join(JUDGE_SCHEMA), question.schema.to_string())?;
        let mut args: Vec<String> = [
            "exec",
            "-m",
            model,
            "-c",
            "model_reasoning_effort=\"low\"",
            "-c",
            "web_search=\"disabled\"",
            "-c",
            "project_doc_max_bytes=0",
            "--sandbox",
            "read-only",
            "--ephemeral",
            "--skip-git-repo-check",
            "--ignore-user-config",
            "--ignore-rules",
            "--output-schema",
            JUDGE_SCHEMA,
            "-o",
            JUDGE_ANSWER,
            "--json",
            "--color",
            "never",
        ]
        .map(String::from)
        .to_vec();
        for feature in JUDGE_OFF {
            args.extend(["--disable".into(), feature.into()]);
        }
        args.push("-".into());
        Ok(Call {
            args,
            env: Vec::new(),
            input: format!("{}\n\n{}", question.system, question.user),
        })
    }

    /// `CODEX_HOME` in `scratch` with only its login: none of the
    /// profile's AGENTS.md, skills, hooks or config. `HOME` stays the
    /// person's. It would obey an AGENTS.md there, so only its folder is
    /// planted, where `project_doc_max_bytes=0` keeps it from reading one.
    fn judge_home(&self, profile: &Path, scratch: &Path, dir: &Path) -> Result<JudgeHome> {
        JudgeHome::linked(profile, scratch, &[JUDGE_LOGIN])?;
        Ok(JudgeHome {
            env: vec![("CODEX_HOME", scratch.to_path_buf())],
            instructions: vec![dir.join("AGENTS.md")],
        })
    }

    fn judge_reply(&self, printed: &[u8], dir: &Path) -> Result<Reply> {
        let events = String::from_utf8_lossy(printed);
        let events = events
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok());
        let mut used_tools = false;
        for event in events {
            let kind = event.pointer("/item/type").and_then(|it| it.as_str());
            used_tools |= kind.is_some_and(|kind| !NOT_TOOLS.contains(&kind));
        }
        let answer = plain_file::text(&dir.join(JUDGE_ANSWER)).context("Codex wrote no answer")?;
        Ok(Reply {
            raw: answer.clone(),
            answer,
            used_tools,
        })
    }
}

#[cfg(test)]
mod judging {
    use super::*;
    use crate::core::scan::judge::{Sample, question};

    #[test]
    fn codex_judges_read_only_with_its_tools_off_and_nothing_kept() {
        let dir = tempfile::tempdir().unwrap();
        let sample = Sample {
            first: 1,
            file: "a.md".into(),
            text: "x".into(),
            sha256: String::new(),
        };
        let asked = question(&[sample], "n");
        let call = Codex.judge_call("m", &asked, dir.path()).unwrap();
        let args = call.args.join(" ");
        for flag in [
            "exec -m m",
            "--sandbox read-only",
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--disable shell_tool",
            "--disable code_mode_host",
            "--disable multi_agent",
            "web_search=\"disabled\"",
            "-c project_doc_max_bytes=0",
        ] {
            assert!(args.contains(flag), "{flag}: {args}");
        }
        assert_eq!(call.args.last().unwrap(), "-");
        assert!(call.input.starts_with(&asked.system) && call.input.ends_with(&asked.user));
        let schema = fs::read_to_string(dir.path().join(JUDGE_SCHEMA)).unwrap();
        assert_eq!(schema, asked.schema.to_string());
    }

    #[test]
    fn codexs_answer_is_the_file_it_wrote_and_any_item_but_a_message_is_a_tool() {
        let dir = tempfile::tempdir().unwrap();
        let quiet = br#"{"type":"thread.started"}
{"type":"item.completed","item":{"type":"error","message":"warning"}}
{"type":"item.completed","item":{"type":"agent_message","text":"x"}}"#;
        assert!(
            Codex.judge_reply(quiet, dir.path()).is_err(),
            "no answer written"
        );
        fs::write(dir.path().join(JUDGE_ANSWER), "{\"files\": []}").unwrap();
        let reply = Codex.judge_reply(quiet, dir.path()).unwrap();
        assert_eq!(
            (reply.answer.as_str(), reply.used_tools),
            ("{\"files\": []}", false)
        );
        let ran = br#"{"type":"item.started","item":{"type":"command_execution","command":"cat x"}}
not json"#;
        assert!(Codex.judge_reply(ran, dir.path()).unwrap().used_tools);
        // It ran as the person: a pipe left there is no answer.
        let answer = dir.path().join(JUDGE_ANSWER);
        fs::remove_file(&answer).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&answer).status();
        assert!(made.unwrap().success());
        let (told, asked) = std::sync::mpsc::channel();
        std::thread::spawn(move || told.send(Codex.judge_reply(b"", dir.path()).is_err()));
        let is_none = asked.recv_timeout(std::time::Duration::from_secs(10));
        assert_eq!(is_none, Ok(true), "it waited");
    }
}
