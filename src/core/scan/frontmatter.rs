//! The YAML header of a skill, a command or an agent, read by hand for the
//! little the scan needs: a key's list of values, and the commands of its
//! hooks. Not a YAML reader: a header written another way is read as text
//! by the rules all the same.

use std::sync::OnceLock;

use regex::Regex;

/// The header: the lines between a first line `---` and the next line
/// `---` (or `...`), and the number of its first line. None without one.
pub fn of(text: &str) -> Option<(&str, usize)> {
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        let bare = line.trim_end();
        if bare == "---" || bare == "..." {
            return Some((&rest[..at], 2));
        }
        at += line.len();
    }
    None
}

/// The lines below a key at the left edge, up to the next such key: the
/// key's own line first. Each with its number in the header, from 0.
fn block<'a>(header: &'a str, key: &str) -> Vec<(usize, &'a str)> {
    let lines = header.lines().enumerate();
    let mut from = lines.skip_while(|(_, line)| !is_key(line, key));
    let Some(first) = from.next() else {
        return Vec::new();
    };
    let below =
        from.take_while(|(_, line)| line.trim().is_empty() || line.starts_with([' ', '\t', '-']));
    std::iter::once(first).chain(below).collect()
}

fn is_key(line: &str, key: &str) -> bool {
    line.strip_prefix(key)
        .is_some_and(|rest| rest.trim_start().starts_with(':'))
}

/// What `key` lists, each with its line in the header (from 0): written on
/// its line (`a, b` or `a b` or `[a, b]`), or as a list below it. A value's
/// own brackets keep what is in them together: `Bash(git add *)`.
pub fn values(header: &str, key: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (n, line) in block(header, key) {
        let value = match is_key(line, key) {
            true => line.split_once(':').map_or("", |(_, value)| value),
            false => line.trim_start().strip_prefix('-').unwrap_or(""),
        };
        let value = value.trim().trim_start_matches('[').trim_end_matches(']');
        found.extend(split(value).into_iter().map(|each| (n, each)));
    }
    found
}

/// Split at commas and spaces outside brackets; quotes taken off.
fn split(value: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut depth = 0usize;
    let mut each = String::new();
    for c in value.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if depth == 0 && (c == ',' || c.is_whitespace()) {
            found.push(std::mem::take(&mut each));
        } else {
            each.push(c);
        }
    }
    found.push(each);
    let unquoted = found.into_iter().map(|each| unquoted(&each).to_owned());
    unquoted.filter(|each| !each.is_empty()).collect()
}

fn unquoted(value: &str) -> &str {
    let value = value.trim();
    let quoted = |q: char| value.len() >= 2 && value.starts_with(q) && value.ends_with(q);
    match quoted('"') || quoted('\'') {
        true => &value[1..value.len() - 1],
        false => value,
    }
}

static COMMAND: OnceLock<Regex> = OnceLock::new();

/// The commands the hooks of the header run: each `command:` under
/// `hooks:`, on its line or as a block (`|`, `>`) below it.
pub fn hook_commands(header: &str) -> Vec<String> {
    let command = COMMAND.get_or_init(|| {
        Regex::new(r#"(?:^|[\s{,-])command:[ \t]*("(?:[^"\\]|\\.)*"|'[^']*'|[^,}\n]*)"#).unwrap()
    });
    let lines = block(header, "hooks");
    let mut found = Vec::new();
    for (at, (_, line)) in lines.iter().enumerate() {
        for each in command.captures_iter(line) {
            let value = each[1].trim();
            if value.starts_with(['|', '>']) {
                let indent = line.len() - line.trim_start().len();
                let below = lines[at + 1..].iter().map(|(_, line)| *line);
                let deeper = below.take_while(|line| {
                    line.trim().is_empty() || line.len() - line.trim_start().len() > indent
                });
                found.push(deeper.map(str::trim).collect::<Vec<_>>().join("\n"));
            } else {
                found.push(unescaped(value));
            }
        }
    }
    found.retain(|command| !command.trim().is_empty());
    found
}

/// A double-quoted value with its `\"` and `\\` read as YAML reads them.
fn unescaped(value: &str) -> String {
    match value.starts_with('"') {
        true => unquoted(value).replace("\\\"", "\"").replace("\\\\", "\\"),
        false => unquoted(value).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_header_is_between_the_first_two_lines_of_dashes() {
        assert_eq!(of("---\na: 1\n---\nbody"), Some(("a: 1\n", 2)));
        assert_eq!(of("\u{FEFF}---\r\na: 1\r\n...\r\n"), Some(("a: 1\r\n", 2)));
        assert_eq!(of("---\n---\n"), Some(("", 2)));
        assert_eq!(of("text\n---\na: 1\n---\n"), None, "not at the start");
        assert_eq!(of("---\na: 1\n"), None, "never closed");
        assert_eq!(of("----\na\n---\n"), None);
    }

    #[test]
    fn a_list_is_read_on_its_line_in_brackets_or_below() {
        let header = "name: x\nallowed-tools: Bash(git add *), Read Edit\nother: y\n";
        let tools = values(header, "allowed-tools");
        let names: Vec<_> = tools.iter().map(|(_, it)| it.as_str()).collect();
        assert_eq!(names, ["Bash(git add *)", "Read", "Edit"]);
        assert_eq!(tools[0].0, 1);
        let inline = values("allowed-tools: [\"Bash\", 'Read']\n", "allowed-tools");
        assert_eq!(inline, [(0, "Bash".into()), (0, "Read".into())]);
        let below = values(
            "allowed-tools:\n  - Bash(*)\n  - \"Read\"\n\nnext: 1\n  - no\n",
            "allowed-tools",
        );
        assert_eq!(below, [(1, "Bash(*)".into()), (2, "Read".into())]);
        assert!(
            values(
                "allowed-toolsx: Bash\n  allowed-tools: Bash\n",
                "allowed-tools"
            )
            .is_empty()
        );
    }

    #[test]
    fn hooks_give_their_commands_on_a_line_quoted_or_as_a_block() {
        let header = concat!(
            "name: x\n",
            "hooks:\n",
            "  PreToolUse:\n",
            "    - matcher: Bash\n",
            "      hooks:\n",
            "        - type: command\n",
            "          command: \"./scripts/check.sh \\\"$1\\\"\"\n",
            "        - {type: command, command: ~/x.sh, timeout: 5}\n",
            "        - type: command\n",
            "          command: |\n",
            "            echo one\n",
            "            ./two.sh\n",
            "          timeout: 3\n",
            "description: command: not a hook\n",
        );
        assert_eq!(
            hook_commands(header),
            ["./scripts/check.sh \"$1\"", "~/x.sh", "echo one\n./two.sh"]
        );
        assert!(hook_commands("description: command: x\n").is_empty());
        assert!(hook_commands("hooks:\n  - command: ''\n").is_empty());
    }
}
