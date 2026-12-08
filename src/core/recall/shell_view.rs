//! A shell call as recall shows it when the agent gave no description: the
//! program and its first few words up to the first flag or assignment, never
//! the script. A whole command line is where a pasted key, the value of a
//! password switch or a heredoc body lives.

use serde_json::Value;

use super::entry::cut_bytes;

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
    let script = unwrapped(command);
    let mut lines = script.lines();
    let first = lines.next().unwrap_or_default();
    let words: Vec<&str> = first
        .split_whitespace()
        .skip_while(|word| *word == "env" || is_assignment(word))
        .collect();
    let plain = match words.split_first() {
        Some((_, rest)) => 1 + rest.iter().take_while(|word| !carries_value(word)).count(),
        None => 0,
    };
    let shown = plain.min(SHORT_WORDS);
    let joined = words[..shown].join(" ");
    let kept = cut_bytes(&joined, SHORT_BYTES);
    let more = words.len() > shown || kept.len() < joined.len() || lines.next().is_some();
    match more {
        true => format!("{kept}{CUT}"),
        false => kept.to_owned(),
    }
}

/// The script of `<shell> -c <script>` (any flags holding `c`), one pair of
/// quotes around it taken off; any other command as it is.
fn unwrapped(command: &str) -> &str {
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

/// A flag (`-p`, `--token=x`) or anything holding `=`: where a value starts.
fn carries_value(word: &str) -> bool {
    word.starts_with('-') || word.contains('=')
}

/// `NAME=value`, a variable set for the command that follows.
fn is_assignment(word: &str) -> bool {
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
}
