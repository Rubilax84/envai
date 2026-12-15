//! Which assistant texts may carry words someone outside the session wrote.
//! A page fetched, a search, a mail, an issue body read through a tool or a
//! shell command that reaches the network: the assistant text that follows
//! it in the same turn can quote it, so that text is tainted. Recall still
//! finds a tainted entry when asked; only what is put before an agent
//! unasked (`after_compaction`) leaves it out. The taint lasts until the
//! person's next text, not only the one reply right after the output: a
//! quote can come several steps later in the same turn.

use super::call_view::{self, CallInput};

/// Tools whose output comes from outside the machine by their name, and a
/// subagent's report (`Agent`, `Task`): the subagent may have read a page or
/// a mail and retold it, so its words are as untrusted as theirs.
const UNTRUSTED_TOOLS: &[&str] = &[
    "WebFetch",
    "WebSearch",
    "web_search",
    "web_fetch",
    "Agent",
    "Task",
];
/// Every MCP tool: a browser, a mailbox, an issue tracker, a chat...
const MCP_PREFIX: &str = "mcp__";
/// ...but the servers that only answer from this machine: the desktop app's
/// own session and plan tools, codeglance's index of the local code, and the
/// widget drawer. Their output is the session's own, and tainting after them
/// would leave out most of a lead session's text (a 27 MB session kept 43 of
/// its 214 texts before these were trusted).
const LOCAL_MCP: &[&str] = &["mcp__ccd_", "mcp__codeglance__", "mcp__visualize__"];
/// Programs a shell call reads the network or a mailbox with.
const FETCHERS: &[&str] = &[
    "curl",
    "wget",
    "gh",
    "glab",
    "http",
    "https",
    "xh",
    "httpie",
    "lynx",
    "w3m",
    "links",
    "aria2c",
    "himalaya",
    "mutt",
    "neomutt",
    "mail",
    "fetchmail",
    "jira",
    "linear",
];
/// Words before a program that run it rather than name it.
const RUNNERS: &[&str] = &["env", "sudo", "time", "exec", "command", "nice", "nohup"];

/// The numbers of the tainted assistant entries of one transcript, in order.
#[derive(Debug, Default)]
pub(super) struct Taint {
    open: bool,
    tainted: Vec<usize>,
}

impl Taint {
    /// A tool call: an untrusted one taints what follows until the person speaks.
    pub(super) fn call(&mut self, tool: &str, input: CallInput) {
        if untrusted(tool, input) {
            self.open = true;
        }
    }

    /// The person's own text closes the taint.
    pub(super) fn person(&mut self) {
        self.open = false;
    }

    /// An assistant entry numbered `number` was just written.
    pub(super) fn assistant(&mut self, number: usize) {
        if self.open {
            self.tainted.push(number);
        }
    }

    pub(super) fn finish(self) -> Vec<usize> {
        self.tainted
    }
}

/// Whether the output of this call comes from outside the session.
pub(super) fn untrusted(tool: &str, input: CallInput) -> bool {
    let remote_mcp =
        tool.starts_with(MCP_PREFIX) && !LOCAL_MCP.iter().any(|local| tool.starts_with(local));
    if UNTRUSTED_TOOLS.contains(&tool) || remote_mcp {
        return true;
    }
    call_view::shell_command(tool, input).is_some_and(|command| fetches(&command))
}

/// Whether any command on any line of `command` is a fetcher: a script's
/// later lines fetch as well as its first, and a heredoc's line that only
/// reads like a fetcher taints too, which costs an excerpt, never a leak.
fn fetches(command: &str) -> bool {
    let parts = command.lines().flat_map(|line| line.split([';', '|', '&']));
    parts.into_iter().any(|part| {
        let program = part
            .split_whitespace()
            .map(|word| word.trim_start_matches('('))
            .find(|word| !word.contains('=') && !RUNNERS.contains(word));
        program.is_some_and(|program| {
            let name = program.rsplit('/').next().unwrap_or(program);
            FETCHERS.contains(&name)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn shell(command: &str) -> Value {
        serde_json::json!({ "command": command })
    }

    #[test]
    fn web_mcp_and_fetching_shell_calls_are_untrusted() {
        let none = serde_json::json!({});
        for tool in [
            "WebFetch",
            "WebSearch",
            "Agent",
            "Task",
            "mcp__gmail__get_message",
            "mcp__Claude_Browser__get_page_text",
        ] {
            assert!(untrusted(tool, CallInput::Fields(&none)), "{tool}");
        }
        for command in [
            "curl -s https://example.com",
            "cd x && gh issue view 2",
            "FOO=1 glab issue view 2 --comments",
            "sudo /usr/bin/wget x",
            "ls | (curl x)",
            "ls\ncurl x",
            "make && gh pr view",
        ] {
            assert!(
                untrusted("Bash", CallInput::Fields(&shell(command))),
                "{command}"
            );
        }
        for (tool, command) in [
            ("Bash", "cargo test"),
            ("Bash", "echo curl"),
            ("Read", "curl"),
            ("mcp__ccd_turn__update_plan", "x"),
            ("mcp__codeglance__find_symbol", "x"),
        ] {
            assert!(
                !untrusted(tool, CallInput::Fields(&shell(command))),
                "{command}"
            );
        }
    }

    #[test]
    fn the_taint_lasts_until_the_person_speaks() {
        let mut taint = Taint::default();
        taint.assistant(1);
        taint.call("WebFetch", CallInput::Fields(&Value::Null));
        taint.assistant(3);
        taint.call("Read", CallInput::Fields(&Value::Null));
        taint.assistant(5);
        taint.person();
        taint.assistant(7);
        assert_eq!(taint.finish(), [3, 5]);
    }
}
