//! What a handoff packet tells of a session, read from the entries `--show`
//! reads (`View::Shown`), already masked: the person's last prompts, the
//! files its calls changed and its last shell calls with what came of
//! them. Nothing here opens a file; the entries are the whole input.

use super::super::entry::EntryKind;
use super::super::show::ShownEntry;

/// The calls that change a file: Claude's, Codex's patch, Antigravity's.
const EDIT_TOOLS: &[&str] = &[
    "Edit",
    "MultiEdit",
    "Write",
    "NotebookEdit",
    "apply_patch",
    "write_to_file",
    "replace_file_content",
    "multi_replace_file_content",
];
/// The lines of an edit's entry that name a file (`call_view`).
const FILE_FIELDS: &[&str] = &[
    "file_path: ",
    "notebook_path: ",
    "added: ",
    "updated: ",
    "deleted: ",
    "moved_to: ",
];
/// The line of a shell call's entry that holds its command (`view`).
const COMMAND: &str = "command: ";
/// What stands between a shell call and the head of its output (`view`).
const OUTPUT: &str = "\noutput:\n";
/// What the agent's harness writes in place of a prompt when the person
/// presses Esc: a stop, not a goal.
pub(super) const INTERRUPTED: &str = "[Request interrupted by user";
/// How the agents say a command failed, before its number.
const EXIT_SAYINGS: &[&str] = &["Exit code ", "Exit code: ", "Process exited with code "];
const RESULT_CHARS: usize = 100;
const COMMAND_CHARS: usize = 160;

/// One shell call: where `--show` finds it, what ran, what came of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ran {
    pub address: String,
    pub command: String,
    pub outcome: String,
}

/// The person's last `most` prompts of the session's own transcript,
/// oldest first: a subagent's prompt is its parent's words, and an
/// interruption is a stop, not a prompt.
pub fn goal(entries: &[ShownEntry], most: usize) -> Vec<String> {
    let mut said: Vec<String> = entries
        .iter()
        .rev()
        .filter(|item| item.address.agent.is_none() && item.entry.kind == EntryKind::User)
        .map(|item| item.entry.text.trim())
        .filter(|text| !text.is_empty() && !text.starts_with(INTERRUPTED))
        .take(most)
        .map(str::to_owned)
        .collect();
    said.reverse();
    said
}

/// The files the session's edit calls named, each once, the last named
/// last. Whether an edit took is not read: a failed call is named too.
pub fn changed(entries: &[ShownEntry]) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    let edits = entries.iter().filter(|item| match &item.entry.kind {
        EntryKind::Tool(name) => EDIT_TOOLS.contains(&name.as_str()),
        _ => false,
    });
    for item in edits {
        for line in item.entry.text.lines() {
            let Some(path) = FILE_FIELDS
                .iter()
                .find_map(|field| line.strip_prefix(field))
            else {
                continue;
            };
            let path = path.trim();
            files.retain(|known| known != path);
            if !path.is_empty() {
                files.push(path.to_owned());
            }
        }
    }
    files
}

/// The last `most` shell calls, oldest first.
pub fn commands(entries: &[ShownEntry], most: usize) -> Vec<Ran> {
    let mut ran: Vec<Ran> = entries.iter().rev().filter_map(ran).take(most).collect();
    ran.reverse();
    ran
}

fn ran(item: &ShownEntry) -> Option<Ran> {
    let EntryKind::Tool(_) = item.entry.kind else {
        return None;
    };
    let (call, output) = match item.entry.text.split_once(OUTPUT) {
        Some((call, output)) => (call, Some(output)),
        None => (item.entry.text.as_str(), None),
    };
    let command = call.lines().find_map(|line| line.strip_prefix(COMMAND))?;
    Some(Ran {
        address: format!("{}#{}", item.address, item.entry.number),
        command: cut(command.trim(), COMMAND_CHARS),
        outcome: outcome(output),
    })
}

/// `exit N` where the output says a command failed, then its first other
/// line; the first line alone where it does not; none kept is said so.
fn outcome(output: Option<&str>) -> String {
    let lines = output.into_iter().flat_map(str::lines).map(str::trim);
    let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    let exit = lines.iter().find_map(|line| exit_code(line));
    let said = lines.iter().find(|line| exit_code(line).is_none());
    match (exit, said) {
        (Some(code), Some(said)) => format!("exit {code}: {}", cut(said, RESULT_CHARS)),
        (Some(code), None) => format!("exit {code}"),
        (None, Some(said)) => cut(said, RESULT_CHARS),
        (None, None) => "no output kept".to_owned(),
    }
}

/// The number in `Exit code 2` and its kin.
fn exit_code(line: &str) -> Option<i64> {
    EXIT_SAYINGS
        .iter()
        .find_map(|saying| line.strip_prefix(saying)?.trim().parse().ok())
}

fn cut(text: &str, most: usize) -> String {
    super::super::render::cut(text, most)
}

#[cfg(test)]
mod tests {
    use super::super::super::entry::Entry;
    use super::super::super::format::Format;
    use super::super::super::scope::Address;
    use super::*;

    fn item(number: usize, agent: Option<&str>, kind: EntryKind, text: &str) -> ShownEntry {
        ShownEntry {
            address: Address {
                session: "1a2b3c4d".into(),
                agent: agent.map(Into::into),
            },
            format: Format::Claude,
            entry: Entry {
                number,
                time: "2026-12-09 10:00".into(),
                kind,
                text: text.into(),
            },
        }
    }

    fn tool(number: usize, name: &str, text: &str) -> ShownEntry {
        item(number, None, EntryKind::Tool(name.into()), text)
    }

    #[test]
    fn the_goal_is_the_last_prompts_of_the_session_itself_without_stops() {
        let entries = [
            item(1, None, EntryKind::User, "first ask"),
            item(2, None, EntryKind::Assistant, "an answer"),
            item(3, None, EntryKind::User, "second ask"),
            item(4, Some("a1"), EntryKind::User, "a subagent's brief"),
            item(5, None, EntryKind::User, "[Request interrupted by user]"),
            item(6, None, EntryKind::User, "  third ask "),
        ];
        assert_eq!(goal(&entries, 2), ["second ask", "third ask"]);
        assert_eq!(goal(&entries, 9), ["first ask", "second ask", "third ask"]);
        assert!(goal(&entries[1..2], 3).is_empty());
    }

    #[test]
    fn changed_files_come_from_edits_alone_once_each_the_latest_last() {
        let entries = [
            tool(1, "Edit", "file_path: src/a.rs"),
            tool(2, "Read", "file_path: src/read_only.rs"),
            tool(3, "apply_patch", "added: src/b.rs\nupdated: src/a.rs"),
            tool(4, "Write", "description: x\nfile_path:   "),
            tool(5, "NotebookEdit", "notebook_path: n.ipynb"),
            item(6, None, EntryKind::User, "file_path: said.rs"),
            tool(
                7,
                "Edit",
                "file_path: src/failed.rs\noutput:\n<tool_use_error>String to replace not found</tool_use_error>",
            ),
        ];
        assert_eq!(
            changed(&entries),
            ["src/b.rs", "src/a.rs", "n.ipynb", "src/failed.rs"],
            "an edit that failed is named all the same"
        );
        assert!(changed(&[]).is_empty());
    }

    #[test]
    fn a_command_says_its_exit_its_first_line_or_that_nothing_was_kept() {
        let entries = [
            tool(
                1,
                "Bash",
                "description: d\ncommand: cargo test\noutput:\nExit code 101\nfailed: x",
            ),
            tool(2, "Bash", "command: ls\noutput:\nsrc\nCargo.toml"),
            tool(3, "Read", "file_path: a.rs"),
            tool(4, "Bash", "description: only"),
            tool(5, "shell", "command: make\noutput:\nExit code: 2"),
            tool(6, "Bash", "command: true"),
            item(7, None, EntryKind::User, "command: typed"),
        ];
        let ran = commands(&entries, 10);
        let said: Vec<(&str, &str, &str)> = ran
            .iter()
            .map(|r| (r.address.as_str(), r.command.as_str(), r.outcome.as_str()))
            .collect();
        assert_eq!(
            said,
            [
                ("1a2b3c4d#1", "cargo test", "exit 101: failed: x"),
                ("1a2b3c4d#2", "ls", "src"),
                ("1a2b3c4d#5", "make", "exit 2"),
                ("1a2b3c4d#6", "true", "no output kept"),
            ]
        );
        let last: Vec<String> = commands(&entries, 2)
            .into_iter()
            .map(|r| r.command)
            .collect();
        assert_eq!(last, ["make", "true"]);
    }

    #[test]
    fn a_long_command_and_result_are_cut() {
        let long = format!("command: {}\noutput:\n{}", "x".repeat(400), "y".repeat(400));
        let ran = commands(&[tool(1, "Bash", &long)], 1);
        assert_eq!(ran[0].command.chars().count(), COMMAND_CHARS + 1);
        assert_eq!(ran[0].outcome.chars().count(), RESULT_CHARS + 1);
        assert_eq!(exit_code("Process exited with code 3"), Some(3));
        assert_eq!(exit_code("Exit code soon"), None);
    }
}
