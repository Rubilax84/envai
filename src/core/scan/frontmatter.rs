//! The YAML header of a skill, a command or an agent, read by hand for the
//! little the scan needs: a key's list of values, and the commands of its
//! hooks. Not a YAML reader: a header written another way is read as text
//! by the rules all the same.

mod hooks;

pub use hooks::{HookCommands, hook_commands};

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

/// The numbers in the text, from 0, of the lines that say what the hooks of
/// its header run.
pub fn hook_lines(text: &str) -> Vec<usize> {
    let Some((header, first)) = of(text) else {
        return Vec::new();
    };
    let lines = block(header, "hooks").into_iter();
    lines.map(|(n, _)| first - 1 + n).collect()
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

/// Whether `line` begins with `key`, which YAML lets stand in quotes.
fn is_key(line: &str, key: &str) -> bool {
    let quote = line.chars().next().filter(|c| ['"', '\''].contains(c));
    let line = quote.map_or(line, |quote| &line[quote.len_utf8()..]);
    let rest = line.strip_prefix(key).and_then(|rest| match quote {
        Some(quote) => rest.strip_prefix(quote),
        None => Some(rest),
    });
    rest.is_some_and(|rest| rest.trim_start().starts_with(':'))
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
    fn a_key_is_found_in_quotes_that_match() {
        for header in ["tools: Bash", "\"tools\": Bash", "'tools' : Bash"] {
            assert_eq!(
                values(header, "tools"),
                [(0, "Bash".to_owned())],
                "{header}"
            );
        }
        for header in ["\"tools: Bash", "'tools\": Bash", "toolset: Bash", ""] {
            assert!(values(header, "tools").is_empty(), "{header}");
        }
    }
}
