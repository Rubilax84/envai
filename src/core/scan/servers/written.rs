//! The text of a file of servers as it is written, some of its values
//! masked: those that may be secrets, so that it can be shown, and those a
//! rule was already given with the servers, so that nothing is told twice.
//! Each line keeps its number. What is no JSON is masked as far as it reads
//! as JSON.

use super::{MASK, URLS, masked_url};

/// The keys of a server whose values may be secrets.
const SECRETS: [&str; 2] = ["env", "headers"];
/// Those of a server the rules are given as its line, beside its addresses.
const TOLD: [&str; 5] = ["command", "args", "env", "headers", "headersHelper"];

/// An object or a list the text is in, from its top down.
#[derive(Default)]
struct Level {
    is_object: bool,
    /// The next string is a key.
    awaits_key: bool,
    /// The last key read.
    key: Option<String>,
    /// All in it may be secret.
    is_secret: bool,
}

impl Level {
    fn holds_secrets(&self) -> bool {
        self.is_secret || self.is_any(&SECRETS)
    }

    fn is_any(&self, keys: &[&str]) -> bool {
        self.key.as_deref().is_some_and(|key| keys.contains(&key))
    }
}

/// `text` with every value of an `env` or of `headers` masked, and of an
/// address what may be secret.
pub fn masked(text: &str) -> String {
    rewritten(text, |_| false)
}

/// The same, without what the servers' own lines hold; `bare` where they
/// stand with nothing around them.
pub fn untold(text: &str, bare: bool) -> String {
    rewritten(text, |levels| is_told(levels, bare))
}

/// Whether the value `levels` lead to is one of a server's own.
fn is_told(levels: &[Level], bare: bool) -> bool {
    let at = |depth: usize, keys: &[&str]| levels.get(depth).is_some_and(|it| it.is_any(keys));
    let depth = match () {
        () if bare => 1,
        () if at(0, &["mcpServers"]) => 2,
        () if at(0, &["projects"]) && at(2, &["mcpServers"]) => 4,
        () => return false,
    };
    at(depth, &TOLD) || at(depth, &URLS)
}

fn rewritten(text: &str, is_told: impl Fn(&[Level]) -> bool) -> String {
    let mut written = String::with_capacity(text.len());
    let mut levels: Vec<Level> = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let (token, after) = rest.split_at(token(rest, first));
        rest = after;
        match first {
            '{' | '[' => {
                let is_secret = levels.last().is_some_and(Level::holds_secrets);
                levels.push(Level {
                    is_object: first == '{',
                    awaits_key: first == '{',
                    key: None,
                    is_secret,
                });
            }
            '}' | ']' => drop(levels.pop()),
            ',' => {
                if let Some(level) = levels.last_mut() {
                    level.awaits_key = level.is_object;
                }
            }
            ':' => {}
            _ if first.is_whitespace() => {}
            _ => {
                if let Some(level) = levels.last_mut().filter(|level| level.awaits_key) {
                    level.awaits_key = false;
                    level.key = serde_json::from_str(token).ok();
                } else if is_told(&levels) || levels.last().is_some_and(Level::holds_secrets) {
                    written.push_str(&format!("{MASK:?}"));
                    continue;
                } else if levels.last().is_some_and(|level| level.is_any(&URLS)) {
                    let url = serde_json::from_str::<String>(token);
                    let shown = url.map_or(MASK.to_owned(), |url| masked_url(&url));
                    written.push_str(&serde_json::Value::from(shown).to_string());
                    continue;
                }
            }
        }
        written.push_str(token);
    }
    written
}

/// How long the token `text` starts with is: a sign, a string to its end or
/// that of its line, or what stands up to the next of these.
fn token(text: &str, first: char) -> usize {
    match first {
        '"' => {
            let mut is_escaped = false;
            let end = text.char_indices().skip(1).find(|&(_, c)| {
                let ends = c == '\n' || c == '"' && !is_escaped;
                is_escaped = c == '\\' && !is_escaped;
                ends
            });
            end.map_or(text.len(), |(at, c)| at + usize::from(c == '"'))
        }
        '{' | '}' | '[' | ']' | ',' | ':' => 1,
        _ if first.is_whitespace() => first.len_utf8(),
        _ => {
            let ends = |c: char| c.is_whitespace() || "{}[],:\"".contains(c);
            text.find(ends).unwrap_or(text.len())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_may_be_secret_is_masked_wherever_it_stands_and_names_are_kept() {
        for (text, shown) in [
            (r#"{"a": "b"}"#, r#"{"a": "b"}"#),
            (
                "{\"env\": {\"A\\\"\": \"x\\\"y\",\n \"B\": 12, \"C\": [1, {\"d\": null}]}, \"e\": 1}",
                "{\"env\": {\"A\\\"\": \"***\",\n \"B\": \"***\", \"C\": [\"***\", {\"d\": \"***\"}]}, \"e\": 1}",
            ),
            (r#"[{"headers": "x"}, "y"]"#, r#"[{"headers": "***"}, "y"]"#),
            (
                r#"{"\u0065nv": {"A": "x"}}"#,
                r#"{"\u0065nv": {"A": "***"}}"#,
            ),
            (
                r#"{"url": "https://u:p@h.io/m?k=v", "httpUrl": 7}"#,
                r#"{"url": "https://***@h.io/m?k=***", "httpUrl": "***"}"#,
            ),
            (
                r#"{"env": {"A": "é"}, "ключ": "é"}"#,
                r#"{"env": {"A": "***"}, "ключ": "é"}"#,
            ),
        ] {
            assert_eq!(masked(text), shown, "{text}");
        }
    }

    #[test]
    fn what_is_no_json_keeps_its_lines_and_is_masked_as_far_as_it_reads() {
        let broken = "{\"env\": {\"A\": \"open\n\"B\": \"x\"\n";
        assert_eq!(
            masked(broken),
            "{\"env\": {\"A\": \"***\"\n\"***\": \"***\"\n"
        );
        for odd in ["", "}]\",:", "# Page\n\tof text\n", "\u{FEFF}{}"] {
            assert_eq!(masked(odd), odd);
        }
    }

    #[test]
    fn what_a_servers_line_holds_is_told_and_all_else_is_not() {
        let server =
            r#"{"command": "a", "args": ["b", 1], "url": "c", "cwd": "d", "headersHelper": "e"}"#;
        let left = r#"{"command": "***", "args": ["***", "***"], "url": "***", "cwd": "d", "headersHelper": "***"}"#;
        for (around, bare) in [
            (r#"{"mcpServers": {"x": @}}"#, false),
            (r#"{"projects": {"/p": {"mcpServers": {"x": @}}}}"#, false),
            (r#"{"x": @}"#, true),
        ] {
            let text = around.replace('@', server);
            assert_eq!(untold(&text, bare), around.replace('@', left), "{around}");
        }
        for around in [
            r#"{"x": {"command": "a"}}"#,
            r#"{"note": {"x": {"command": "a"}}}"#,
            r#"{"projects": {"/p": {"note": {"x": {"command": "a"}}}}}"#,
            r#"{"mcpServers": {"x": {"note": {"command": "a"}}}}"#,
        ] {
            assert_eq!(untold(around, false), around);
        }
    }
}
