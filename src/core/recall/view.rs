//! How much of a tool call and its output an entry keeps, by who reads it.
//! `Indexed`, what every search, cache, vector and listing reads, keeps
//! what `call_view` names and of the output only git's commit bracket of a
//! call that made a commit (`git_call`). `Shown`, read only by `--show`
//! and never stored, also keeps a shell call's command and the head of what
//! it printed (`head`), both masked: one entry asked for by its address is
//! where the person wants to see what ran and what came of it.

use super::call_view::{self, CallInput};
use super::entry::RESULT_MARK;
use super::git_call::makes_commit;
use super::git_line::commit_marks;
use super::head::head;
use super::mask::mask;

const COMMAND: &str = "command: ";
const OUTPUT: &str = "\noutput:\n";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum View {
    #[default]
    Indexed,
    Shown,
}

impl View {
    /// What the entry of a call says; empty when it keeps nothing.
    pub(super) fn call(self, tool: &str, input: CallInput) -> String {
        let command = match self {
            View::Indexed => None,
            View::Shown => call_view::shell_command(tool, input)
                .as_deref()
                .and_then(head),
        };
        match command {
            Some(command) => call_view::description(tool, input)
                .into_iter()
                .chain([format!("{COMMAND}{command}")])
                .collect::<Vec<_>>()
                .join("\n"),
            None => call_view::kept(tool, input),
        }
    }

    /// Whether the output of this call is read at all.
    pub(super) fn reads_output(self, tool: &str, input: CallInput) -> bool {
        let command = call_view::shell_command(tool, input);
        match self {
            View::Indexed => command.is_some_and(|command| makes_commit(&command)),
            View::Shown => command.is_some(),
        }
    }

    /// What the entry of a call whose output is read adds of it, if anything.
    pub(super) fn output(self, raw: &str) -> Option<String> {
        match self {
            View::Indexed => {
                let marks = commit_marks(raw);
                (!marks.is_empty()).then(|| format!("{RESULT_MARK}{}", mask(&marks)))
            }
            View::Shown => head(raw).map(|head| format!("{OUTPUT}{head}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::View::{Indexed, Shown};
    use super::*;

    #[test]
    fn only_a_shown_shell_call_keeps_its_command_beside_its_description() {
        let bash = json!({ "description": "Run the tests", "command": "cargo test one" });
        let bash = CallInput::Fields(&bash);
        assert_eq!(Indexed.call("Bash", bash), "description: Run the tests");
        assert_eq!(
            Shown.call("Bash", bash),
            "description: Run the tests\ncommand: cargo test one"
        );
        let bare = json!({ "command": "cargo test --all one two" });
        let bare = CallInput::Fields(&bare);
        assert_eq!(Indexed.call("Bash", bare), "command: cargo test …");
        assert_eq!(
            Shown.call("Bash", bare),
            "command: cargo test --all one two"
        );
        let blank = json!({ "description": "Look", "command": "  " });
        assert_eq!(
            Shown.call("Bash", CallInput::Fields(&blank)),
            "description: Look"
        );
        let read = json!({ "file_path": "src/a.rs" });
        assert_eq!(
            Shown.call("Read", CallInput::Fields(&read)),
            "file_path: src/a.rs"
        );
    }

    #[test]
    fn a_shown_call_reads_every_shell_output_an_indexed_one_only_a_commit_s() {
        let commit = json!({ "command": "git commit -m x" });
        let test = json!({ "command": "cargo test" });
        let read = json!({ "file_path": "src/a.rs" });
        for (view, tool, input, reads) in [
            (Indexed, "Bash", &commit, true),
            (Indexed, "Bash", &test, false),
            (Indexed, "Read", &read, false),
            (Shown, "Bash", &commit, true),
            (Shown, "Bash", &test, true),
            (Shown, "Read", &read, false),
        ] {
            let input = CallInput::Fields(input);
            assert_eq!(view.reads_output(tool, input), reads, "{view:?} {tool}");
        }
    }

    #[test]
    fn an_indexed_output_is_its_commit_bracket_a_shown_one_its_head() {
        let printed = "[main 1a2b3c4] fix it\n 1 file changed";
        assert_eq!(
            Indexed.output(printed).as_deref(),
            Some("\n=> [main 1a2b3c4]")
        );
        assert_eq!(Indexed.output("all tests passed"), None);
        assert_eq!(
            Shown.output(printed).as_deref(),
            Some("\noutput:\n[main 1a2b3c4] fix it\n 1 file changed")
        );
        assert_eq!(Shown.output("  \n"), None);
    }

    #[test]
    fn a_token_in_a_shown_command_or_output_is_masked() {
        let token = concat!("ghp_", "Zy9Xw8Vu7Ts6Rq5Po4Nm3Lk2Ji1Hg0Fe9Dc8");
        let command = json!({ "command": format!("curl -H 'X: {token}' x") });
        let call = Shown.call("Bash", CallInput::Fields(&command));
        let output = Shown.output(&format!("ok\nkey {token}\n")).unwrap();
        for shown in [call, output] {
            assert!(shown.contains("[masked]"), "{shown}");
            assert!(!shown.contains("Zy9Xw8"), "{shown}");
        }
    }
}
