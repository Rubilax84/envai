//! The calls a finished session made, from its transcript: what each ran or
//! wrote to, word for word, so nothing of it is kept or shown unmasked.

use std::path::{Path, PathBuf};

use serde_json::Value;

use super::act::{Act, said};
use super::event::folder_given;
use crate::core::agent::AgentKind;
use crate::core::lines::each_json;
use crate::core::recall::{Format, minute};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Past {
    /// `YYYY-MM-DD HH:MM`, universal time.
    pub time: String,
    /// The agent's own id of the call; a session gone on with copies the
    /// calls of the one before it, ids too.
    pub id: Option<String>,
    pub act: Act,
    pub folder: Option<PathBuf>,
}

/// Codex's tool that runs a program of its own, which may call others.
const CODEX_PROGRAM: &str = "exec";

/// Tells `each` call of the transcript at `path`, in order. How many calls
/// could not be read: Codex's programs, whose commands are made as they run.
pub fn read(format: Format, path: &Path, mut each: impl FnMut(Past)) -> std::io::Result<usize> {
    let started = format.cwd(path);
    let mut unread = 0;
    each_json(
        path,
        |_| true,
        |event| {
            let mut told = |time: &Value, id: &Value, act: Option<Act>, folder: Option<String>| {
                let Some(act) = act else { return };
                each(Past {
                    time: minute(time.as_str().unwrap_or_default()),
                    id: id.as_str().map(str::to_owned),
                    act,
                    folder: folder.map(PathBuf::from).or_else(|| started.clone()),
                });
            };
            match format {
                Format::Claude => {
                    let blocks = event["message"]["content"].as_array();
                    let calls = blocks.into_iter().flatten();
                    for call in calls.filter(|block| block["type"] == "tool_use") {
                        let act = act(AgentKind::Claude, &call["name"], &call["input"]);
                        told(&event["timestamp"], &call["id"], act, said(&event["cwd"]));
                    }
                }
                Format::Codex if event["type"] == "response_item" => {
                    let call = &event["payload"];
                    match codex(call) {
                        Some((name, _)) if name == CODEX_PROGRAM => unread += 1,
                        Some((name, input)) => {
                            let act = Act::of(AgentKind::Codex, name, &input);
                            let folder = act.as_ref().and_then(|act| folder_given(act, &input));
                            told(&event["timestamp"], &call["call_id"], act, folder);
                        }
                        None => {}
                    }
                }
                Format::Codex => {}
                Format::Antigravity => {
                    let calls = event["tool_calls"].as_array().into_iter().flatten();
                    for call in calls {
                        let act = act(AgentKind::Antigravity, &call["name"], &call["args"]);
                        told(
                            &event["created_at"],
                            &call["id"],
                            act,
                            said(&call["args"]["Cwd"]),
                        );
                    }
                }
            }
        },
    )?;
    Ok(unread)
}

fn act(agent: AgentKind, tool: &Value, input: &Value) -> Option<Act> {
    Act::of(agent, tool.as_str()?, input)
}

/// The tool a line of a Codex rollout calls, and what it is given.
fn codex(call: &Value) -> Option<(&str, Value)> {
    match call["type"].as_str()? {
        "function_call" => {
            let given = serde_json::from_str(call["arguments"].as_str()?).ok()?;
            Some((call["name"].as_str()?, given))
        }
        "custom_tool_call" => Some((call["name"].as_str()?, call["input"].clone())),
        "local_shell_call" => Some(("local_shell", call["action"].clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
