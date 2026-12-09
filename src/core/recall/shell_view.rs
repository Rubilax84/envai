//! A shell call as recall shows it when the agent gave no description: the
//! program and its first few words up to the first flag, assignment or
//! quoted word, never the script. A whole command line is where a pasted
//! key, the value of a password switch or a heredoc body lives.
//!
//! Words are split as the shell splits them: a quote holds its blanks, so a
//! leading `NAME="a b c"` is left out whole. A quote never closed leaves
//! nothing that can be told from a value, so nothing is shown.

use serde_json::Value;

use super::entry::masked_cut;

/// How many words of the first line are shown, the program included.
const SHORT_WORDS: usize = 4;
const SHORT_BYTES: usize = 80;
/// Said after a short form that left something out.
const CUT: &str = " …";
const SHELLS: &[&str] = &["bash", "sh", "zsh", "dash", "fish"];

/// The command a shell call ran: `command` or `cmd`, a string or its words.
pub(super) fn command(fields: &Value) -> String {
    match fields.get("command").or_else(|| fields.get("cmd")) {
        Some(Value::String(line)) => line.clone(),
        Some(Value::Array(words)) => words
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" "),
        _ => String::new(),
    }
}

/// `bash -lc 'script'` as its script's program and the words after it up
/// to a flag or an assignment (what may carry a value), leading `NAME=value`
/// and `env` left out, marked when anything more was there.
pub(super) fn short(command: &str) -> String {
    let Some(FirstLine { words, more_lines }) = first_line(unwrapped(command)) else {
        return String::new();
    };
    let words: Vec<&str> = words
        .into_iter()
        .skip_while(|word| *word == "env" || is_assignment(word))
        .collect();
    let plain = match words.split_first() {
        Some((_, rest)) => 1 + rest.iter().take_while(|word| !carries_value(word)).count(),
        None => 0,
    };
    let shown = plain.min(SHORT_WORDS);
    let joined = words[..shown].join(" ");
    let (kept, cut) = masked_cut(&joined, SHORT_BYTES);
    match words.len() > shown || cut || more_lines {
        true => format!("{kept}{CUT}"),
        false => kept,
    }
}

/// The words of a script's first line, and whether more lines follow it.
struct FirstLine<'a> {
    words: Vec<&'a str>,
    more_lines: bool,
}

/// Splits the script's first line into words at blanks outside quotes; a
/// quote, and a line break inside one, is part of its word, and so is what
/// `\` escapes outside single quotes; `\` before a line break goes on to
/// the next line. None when a quote is never closed.
fn first_line(script: &str) -> Option<FirstLine<'_>> {
    let bytes = script.as_bytes();
    let mut words = Vec::new();
    let mut start = None;
    let mut quote = None;
    let mut pos = 0;
    while pos < bytes.len() {
        let b = bytes[pos];
        match quote {
            Some(open) if b == open => quote = None,
            Some(b'"') if b == b'\\' => pos += 1,
            Some(_) => {}
            None if b == b'\n' => break,
            None if b.is_ascii_whitespace() || continues_the_line(bytes, pos) => {
                if let Some(from) = start.take() {
                    words.push(&script[from..pos]);
                }
                pos += usize::from(b == b'\\');
            }
            None => {
                start.get_or_insert(pos);
                match b {
                    b'\'' | b'"' => quote = Some(b),
                    b'\\' => pos += 1,
                    _ => {}
                }
            }
        }
        pos += 1;
    }
    if quote.is_some() {
        return None;
    }
    let end = pos.min(bytes.len());
    if let Some(from) = start {
        words.push(&script[from..end]);
    }
    let more_lines = end + 1 < bytes.len();
    Some(FirstLine { words, more_lines })
}

/// `\` before a line break: the line goes on, the break is a blank.
fn continues_the_line(bytes: &[u8], pos: usize) -> bool {
    bytes[pos] == b'\\' && bytes.get(pos + 1) == Some(&b'\n')
}

/// The script of `<shell> -c <script>` (any flags holding `c`), one pair of
/// quotes around it taken off; any other command as it is.
pub(super) fn unwrapped(command: &str) -> &str {
    let text = command.trim_start();
    let mut words = text.splitn(3, char::is_whitespace);
    let (Some(program), Some(flags), Some(rest)) = (words.next(), words.next(), words.next())
    else {
        return text;
    };
    let shell = SHELLS.contains(&program.rsplit('/').next().unwrap_or(program));
    if !shell || !flags.starts_with('-') || !flags.contains('c') {
        return text;
    }
    let rest = rest.trim();
    ['\'', '"']
        .iter()
        .find_map(|&quote| rest.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or(rest)
}

/// A flag (`-p`, `--token=x`), anything holding `=`, or a quoted word:
/// where a value starts.
fn carries_value(word: &str) -> bool {
    word.starts_with('-') || word.contains(['=', '"', '\''])
}

/// `NAME=value`, a variable set for the command that follows.
pub(super) fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_command_is_read_from_a_string_or_its_words() {
        assert_eq!(command(&json!({ "command": "ls -la" })), "ls -la");
        assert_eq!(command(&json!({ "cmd": ["git", "status"] })), "git status");
        assert_eq!(
            command(&json!({ "command": ["bash", "-lc", 1] })),
            "bash -lc"
        );
        assert_eq!(command(&json!({ "path": "x" })), "");
    }

    #[test]
    fn shows_the_program_and_first_words_and_marks_a_cut() {
        assert_eq!(short("git status"), "git status");
        assert_eq!(short("rg ledger src tests docs"), "rg ledger src tests …");
        assert_eq!(short("cat <<EOF > a\nbody_line\nEOF"), "cat <<EOF > a …");
        assert_eq!(
            short(&format!("echo {}", "x".repeat(100))).len(),
            SHORT_BYTES + CUT.len()
        );
        assert_eq!(short(""), "");
    }

    #[test]
    fn stops_at_the_first_flag_or_assignment() {
        assert_eq!(
            short("cargo test --workspace -- --nocapture"),
            "cargo test …"
        );
        assert_eq!(short("mysql -uroot -phunter2 app"), "mysql …");
        assert_eq!(short("docker login -p hunter2"), "docker login …");
        assert_eq!(short("export TOKEN=hunter2"), "export …");
        assert_eq!(short("-x y"), "-x y");
    }

    #[test]
    fn leaves_out_assignments_env_and_the_shell_wrapper() {
        assert_eq!(short("TOKEN=abc env DEBUG=1 make deploy"), "make deploy");
        assert_eq!(short("bash -lc 'rg lease src'"), "rg lease src");
        assert_eq!(short("/bin/zsh -c \"make\""), "make");
        assert_eq!(short("bash -l script.sh now"), "bash …");
        assert_eq!(short("python -c print"), "python …");
        assert_eq!(short("bash -lc"), "bash …");
        assert_eq!(short("=x 1=y run"), "=x …");
    }

    #[test]
    fn an_assignment_is_left_out_whole_however_its_value_is_quoted() {
        for (command, shown) in [
            (
                "MYSQL_PWD=\"correct horse battery staple\" mysql -u root shop",
                "mysql …",
            ),
            (
                "bash -lc 'TOKEN=\"my little pony secret\" curl -s https://x'",
                "curl …",
            ),
            (
                "API_KEY='zebra moon river' ./deploy.sh prod",
                "./deploy.sh prod",
            ),
            (
                "FOO=\"a b\" BAR='c d' env BAZ=\"e f\" prog arg1 arg2",
                "prog arg1 arg2",
            ),
            ("TOKEN=a\\ b\\ c run now", "run now"),
            ("PW=\"a \\\" b\" run", "run"),
            ("PW=\"one\ntwo\" make", "make"),
            ("PW=x \\\nmake", "make"),
        ] {
            assert_eq!(short(command), shown, "{command}");
        }
    }

    #[test]
    fn stops_at_a_quoted_word_and_shows_nothing_when_a_quote_never_closes() {
        assert_eq!(short("echo \"the password is x\" > notes.txt"), "echo …");
        assert_eq!(short("git commit -m \"one\ntwo\""), "git commit …");
        assert_eq!(short("echo \"never closed"), "");
        assert_eq!(short("PW='abc def run"), "");
        assert_eq!(short("echo it\\'s fine"), "echo …");
    }

    #[test]
    fn a_secret_is_masked_before_the_words_are_cut() {
        let filler = "p".repeat(55);
        let command = format!(
            "deploytool {filler} {key}",
            key = concat!("sk_live_", "51NabcdEFGHijklMNOPqrstUVWX")
        );
        assert_eq!(short(&command), format!("deploytool {filler} [masked]"));
    }
}
