//! The commands the hooks of a header run, in the ways YAML has of writing
//! one: plain, quoted, as a block, or in a map on one line.

use std::iter::once;
use std::sync::OnceLock;

use regex::Regex;

use super::super::nested::Nested;
use super::block;

static KEY: OnceLock<Regex> = OnceLock::new();
static DOUBLE: OnceLock<Regex> = OnceLock::new();
static SINGLE: OnceLock<Regex> = OnceLock::new();
static ESCAPE: OnceLock<Regex> = OnceLock::new();

/// The commands a header's hooks run.
#[derive(Debug, Default)]
pub struct HookCommands {
    pub commands: Vec<String>,
    /// There may be more: values inside one another would have had to be read
    /// for more than so many times the header's length.
    pub cut: bool,
}

/// The commands the hooks of the header run: each `command:` under `hooks:`.
pub fn hook_commands(header: &str) -> HookCommands {
    // The key, quoted or not, and what may stand before its value: a tag or
    // an anchor.
    let key = KEY.get_or_init(|| {
        Regex::new(
            r#"(?:^|[\s{,-])(?P<key>command|"command"|'command')[ \t]*:[ \t]*(?:[!&]\S*[ \t]+)*"#,
        )
        .unwrap()
    });
    let lines: Vec<&str> = block(header, "hooks").into_iter().map(|l| l.1).collect();
    let text = lines.join("\n");
    let mut found = HookCommands::default();
    // Every key is read, also one that stands in the value of another: which
    // of the two is the value's own text is not for sure.
    let mut left = Nested::of(&text);
    let mut start = 0;
    for line in &lines {
        for (column, value) in values_on(line, key) {
            let command = Value {
                text: &text[start + value..],
                column,
                in_map: is_open(&line[..column]),
            };
            for command in command.read() {
                if !left.reads(&command, 1) {
                    found.cut = true;
                    return found;
                }
                if !command.trim().is_empty() {
                    found.commands.push(command);
                }
            }
        }
        start += line.len() + 1;
    }
    found
}

/// Where each key of a `line` stands, and where its value begins.
fn values_on(line: &str, key: &Regex) -> impl Iterator<Item = (usize, usize)> {
    key.captures_iter(line)
        .filter_map(|each| Some((each.name("key")?.start(), each.get(0)?.end())))
}

/// What follows a key: the text from there to the end of the hooks, the
/// column the key stands in, and whether it stands in a map on its line
/// (`{...}`).
struct Value<'a> {
    text: &'a str,
    column: usize,
    in_map: bool,
}

impl Value<'_> {
    fn read(&self) -> Vec<String> {
        match self.text.chars().next() {
            Some('|') => vec![self.deeper().join("\n")],
            // Folded into one line, but where a line is set further in.
            Some('>') => vec![self.deeper().join("\n"), folded(&self.deeper())],
            Some('"' | '\'') => vec![self.quoted().unwrap_or_else(|| self.plain())],
            _ => vec![self.plain()],
        }
    }

    /// The rest of the key's own line.
    fn line(&self) -> &str {
        self.text.split('\n').next().unwrap_or("")
    }

    /// The lines below that belong to the value: those further in than its key.
    fn deeper(&self) -> Vec<&str> {
        let inside = |line: &&str| {
            line.trim().is_empty() || line.len() - line.trim_start().len() > self.column
        };
        let below = self.text.split('\n').skip(1).take_while(inside);
        below.map(str::trim).collect()
    }

    /// A value in quotes, which may end on a line below; none where they do
    /// not close.
    fn quoted(&self) -> Option<String> {
        let double = DOUBLE.get_or_init(|| Regex::new(r#"^"((?:[^"\\]|(?s:\\.))*)""#).unwrap());
        let single = SINGLE.get_or_init(|| Regex::new(r"^'((?:[^']|'')*)'").unwrap());
        let inside = |quoted: &Regex| Some(quoted.captures(self.text)?.get(1)?.as_str());
        let fold = |text: &str| folded(&text.split('\n').collect::<Vec<_>>());
        match self.text.starts_with('"') {
            true => inside(double).map(|text| unescaped(&fold(text))),
            false => inside(single).map(|text| fold(text).replace("''", "'")),
        }
    }

    /// A value without quotes. In a map on one line it ends at a comma or at
    /// the map's end; elsewhere both belong to it, and lines further in go on
    /// with it.
    fn plain(&self) -> String {
        if self.in_map {
            let line = self.line();
            return line[..end_in_map(line)].trim().to_owned();
        }
        let first = self.line().trim_end().trim_end_matches(',');
        // The end of a map that began on a line above.
        let first = match end_in_map(first) {
            end if first[end..].trim_end_matches('}').is_empty() => &first[..end],
            _ => first,
        };
        folded(&once(first).chain(self.deeper()).collect::<Vec<_>>())
    }
}

/// Where a value without quotes ends in a map on one line: at the first comma
/// or `}` that is in no brackets of its own (`${HOME}`).
fn end_in_map(text: &str) -> usize {
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' | ',' if depth == 0 => return at,
            '}' => depth -= 1,
            _ => {}
        }
    }
    text.len()
}

/// Whether a map that `before` opens is still open at its end.
fn is_open(before: &str) -> bool {
    before.matches('{').count() > before.matches('}').count()
}

/// Lines as YAML folds them: joined by a space, an empty one a new line.
fn folded(lines: &[&str]) -> String {
    let mut text = String::new();
    for line in lines.iter().map(|line| line.trim()) {
        match line.is_empty() {
            true => text.push('\n'),
            false if text.is_empty() || text.ends_with('\n') => text.push_str(line),
            false => {
                text.push(' ');
                text.push_str(line);
            }
        }
    }
    text.trim().to_owned()
}

/// A double-quoted value with its escapes read: a letter by its number too,
/// and the end of a line taken away by a backslash.
fn unescaped(text: &str) -> String {
    let escape = ESCAPE.get_or_init(|| {
        Regex::new(r"\\(?:x([0-9a-fA-F]{2})|u([0-9a-fA-F]{4})|U([0-9a-fA-F]{8})|(.))").unwrap()
    });
    let read = |each: &regex::Captures| {
        let number = each.get(1).or(each.get(2)).or(each.get(3));
        if let Some(number) = number {
            let number = u32::from_str_radix(number.as_str(), 16).ok();
            return number
                .and_then(char::from_u32)
                .map_or(String::new(), String::from);
        }
        match &each[4] {
            "n" => "\n".to_owned(),
            "t" => "\t".to_owned(),
            " " => String::new(),
            other => other.to_owned(),
        }
    };
    escape.replace_all(text, read).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The commands of one hook whose map in YAML is `lines`.
    fn hook(lines: &str) -> Vec<String> {
        let found = hook_commands(&format!("hooks:\n  Stop:\n    - hooks:\n{lines}\n"));
        assert!(!found.cut);
        found.commands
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
            hook_commands(header).commands,
            ["./scripts/check.sh \"$1\"", "~/x.sh", "echo one\n./two.sh"]
        );
        assert!(
            hook_commands("description: command: x\n")
                .commands
                .is_empty()
        );
        assert!(
            hook_commands("hooks:\n  - command: ''\n")
                .commands
                .is_empty()
        );
    }

    #[test]
    fn a_plain_command_keeps_its_braces_and_commas() {
        let sh = "sh ${CLAUDE_PLUGIN_ROOT}/a.sh";
        assert_eq!(hook(&format!("        - command: {sh}")), [sh]);
        let both = r#"sh "${CLAUDE_PLUGIN_ROOT}/a.sh" x, y; sh b.sh || true"#;
        assert_eq!(hook(&format!("        - command: {both}")), [both]);
        assert_eq!(
            hook("        - command: f() { sh a.sh; }; f"),
            ["f() { sh a.sh; }; f"]
        );
    }

    #[test]
    fn a_command_in_a_map_on_one_line_ends_with_its_part() {
        let map = |inside: &str| hook(&format!("        - {{{inside}}}"));
        assert_eq!(map("command: sh ${A}/a.sh, timeout: 5"), ["sh ${A}/a.sh"]);
        assert_eq!(
            map("type: command, command: sh ${A,,}/a.sh"),
            ["sh ${A,,}/a.sh"]
        );
        assert_eq!(map("\"command\":\"sh a.sh\",\"timeout\":5"), ["sh a.sh"]);
        assert_eq!(
            map("command: sh a.sh}, {command: sh b.sh"),
            ["sh a.sh", "sh b.sh"]
        );
    }

    #[test]
    fn a_map_over_several_lines_gives_its_command_without_its_end() {
        let map =
            "        - {type: command,\n           command: sh ${A}/a.sh,\n           timeout: 5}";
        assert_eq!(hook(map), ["sh ${A}/a.sh"]);
        assert_eq!(
            hook("        - {type: command,\n           command: sh a.sh}"),
            ["sh a.sh"]
        );
    }

    #[test]
    fn a_quoted_command_is_read_to_its_own_end() {
        let one = |value: &str| hook(&format!("        - command: {value}"));
        assert_eq!(one("'echo ''a''; sh b.sh' # why"), ["echo 'a'; sh b.sh"]);
        assert_eq!(
            one(r#""echo \\ \"a\"; sh b.sh""#),
            [r#"echo \ "a"; sh b.sh"#]
        );
        assert_eq!(
            one(r#""\x73h \u0061.sh\nsh\tb.sh\ \U00000063""#),
            ["sh a.sh\nsh\tb.shc"]
        );
        assert_eq!(one("\"sh\n            a.sh\""), ["sh a.sh"]);
        assert_eq!(one("'sh\n\n            a.sh'"), ["sh\na.sh"]);
        assert_eq!(one("\"sh a.sh"), ["\"sh a.sh"]);
    }

    #[test]
    fn a_command_goes_on_in_the_lines_further_in() {
        assert_eq!(
            hook("        - command: sh\n            a.sh\n          timeout: 5"),
            ["sh a.sh"]
        );
        assert_eq!(
            hook("        - command:\n            sh a.sh\n          timeout: 5"),
            ["sh a.sh"]
        );
        assert_eq!(
            hook("        - command: >-\n            sh\n            a.sh\n          timeout: 5"),
            ["sh\na.sh", "sh a.sh"]
        );
        assert_eq!(
            hook("        - command: |\n            sh a.sh\n          timeout: 5"),
            ["sh a.sh"]
        );
    }

    #[test]
    fn a_key_is_found_quoted_spaced_and_before_a_tag() {
        for key in [
            "\"command\":",
            "'command':",
            "command :",
            "command: !!str",
            "command: &a",
        ] {
            assert_eq!(
                hook(&format!("        - {key} sh a.sh")),
                ["sh a.sh"],
                "{key}"
            );
        }
        assert!(hook("        - mycommand: sh a.sh").is_empty());
    }

    #[test]
    fn values_inside_one_another_are_read_for_so_long_and_told_of() {
        let one_line = format!("hooks: {}", "command: a ".repeat(20_000));
        let unclosed = format!("hooks:\n{}", "  - command: \"a\n".repeat(20_000));
        let further: String = (1..1200).map(|n| " ".repeat(n) + "command: a\n").collect();
        let further = format!("hooks:\n{further}");
        for header in [&one_line, &further] {
            assert!(hook_commands(header).cut);
        }
        assert_eq!(hook_commands(&unclosed).commands.len(), 20_000);
        let honest = format!("hooks:\n{}", "  - command: sh a.sh\n".repeat(20_000));
        let honest = hook_commands(&honest);
        assert_eq!((honest.commands.len(), honest.cut), (20_000, false));
    }
}
