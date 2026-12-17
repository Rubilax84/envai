//! A command line read as a shell reads it, as far as the scan needs: its
//! simple commands, each a list of words with their quotes taken off, the
//! targets of its redirections, and the commands it runs inside `$(...)`,
//! backticks and `<(...)`. Nothing is expanded or run.

/// A word of a command, its quotes and escapes taken off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    /// Holds a pattern a shell expands (`*`, `?`, `[`) outside quotes.
    pub globbed: bool,
    /// Where the word is the target of a redirection, which way.
    pub redirect: Option<Redirect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Redirect {
    /// `< file`: read by the command.
    In,
    /// `> file`, `>> file`: written.
    Out,
    /// What only looks like a target: a descriptor (`2>&1`), a here
    /// document's end word, a here string.
    Other,
}

/// What a command line holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// Each simple command's words, in order.
    pub commands: Vec<Vec<Word>>,
    /// The commands it runs inside `$(...)`, backticks and `<(...)`, as
    /// written, to be read in their turn.
    pub inner: Vec<String>,
}

/// The simple commands of `line` and the commands inside them.
pub fn parse(line: &str) -> Parsed {
    let mut reader = Reader {
        chars: line.chars().collect(),
        at: 0,
        parsed: Parsed::default(),
        command: Vec::new(),
        word: None,
        globbed: false,
        redirect: None,
    };
    reader.run();
    reader.parsed
}

struct Reader {
    chars: Vec<char>,
    at: usize,
    parsed: Parsed,
    command: Vec<Word>,
    word: Option<String>,
    globbed: bool,
    redirect: Option<Redirect>,
}

impl Reader {
    fn run(&mut self) {
        while let Some(c) = self.next() {
            match c {
                '#' if self.word.is_none() => self.comment(),
                '\\' => match self.next() {
                    Some('\n') | None => {}
                    Some(c) => self.push(c),
                },
                '\'' => self.single_quoted(),
                '"' => self.double_quoted(),
                '`' => self.backticks(),
                '$' if self.peek() == Some('(') => self.substitution('$'),
                '<' | '>' if self.peek() == Some('(') => self.substitution(c),
                '<' | '>' => self.redirection(c),
                ';' | '&' | '|' | '\n' | '(' | ')' => self.end_command(),
                c if c.is_whitespace() => self.end_word(),
                '*' | '?' | '[' => {
                    self.globbed = true;
                    self.push(c);
                }
                c => self.push(c),
            }
        }
        self.end_command();
    }

    fn next(&mut self) -> Option<char> {
        let c = self.chars.get(self.at).copied();
        self.at += 1;
        c
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn push(&mut self, c: char) {
        self.word.get_or_insert_with(String::new).push(c);
    }

    fn push_str(&mut self, text: &str) {
        self.word.get_or_insert_with(String::new).push_str(text);
    }

    fn comment(&mut self) {
        while self.peek().is_some_and(|c| c != '\n') {
            self.at += 1;
        }
    }

    fn single_quoted(&mut self) {
        self.push_str("");
        while let Some(c) = self.next() {
            if c == '\'' {
                return;
            }
            self.push(c);
        }
    }

    /// Inside double quotes a `\` keeps only `"`, `\`, `$` and a backtick
    /// as themselves; `$(...)` and backticks still run.
    fn double_quoted(&mut self) {
        self.push_str("");
        while let Some(c) = self.next() {
            match c {
                '"' => return,
                '\\' => match self.next() {
                    Some(c @ ('"' | '\\' | '$' | '`')) => self.push(c),
                    Some('\n') | None => {}
                    Some(c) => {
                        self.push('\\');
                        self.push(c);
                    }
                },
                '`' => self.backticks(),
                '$' if self.peek() == Some('(') => self.substitution('$'),
                c => self.push(c),
            }
        }
    }

    /// `` `...` ``: kept in the word as written, its command read too.
    fn backticks(&mut self) {
        let start = self.at;
        let mut end = self.chars.len();
        while let Some(c) = self.next() {
            match c {
                '\\' => self.at += 1,
                '`' => {
                    end = self.at - 1;
                    break;
                }
                _ => {}
            }
        }
        let inner: String = self.chars[start..end.max(start)].iter().collect();
        self.push_str(&format!("`{inner}`"));
        self.parsed.inner.push(inner);
    }

    /// `$(...)`, `<(...)` or `>(...)` from the `(` on: kept in the word as
    /// written, its command read too.
    fn substitution(&mut self, mark: char) {
        self.at += 1;
        let start = self.at;
        let mut depth = 1;
        let mut quote: Option<char> = None;
        while let Some(c) = self.next() {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (Some('"'), '\\') => self.at += 1,
                (Some(_), _) => {}
                (None, '\'' | '"') => quote = Some(c),
                (None, '\\') => self.at += 1,
                (None, '(') => depth += 1,
                (None, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = match depth {
            0 => self.at - 1,
            _ => self.chars.len(),
        };
        let inner: String = self.chars[start..end.max(start)].iter().collect();
        self.push_str(&format!("{mark}({inner})"));
        self.parsed.inner.push(inner);
    }

    /// `<`, `>` and what follows them: a descriptor before (`2>`) is no
    /// word, and the word after is the target.
    fn redirection(&mut self, first: char) {
        if self
            .word
            .as_deref()
            .is_some_and(|word| word.chars().all(|c| c.is_ascii_digit()))
        {
            self.word = None;
        }
        self.end_word();
        let mut operator = String::from(first);
        while let Some(c) = self
            .peek()
            .filter(|c| matches!(c, '<' | '>' | '&' | '|' | '-'))
        {
            operator.push(c);
            self.at += 1;
        }
        self.redirect = Some(match operator.as_str() {
            "<" | "<>" => Redirect::In,
            ">" | ">>" | ">|" | "&>" | "&>>" => Redirect::Out,
            _ => Redirect::Other,
        });
    }

    fn end_word(&mut self) {
        let Some(text) = self.word.take() else {
            return;
        };
        self.command.push(Word {
            text,
            globbed: std::mem::take(&mut self.globbed),
            redirect: self.redirect.take(),
        });
    }

    fn end_command(&mut self) {
        self.end_word();
        self.redirect = None;
        if !self.command.is_empty() {
            let command = std::mem::take(&mut self.command);
            self.parsed.commands.push(command);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<Vec<String>> {
        let parsed = parse(line);
        let each = parsed.commands.iter();
        each.map(|command| command.iter().map(|w| w.text.clone()).collect())
            .collect()
    }

    #[test]
    fn commands_are_split_where_a_shell_splits_them() {
        assert_eq!(
            words("a b; c && d || e | f & g\nh (i) # j k"),
            [
                vec!["a", "b"],
                vec!["c"],
                vec!["d"],
                vec!["e"],
                vec!["f"],
                vec!["g"],
                vec!["h"],
                vec!["i"]
            ]
        );
    }

    #[test]
    fn quotes_join_a_word_and_escapes_keep_a_character() {
        assert_eq!(
            words(
                r#"sh "a b"'c d'e\ f "\"q\"" '\x' "\x" a\
b"#
            ),
            [vec!["sh", "a bc de f", "\"q\"", "\\x", "\\x", "ab"]]
        );
        assert_eq!(words("echo ''"), [vec!["echo", ""]], "an empty word");
        assert_eq!(words("a#b"), [vec!["a#b"]], "no comment inside a word");
    }

    #[test]
    fn what_runs_inside_a_command_is_kept_whole_and_read_too() {
        let parsed =
            parse(r#"source "$(dirname "$0")/lib.sh"; x `bash a.sh` <(curl y) $(echo (z))"#);
        let texts: Vec<Vec<&str>> = parsed
            .commands
            .iter()
            .map(|c| c.iter().map(|w| w.text.as_str()).collect())
            .collect();
        assert_eq!(texts[0], ["source", r#"$(dirname "$0")/lib.sh"#]);
        assert_eq!(texts[1], ["x", "`bash a.sh`", "<(curl y)", "$(echo (z))"]);
        assert_eq!(
            parsed.inner,
            [r#"dirname "$0""#, "bash a.sh", "curl y", "echo (z)"]
        );
    }

    #[test]
    fn a_redirection_names_its_target_and_a_descriptor_is_no_word() {
        let parsed = parse("bash < in.sh > out 2>&1 2>>err <<EOF");
        let found: Vec<(&str, Option<Redirect>)> = parsed.commands[0]
            .iter()
            .map(|w| (w.text.as_str(), w.redirect))
            .collect();
        assert_eq!(
            found,
            [
                ("bash", None),
                ("in.sh", Some(Redirect::In)),
                ("out", Some(Redirect::Out)),
                ("1", Some(Redirect::Other)),
                ("err", Some(Redirect::Out)),
                ("EOF", Some(Redirect::Other)),
            ]
        );
    }

    #[test]
    fn a_pattern_outside_quotes_is_globbed_and_inside_is_not() {
        let parsed = parse("sh x.s[h] 'y*' z?");
        let globbed: Vec<bool> = parsed.commands[0].iter().map(|w| w.globbed).collect();
        assert_eq!(globbed, [false, true, false, true]);
    }

    #[test]
    fn an_unclosed_quote_or_substitution_ends_with_the_line() {
        assert_eq!(words("sh 'a b"), [vec!["sh", "a b"]]);
        let parsed = parse("x $(y");
        assert_eq!(parsed.inner, ["y"]);
        assert_eq!(parse("x `y").inner, ["y"]);
    }
}
