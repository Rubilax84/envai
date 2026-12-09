//! What recall keeps of a tool call, for every transcript format: what names
//! it, never what it carried. A shell call is its description, or its program
//! and first words; a patch is the files it touched; any other call is the
//! fields named in `KEPT_FIELDS`. Bodies (a command's script, an edit's old
//! and new text, a file written, a prompt, a query) are never kept, so they
//! are never indexed, cached, embedded or printed, whatever they hold.

use serde_json::Value;

use super::entry::masked_cut;
use super::shell_view;

/// What a call was given: its JSON fields, or the raw text of a custom tool.
#[derive(Clone, Copy)]
pub(super) enum CallInput<'a> {
    Fields(&'a Value),
    Text(&'a str),
}

/// The fields that say which file, which pattern or which step: in this order.
const KEPT_FIELDS: &[&str] = &[
    "description",
    "file_path",
    "notebook_path",
    "path",
    "pattern",
    "glob",
    "url",
    "subagent_type",
    "skill",
];
const FIELD_BYTES: usize = 200;
const SHELL_TOOLS: &[&str] = &[
    "Bash",
    "shell",
    "shell_command",
    "exec_command",
    "container.exec",
    "local_shell",
    "run_command",
];
const PATCH_TOOL: &str = "apply_patch";
const PATCH_INPUT: &str = "input";
/// The lines of a patch that name a file, and the field each is shown as.
const PATCH_FILES: &[(&str, &str)] = &[
    ("*** Add File: ", "added"),
    ("*** Update File: ", "updated"),
    ("*** Delete File: ", "deleted"),
    ("*** Move to: ", "moved_to"),
];

/// The `name: value` lines recall keeps of a call; empty when it keeps nothing.
pub(super) fn kept(tool: &str, input: CallInput) -> String {
    match input {
        CallInput::Text(body) if tool == PATCH_TOOL => patch_files(body),
        CallInput::Text(_) => String::new(),
        CallInput::Fields(fields) if SHELL_TOOLS.contains(&tool) => shell(fields),
        CallInput::Fields(fields) if tool == PATCH_TOOL => fields[PATCH_INPUT]
            .as_str()
            .map(patch_files)
            .unwrap_or_default(),
        CallInput::Fields(fields) => named_fields(fields),
    }
}

/// The command a shell call ran; none for any other call.
pub(super) fn shell_command(tool: &str, input: CallInput) -> Option<String> {
    match input {
        CallInput::Fields(fields) if SHELL_TOOLS.contains(&tool) => {
            Some(shell_view::command(fields))
        }
        _ => None,
    }
}

/// The `description:` line of a shell call, when its agent gave one.
pub(super) fn description(tool: &str, input: CallInput) -> Option<String> {
    match input {
        CallInput::Fields(fields) if SHELL_TOOLS.contains(&tool) => described(fields),
        _ => None,
    }
}

fn described(fields: &Value) -> Option<String> {
    let description = fields["description"].as_str()?.trim();
    (!description.is_empty()).then(|| line("description", description))
}

fn shell(fields: &Value) -> String {
    match described(fields) {
        Some(description) => description,
        None => match shell_view::short(&shell_view::command(fields)) {
            short if short.is_empty() => String::new(),
            short => line("command", &short),
        },
    }
}

fn named_fields(fields: &Value) -> String {
    KEPT_FIELDS
        .iter()
        .filter_map(|&name| {
            let value = fields.get(name)?.as_str()?.trim();
            (!value.is_empty()).then(|| line(name, value))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn patch_files(body: &str) -> String {
    body.lines()
        .filter_map(|text| {
            PATCH_FILES.iter().find_map(|&(head, name)| {
                let path = text.strip_prefix(head)?.trim();
                (!path.is_empty()).then(|| line(name, path))
            })
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A field as `name: value`, its value masked before it is cut.
fn line(name: &str, value: &str) -> String {
    format!("{name}: {}", masked_cut(value, FIELD_BYTES).0)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::CallInput::{Fields, Text};
    use super::*;

    #[test]
    fn a_shell_call_is_its_description_or_its_short_command() {
        let described =
            json!({ "description": "Run the tests", "command": "cargo test body_word" });
        assert_eq!(
            kept("Bash", Fields(&described)),
            "description: Run the tests"
        );
        let bare = json!({ "description": "  ", "command": "cargo test --all one two" });
        assert_eq!(kept("Bash", Fields(&bare)), "command: cargo test …");
        let codex = json!({ "command": ["bash", "-lc", "rg lease src"] });
        assert_eq!(kept("shell", Fields(&codex)), "command: rg lease src");
        assert_eq!(kept("exec_command", Fields(&json!({}))), "");
        let number = json!({ "description": 3 });
        assert_eq!(
            description("Bash", Fields(&described)).as_deref(),
            Some("description: Run the tests")
        );
        assert_eq!(description("Bash", Fields(&bare)), None);
        assert_eq!(description("Bash", Fields(&number)), None);
        assert_eq!(description("Read", Fields(&described)), None);
        assert_eq!(description(PATCH_TOOL, Text("Run the tests")), None);
    }

    #[test]
    fn other_calls_keep_only_the_fields_that_name_them() {
        let edit = json!({
            "file_path": "/Users/someone/app/a.rs",
            "old_string": "old body",
            "new_string": "new body",
            "content": "file body",
            "prompt": "a brief",
            "query": "select 1",
            "pattern": "",
            "path": 7,
        });
        assert_eq!(
            kept("Edit", Fields(&edit)),
            "file_path: /Users/someone/app/a.rs"
        );
        let task =
            json!({ "subagent_type": "Explore", "description": "find it", "prompt": "body" });
        assert_eq!(
            kept("Task", Fields(&task)),
            "description: find it\nsubagent_type: Explore"
        );
        assert_eq!(kept("TodoWrite", Fields(&json!({ "todos": [] }))), "");
        let long = json!({ "path": "p".repeat(300) });
        assert_eq!(
            kept("Read", Fields(&long)).len(),
            "path: ".len() + FIELD_BYTES
        );
    }

    #[test]
    fn a_field_is_masked_before_it_is_cut() {
        let url = format!("{} ghp_{}", "a".repeat(190), "Ab1".repeat(12));
        let shown = kept("WebFetch", Fields(&json!({ "url": url })));
        assert_eq!(shown, format!("url: {} [masked]", "a".repeat(190)));
    }

    #[test]
    fn a_patch_is_the_files_it_touches() {
        let patch = "*** Begin Patch\n*** Update File: src/a.rs\n@@\n-old body\n+new body\n\
                     *** Add File: src/b.rs\n+added body\n*** Delete File: src/c.rs\n\
                     *** Move to: src/d.rs\n*** Add File: \n*** End Patch";
        let files = "updated: src/a.rs\nadded: src/b.rs\ndeleted: src/c.rs\nmoved_to: src/d.rs";
        assert_eq!(kept(PATCH_TOOL, Text(patch)), files);
        assert_eq!(kept(PATCH_TOOL, Fields(&json!({ "input": patch }))), files);
        assert_eq!(kept(PATCH_TOOL, Fields(&json!({ "input": 1 }))), "");
        assert_eq!(kept("custom", Text("custom body")), "");
    }
}
