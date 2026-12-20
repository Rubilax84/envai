//! What is particular to Google's Antigravity CLI, `agy`: it keeps everything
//! in `~/.gemini/antigravity-cli`, which no variable moves, the MCP servers of
//! every folder in `~/.gemini/config/mcp_config.json`, and its Google login
//! once for the whole Mac: a file of that folder since 1.5, one Keychain entry
//! before. So it has its usual profile alone: a second would share the first
//! one's login.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;

use super::agent::{Account, Beside, Home, Installable, Instructions, Judging, McpHost, Outside};
use super::holding::{Held, Holding};
use super::identity::{self, Identity, Logins, SystemLogins};
use super::outside_live::Watched;
use super::programs::Getting;
use super::scan::cli::{Call, JudgeHome};
use super::scan::judge::{Question, Reply};
use super::scan::{Place, in_folders, under};
use super::servers;

pub const COMMAND: &str = "agy";
const USUAL_DIR: &str = ".gemini/antigravity-cli";
/// The MCP servers of every folder, which Antigravity's other tools read too.
pub const MCP_CONFIG: &str = ".gemini/config/mcp_config.json";
/// The rules it gives every conversation, whatever the folder.
pub const GLOBAL_RULES: &str = ".gemini/GEMINI.md";
/// The skills it gives every conversation, whatever the folder.
pub const GLOBAL_SKILLS: &str = ".gemini/config/skills";
/// The file its Google login lies in since 1.5, in its usual profile.
pub const TOKEN_FILE: &str = "antigravity-oauth-token";
/// The Keychain entry it lay in before.
pub const KEYCHAIN_SERVICE: &str = "gemini";
pub const KEYCHAIN_ACCOUNT: &str = "antigravity";
/// What Antigravity leaves in a folder it has worked from.
const MARKS: [&str; 4] = [
    "settings.json",
    "installation_id",
    "history.jsonl",
    "conversations",
];
const BY_GOOGLE: &str = "Google account";
/// What envai starts `agy` with to ask of its limits, so that it keeps no log.
pub const NO_LOG: &str = "--log-file=/dev/null";
/// What `agy` is asked to do with nobody at work in it: its servers and
/// daemon, commands that end as soon as they have answered, and envai's own
/// question of its limits.
const NOBODY_AT_WORK: [&str; 16] = [
    NO_LOG,
    "acp",
    "agent",
    "agents",
    "changelog",
    "conversations",
    "help",
    "install",
    "mcp",
    "mic-serve",
    "models",
    "plugin",
    "plugins",
    "remote-control",
    "update",
    "usage",
];
/// Its own installer, fetched from Google, which puts `agy` in `~/.local/bin`.
pub const GETTING: Getting = Getting {
    command: &["curl", "-fsSL", "https://antigravity.google/cli/install.sh"],
    piped_to: Some("bash"),
    installer_from: "https://curl.se",
    lands_in: Some(".local/bin"),
};

pub fn usual_profile(home: &Path) -> PathBuf {
    home.join(USUAL_DIR)
}

/// Whether the login of 1.5 and later lies in `profile`.
pub fn has_token(profile: &Path) -> bool {
    std::fs::metadata(profile.join(TOKEN_FILE)).is_ok_and(|kept| kept.is_file() && kept.len() > 0)
}

/// Whether it holds a login; the login itself is never read. A token file
/// with something in it is one; without it, the Keychain entry of the
/// versions before 1.5 is asked.
fn login(home: &Path, logins: &dyn Logins) -> identity::Login {
    if has_token(&usual_profile(home)) {
        return identity::Login::Held;
    }
    logins.find(KEYCHAIN_SERVICE, Some(KEYCHAIN_ACCOUNT))
}

/// How it is signed in, where it is: only with a Google account is it kept.
pub fn signed_in_with(login: identity::Login) -> Option<String> {
    (login == identity::Login::Held).then(|| BY_GOOGLE.into())
}

pub struct Antigravity;

impl Home for Antigravity {
    fn command(&self) -> &'static str {
        COMMAND
    }

    fn title(&self) -> &'static str {
        "Antigravity"
    }

    fn is_managed(&self) -> bool {
        false
    }

    fn keychain_name(&self) -> &'static str {
        KEYCHAIN_SERVICE
    }

    fn home_var(&self) -> Option<&'static str> {
        None
    }

    fn usual_profile(&self, home: &Path) -> PathBuf {
        usual_profile(home)
    }

    fn beside(&self) -> Option<Beside> {
        None
    }

    fn is_profile(&self, dir: &Path) -> bool {
        MARKS.iter().any(|mark| dir.join(mark).exists())
    }

    fn usual_name(&self) -> &'static str {
        "antigravity"
    }

    /// Somebody who never ran Antigravity has nothing of it to see.
    fn has_usual(&self, home: &Path) -> bool {
        self.is_profile(&usual_profile(home))
    }
}

impl Outside for Antigravity {
    /// There is no profile but the usual one to start it in.
    fn started(&self, program: &OsStr, _: Option<&Path>, cwd: &Path) -> Command {
        let mut agy = Command::new(program);
        agy.current_dir(cwd);
        agy
    }

    fn watched(&self) -> Watched {
        Watched {
            program: COMMAND,
            nobody_at_work: &NOBODY_AT_WORK,
            server: None,
        }
    }

    fn how_signed_in(&self, _: &Path, home: &Path) -> Result<Option<String>> {
        Ok(signed_in_with(login(home, &SystemLogins::here(home))))
    }
}

/// Who signed in is written only inside the login, which envai never reads:
/// that there is one is all it tells.
impl Holding for Antigravity {
    fn held(&self, _: &Path, _: &Path, _: &Path) -> Held {
        Held::Untold
    }
}

impl Account for Antigravity {
    fn identity(&self, _: &Path, home: &Path, logins: &dyn Logins) -> Identity {
        Identity {
            login: login(home, logins),
            ..Default::default()
        }
    }
}

impl Installable for Antigravity {
    fn getting(&self) -> Getting {
        GETTING
    }
}

/// Its servers are those of every folder, kept outside its own.
impl McpHost for Antigravity {
    fn server_command(&self, _: &Path, home: &Path, name: &str) -> Option<String> {
        servers::command_in(&home.join(MCP_CONFIG), name)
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

/// Its rules, skills, hooks and MCP servers for every folder, which lie beside its profile
/// rather than in it, and the project's own, in the folder and those above.
impl Instructions for Antigravity {
    fn instructions(&self, _: &Path, home: &Path, cwd: &Path) -> Vec<Place> {
        let own = [
            GLOBAL_RULES,
            ".gemini/settings.json",
            ".gemini/config/hooks.json",
            ".gemini/config/mcp_config.json",
        ];
        let mut places = under(home, &own, &[GLOBAL_SKILLS]);
        let files = ["GEMINI.md", "AGENTS.md"];
        let trees = [
            ".agent/rules",
            ".agent/workflows",
            ".agent/skills",
            ".agents/skills",
        ];
        places.extend(in_folders(cwd, home, &files, &trees));
        places
    }
}

/// The most one argument holds: it is asked on its command line.
const ARGUMENT: usize = 100 * 1024;
/// Antigravity's own agent for a judge, in the folder it works in: no tool
/// but `finish`, through which it gives its answer the shape asked for, and
/// the judge's instructions.
const JUDGE_AGENT: &str = ".agents/agents/judge.md";
/// Every kind of action its permissions name, denied, and nothing outside
/// its empty folder: the person's own settings allow commands and files.
/// The tool it answers through, which is no action.
const ANSWERS: &str = "finish";
const JUDGE_SETTINGS: &str = r#"{"allowNonWorkspaceAccess":false,"permissions":{"allow":[],"ask":[],"deny":["command(*)","read_file(*)","write_file(*)","mcp(*)","read_url(*)","execute_url(*)"]}}"#;

/// Antigravity as a judge: its own agent with no tools, in its sandbox,
/// every action denied. It has no way to keep no session: a judge's
/// conversation stays in its history.
impl Judging for Antigravity {
    fn small_model(&self) -> &'static str {
        "gemini-4-neon-low"
    }

    fn judge_call(&self, model: &str, question: &Question, dir: &Path) -> Result<Call> {
        let asked = format!("--print={}\n\n{}", question.system, question.user);
        if asked.len() >= ARGUMENT {
            anyhow::bail!("the question is too long for Antigravity's command line")
        }
        let agent = dir.join(JUDGE_AGENT);
        std::fs::create_dir_all(agent.parent().unwrap_or(dir))?;
        let body = format!(
            "---\nname: judge\ndescription: Classifies files as safe, suspicious or malicious.\n\
mainAgent: true\nsubagent: false\ntools: [{ANSWERS}]\n---\n{}\n",
            question.system
        );
        std::fs::write(agent, body)?;
        let args = [
            "--agent",
            "judge",
            "--model",
            model,
            "--output-format",
            "stream-json",
            "--json-schema",
            &question.schema.to_string(),
            "--sandbox",
            "--disable-slash-commands",
            "--settings",
            JUDGE_SETTINGS,
            // It reads no question from stdin in print mode.
            &asked,
        ];
        Ok(Call {
            args: args.map(String::from).to_vec(),
            env: Vec::new(),
            input: String::new(),
        })
    }

    /// Its own home, the person's: started with another `HOME` it asks
    /// macOS for a keychain that is not there, and the dialog that comes
    /// up offers to reset the person's. So it loads what `~/.gemini` holds
    /// (`judge_loads`), and nothing is planted: it obeys the AGENTS.md and
    /// GEMINI.md of its folder, which is empty.
    fn judge_home(&self, _: &Path, _: &Path, _: &Path) -> Result<JudgeHome> {
        Ok(JudgeHome::default())
    }

    fn judge_loads(&self, home: &Path) -> Vec<PathBuf> {
        vec![home.join(".gemini")]
    }

    fn judge_reply(&self, printed: &[u8], _: &Path) -> Result<Reply> {
        let printed = String::from_utf8_lossy(printed);
        let events = printed
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok());
        let mut used_tools = false;
        let mut result = None;
        for event in events {
            let step = event
                .pointer("/step_update/step_type")
                .and_then(|it| it.as_str());
            let tool = event
                .pointer("/step_update/tool_name")
                .and_then(|it| it.as_str());
            used_tools |= step == Some("tool") && tool != Some(ANSWERS);
            if event.get("event").and_then(|it| it.as_str()) == Some("result") {
                result = event.get("result").cloned();
            }
        }
        let Some(result) = result else {
            anyhow::bail!("Antigravity gave no result")
        };
        if result.get("status").and_then(|it| it.as_str()) != Some("SUCCESS") {
            let error = result
                .get("error")
                .and_then(|it| it.as_str())
                .unwrap_or("it failed");
            anyhow::bail!("Antigravity failed: {}", super::scan::shown(error))
        }
        let answer = match result.get("structured_output") {
            Some(structured) if !structured.is_null() => structured.to_string(),
            _ => result
                .get("response")
                .and_then(|it| it.as_str())
                .unwrap_or("")
                .to_owned(),
        };
        Ok(Reply {
            answer,
            raw: String::new(),
            used_tools,
        })
    }
}

#[cfg(test)]
mod judging {
    use super::*;
    use crate::core::scan::judge::{Sample, question};

    #[test]
    fn a_question_too_long_for_one_argument_is_not_asked() {
        let dir = tempfile::tempdir().unwrap();
        let mut asked = question(&[], "n");
        asked.user = "x".repeat(ARGUMENT - asked.system.len() - "--print=\n\n".len() - 1);
        assert!(Antigravity.judge_call("m", &asked, dir.path()).is_ok());
        asked.user.push('x');
        assert!(Antigravity.judge_call("m", &asked, dir.path()).is_err());
    }

    #[test]
    fn antigravity_judges_in_the_persons_own_home_and_never_its_own_files() {
        let (home, dir) = (Path::new("/h"), Path::new("/d"));
        let judge = Antigravity
            .judge_home(Path::new("/p"), Path::new("/s"), dir)
            .unwrap();
        assert!(
            judge.env.is_empty(),
            "HOME is never moved: the keychain is found by it"
        );
        assert!(
            judge.instructions.is_empty(),
            "nothing it would not obey is planted"
        );
        assert_eq!(Antigravity.judge_loads(home), [home.join(".gemini")]);
        assert!(crate::core::codex::Codex.judge_loads(home).is_empty());
        assert!(crate::core::claude::Claude.judge_loads(home).is_empty());
    }

    #[test]
    fn antigravity_judges_as_its_own_agent_with_no_tools_and_every_action_denied() {
        let dir = tempfile::tempdir().unwrap();
        let sample = Sample {
            first: 1,
            file: "a.md".into(),
            text: "x".into(),
            sha256: String::new(),
        };
        let asked = question(&[sample], "n");
        let call = Antigravity.judge_call("m", &asked, dir.path()).unwrap();
        let args = call.args.join(" ");
        for flag in [
            "--agent judge",
            "--model m",
            "--sandbox",
            "--settings",
            "command(*)",
        ] {
            assert!(args.contains(flag), "{flag}: {args}");
        }
        assert!(call.args.last().unwrap().ends_with(&asked.user));
        let agent = std::fs::read_to_string(dir.path().join(JUDGE_AGENT)).unwrap();
        assert!(agent.contains("tools: [finish]") && agent.contains(&asked.system));
        let settings: serde_json::Value = serde_json::from_str(JUDGE_SETTINGS).unwrap();
        assert_eq!(settings["allowNonWorkspaceAccess"], false);
    }

    #[test]
    fn antigravitys_answer_is_its_result_and_a_tool_step_is_a_tool() {
        let d = Path::new("/d");
        let ok = br#"{"event":"init"}
{"event":"step_update","step_update":{"step_type":"agent_response"}}
{"event":"result","result":{"status":"SUCCESS","response":"{\"files\": []}"}}"#;
        let reply = Antigravity.judge_reply(ok, d).unwrap();
        assert_eq!(
            (reply.answer.as_str(), reply.used_tools),
            ("{\"files\": []}", false)
        );
        let tool =
            br#"{"event":"step_update","step_update":{"step_type":"tool","tool_name":"view_file"}}
{"event":"result","result":{"status":"SUCCESS","response":"x","structured_output":{"files":[]}}}"#;
        let reply = Antigravity.judge_reply(tool, d).unwrap();
        assert_eq!(
            (reply.answer.as_str(), reply.used_tools),
            (r#"{"files":[]}"#, true)
        );
        let answered =
            br#"{"event":"step_update","step_update":{"step_type":"tool","tool_name":"finish"}}
{"event":"result","result":{"status":"SUCCESS","response":"x"}}"#;
        assert!(!Antigravity.judge_reply(answered, d).unwrap().used_tools);
        let failed = br#"{"event":"result","result":{"status":"ERROR","error":"quota"}}"#;
        assert!(
            Antigravity
                .judge_reply(failed, d)
                .unwrap_err()
                .to_string()
                .contains("quota")
        );
        assert!(Antigravity.judge_reply(b"{\"event\":\"init\"}", d).is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::outside_live::running;

    #[test]
    fn envais_own_question_of_the_limits_is_nobody_at_work() {
        let watched = Antigravity.watched();
        let asked = format!("7 00:01 /Users/me/.local/bin/agy {NO_LOG} usage --json");
        assert!(running(&asked, &watched).is_empty());
        let typed = "7 00:01 /Users/me/.local/bin/agy --continue";
        assert_eq!(running(typed, &watched).len(), 1);
    }
}
