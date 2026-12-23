//! A command line read as a shell reads it, as far as the scan needs: its
//! simple commands, each a list of words with their quotes taken off, the
//! targets of its redirections, and the commands it runs inside `$(...)`,
//! backticks and `<(...)`. Nothing is expanded or run.

mod blocks;
mod documents;
mod pipes;

use super::script::Script;
use blocks::{Blocks, Mark, Written};
pub use blocks::{Part, is_reserved};
use documents::Documents;
pub use pipes::{Pipe, is_closing};

/// The commands that test a condition: words of their own, no patterns.
const TESTS: [&str; 2] = ["[", "[["];
/// How deep `$(...)` and here documents inside one another are told apart;
/// past it a line is still read, with less care for where they end.
const DEPTH: usize = 8;

/// A word of a command, its quotes and escapes taken off.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Word {
    pub text: String,
    /// Holds a pattern a shell expands (`*`, `?`, `[`) outside quotes.
    pub globbed: bool,
    /// Where the word is the target of a redirection, which way.
    pub redirect: Option<Redirect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Redirect {
    /// `< file`: read by the command.
    In,
    /// `> file`, `>> file`: written.
    Out,
    /// `<<< text`: read by the command as it stands.
    Text,
    /// What only looks like a target: a descriptor (`2>&1`), a here
    /// document's end word.
    Other,
}

/// What a command line holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    /// Each simple command's words, in order; what stands between two
    /// separators of a condition, a pattern or a here document among them.
    pub commands: Vec<Vec<Word>>,
    /// What each of `commands` is.
    pub parts: Vec<Part>,
    /// How each of `commands` is joined to others.
    pub pipes: Vec<Pipe>,
    /// The commands it runs inside `$(...)`, backticks and `<(...)`, as
    /// written, to be read in their turn.
    pub inner: Vec<String>,
}

/// The simple commands of `line` and the commands inside them.
pub fn parse(line: &str) -> Parsed {
    parse_at(line, 0)
}

fn parse_at(line: &str, depth: usize) -> Parsed {
    let chars: Vec<char> = line.chars().collect();
    let mut reader = Reader::new(&chars, 0, depth);
    reader.run(false);
    reader.finish()
}

/// What the text of a here document runs as it is put in: `$(...)` and
/// backticks, whatever quotes are around them.
fn expansions(text: &str, depth: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut reader = Reader::new(&chars, 0, depth);
    while let Some(c) = reader.next() {
        match c {
            '\\' => reader.at += 1,
            '`' => reader.backticks(),
            '$' if reader.peek() == Some('(') => reader.substitution('$'),
            _ => {}
        }
    }
    reader.inner
}

struct Reader<'a> {
    chars: &'a [char],
    at: usize,
    /// How many `$(...)` and here documents this is inside.
    depth: usize,
    commands: Vec<Vec<Word>>,
    inner: Vec<String>,
    command: Vec<Word>,
    word: Option<String>,
    globbed: bool,
    /// The word has a quote or an escape in it, so it is no keyword.
    quoted: bool,
    redirect: Option<Target>,
    blocks: Blocks,
    documents: Documents,
    /// The last separator, and where it was.
    marked: Option<(usize, char)>,
    /// The commands something is piped to, each by its place.
    fed: Vec<usize>,
}

/// A redirection whose target is the next word.
struct Target {
    way: Redirect,
    /// It starts a here document, in which tabs may not count.
    document: Option<bool>,
}

impl<'a> Reader<'a> {
    fn new(chars: &'a [char], at: usize, depth: usize) -> Self {
        Self {
            chars,
            at,
            depth,
            commands: Vec::new(),
            inner: Vec::new(),
            command: Vec::new(),
            word: None,
            globbed: false,
            quoted: false,
            redirect: None,
            blocks: Blocks::new(),
            documents: Documents::default(),
            marked: None,
            fed: Vec::new(),
        }
    }

    /// Reads to the end, or, where `one`, to the `)` that closes the `(` it
    /// starts at. Whether it got there.
    fn run(&mut self, one: bool) -> bool {
        while let Some(c) = self.next() {
            match c {
                '#' if self.word.is_none() && !self.blocks.in_sum() => self.comment(),
                '\\' => match self.next() {
                    Some('\n') | None => {}
                    Some(c) => {
                        self.quoted = true;
                        self.push(c);
                    }
                },
                '\'' => self.single_quoted(),
                '"' => self.double_quoted(),
                '`' => self.backticks(),
                '$' if self.peek() == Some('(') => self.substitution('$'),
                '$' if self.peek() == Some('{') => self.parameter(),
                '$' if self.peek() == Some('\'') => self.escaped_quoted(),
                '<' | '>' if self.peek() == Some('(') => self.substitution(c),
                '<' | '>' if self.blocks.in_sum() => self.push(c),
                '<' | '>' => self.redirection(c),
                ';' | '&' | '|' | '\n' | '(' | ')' => {
                    self.separator(c);
                    if one && c == ')' && self.blocks.is_closed() {
                        return true;
                    }
                }
                c if c.is_whitespace() => self.end_word(),
                '*' | '?' | '[' => {
                    self.globbed = true;
                    self.push(c);
                }
                c => self.push(c),
            }
        }
        self.end_command();
        !one
    }

    /// What was read, with the here documents put where their texts stood:
    /// commands, unless all that gets them only reads them.
    fn finish(self) -> Parsed {
        // What is fed a text may be a shell, unless it is known to be none.
        let fed = self.fed.iter().map(|&at| self.commands.get(at));
        let fed =
            fed.map(|command| command.map_or(Some(Script::Shell), |it| documents::runs_as(it)));
        let fed = fed.max().flatten();
        let (parts, pipes) = self.blocks.finish();
        let mut count = pipes::past(&pipes);
        let mut parsed = Parsed {
            commands: self.commands,
            parts,
            pipes,
            inner: self.inner,
        };
        let (mut commands, mut parts) = (Vec::new(), Vec::new());
        let (mut pipes, mut inner) = (Vec::new(), Vec::new());
        for document in self.documents.found {
            let script = document.script.max(fed);
            let lines = script.unwrap_or(Script::Shell).lines(&document.text);
            let mut text = parse_at(&lines, self.depth + 1);
            if script.is_none() {
                text.parts.fill(Part::Text);
                text.inner = match document.quoted {
                    true => Vec::new(),
                    false => expansions(&document.text, self.depth + 1),
                };
            }
            let own = text.pipes.iter().map(|pipe| pipe.after(count)).collect();
            count += pipes::past(&text.pipes);
            commands.push((document.at, text.commands));
            pipes.push((document.at, own));
            parts.push((document.at, text.parts));
            inner.push(text.inner);
        }
        parsed.commands = documents::put(parsed.commands, commands);
        parsed.parts = documents::put(parsed.parts, parts);
        parsed.pipes = documents::put(parsed.pipes, pipes);
        parsed.inner.extend(inner.into_iter().rev().flatten());
        parsed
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
        self.quoted = true;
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
        self.quoted = true;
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
        self.inner.push(inner);
    }

    /// `${...}`: one word, whatever it holds (`${A%%;*}`, `${A:-b c}`).
    fn parameter(&mut self) {
        self.at += 1;
        self.push_str("${");
        let mut open = 1;
        while let Some(c) = self.next() {
            match c {
                '\\' => {
                    if let Some(c) = self.next() {
                        self.push(c);
                    }
                }
                '"' => self.double_quoted(),
                '\'' => self.single_quoted(),
                '`' => self.backticks(),
                '$' if self.peek() == Some('(') => self.substitution('$'),
                '$' if self.peek() == Some('{') => {
                    self.at += 1;
                    self.push_str("${");
                    open += 1;
                }
                '}' => {
                    self.push(c);
                    open -= 1;
                    if open == 0 {
                        return;
                    }
                }
                c => self.push(c),
            }
        }
    }

    /// `$'...'`, in which a `\'` ends nothing.
    fn escaped_quoted(&mut self) {
        self.at += 1;
        self.quoted = true;
        self.push_str("");
        while let Some(c) = self.next() {
            match c {
                '\'' => return,
                '\\' => {
                    self.push(c);
                    if let Some(c) = self.next() {
                        self.push(c);
                    }
                }
                c => self.push(c),
            }
        }
    }

    /// `$(...)`, `<(...)` or `>(...)` from the `(` on: kept in the word as
    /// written, its command read too. A sum, `$((...))`, which every shell
    /// knows, runs only what stands in `$(...)` inside it.
    fn substitution(&mut self, mark: char) {
        if mark == '>' {
            // Fed as by a pipe, to a command kept apart.
            self.fed.push(usize::MAX);
        }
        let start = self.at + 1;
        let (end, sum) = match self.depth < DEPTH {
            true => {
                let mut inside = Reader::new(self.chars, self.at, self.depth + 1);
                let end = inside.run(true).then(|| inside.at - 1);
                (end, inside.sum().filter(|_| mark == '$'))
            }
            false => (self.closing(start), None),
        };
        let end = end.unwrap_or(self.chars.len()).max(start);
        self.at = end + 1;
        let inner: String = self.chars[start.min(end)..end.min(self.chars.len())]
            .iter()
            .collect();
        self.push_str(&format!("{mark}({inner})"));
        match sum {
            Some(run) => self.inner.extend(run),
            None => self.inner.push(inner),
        }
    }

    /// What runs inside, where all that was read is a sum; `((a); (b))` only
    /// starts and ends as one.
    fn sum(self) -> Option<Vec<String>> {
        let (parts, _) = self.blocks.finish();
        let sum = parts.iter().all(|part| *part == Part::Condition);
        sum.then_some(self.inner)
    }

    /// Where the `(` before `start` is closed, by its quotes and brackets.
    fn closing(&self, start: usize) -> Option<usize> {
        let mut depth = 1;
        let mut quote: Option<char> = None;
        let mut at = start;
        while let Some(&c) = self.chars.get(at) {
            match (quote, c) {
                (Some(q), c) if c == q => quote = None,
                (None | Some('"'), '\\') => at += 1,
                (Some(_), _) => {}
                (None, '\'' | '"') => quote = Some(c),
                (None, '(') => depth += 1,
                (None, ')') => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(at);
                    }
                }
                _ => {}
            }
            at += 1;
        }
        None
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
        self.redirect = Some(Target {
            way: match operator.as_str() {
                "<" | "<>" => Redirect::In,
                ">" | ">>" | ">|" | "&>" | "&>>" => Redirect::Out,
                "<<<" => Redirect::Text,
                _ => Redirect::Other,
            },
            document: documents::starts(&operator),
        });
    }

    fn end_word(&mut self) {
        let quoted = std::mem::take(&mut self.quoted);
        let Some(text) = self.word.take() else {
            return;
        };
        let target = self.redirect.take();
        if let Some(tabs) = target.as_ref().and_then(|target| target.document) {
            self.documents.name(&text, tabs, quoted);
        }
        let written = match (&target, quoted) {
            (Some(_), _) => Written::Target,
            (None, true) => Written::Quoted,
            (None, false) => Written::Plain,
        };
        self.blocks.word(&text, self.command.is_empty(), written);
        let globbed = std::mem::take(&mut self.globbed) && !TESTS.contains(&text.as_str());
        self.command.push(Word {
            text,
            globbed,
            redirect: target.map(|target| target.way),
        });
    }

    fn end_command(&mut self) {
        self.end_word();
        self.redirect = None;
        self.documents.ended(&self.command);
        if !self.command.is_empty() {
            self.commands.push(std::mem::take(&mut self.command));
            self.blocks.ended();
        }
    }

    fn separator(&mut self, c: char) {
        let list = self
            .word
            .as_deref()
            .is_some_and(|word| !self.quoted && names_a_list(word));
        self.end_command();
        let at = self.at;
        let before = self.marked.filter(|(last, _)| last + 1 == at);
        let mark = Mark {
            c,
            before: before.map(|(_, c)| c),
            list,
            next: self.peek(),
        };
        if c == '|' && mark.before != Some('|') && mark.next != Some('|') {
            self.fed.push(self.commands.len());
        }
        self.marked = Some((at, c));
        self.blocks.mark(mark);
        if c == '\n' && self.depth < DEPTH {
            self.at = self.documents.take(self.chars, at, self.commands.len());
        }
    }
}

/// Whether `word` is a name with a `=` after it, and no more.
fn names_a_list(word: &str) -> bool {
    let name = word.strip_suffix('=');
    let name = name.map(|name| name.strip_suffix('+').unwrap_or(name));
    name.is_some_and(|name| {
        let letter = |c: char| c.is_ascii_alphanumeric() || c == '_';
        name.starts_with(|c: char| letter(c) && !c.is_ascii_digit()) && name.chars().all(letter)
    })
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
    fn a_test_of_a_condition_is_no_pattern_and_what_only_starts_like_one_is() {
        let globbed = |line: &str| -> Vec<bool> {
            let parsed = parse(line);
            parsed.commands[0].iter().map(|w| w.globbed).collect()
        };
        assert_eq!(globbed("[ -f x ]"), [false; 4]);
        assert_eq!(globbed("[[ -f x ]]"), [false; 4]);
        assert_eq!(globbed("[ -f *.sh ]"), [false, false, true, false]);
        assert_eq!(globbed("[g].sh [[g]].sh [g]"), [true; 3]);
    }

    #[test]
    fn an_unclosed_quote_or_substitution_ends_with_the_line() {
        assert_eq!(words("sh 'a b"), [vec!["sh", "a b"]]);
        let parsed = parse("x $(y");
        assert_eq!(parsed.inner, ["y"]);
        assert_eq!(parse("x `y").inner, ["y"]);
    }

    #[test]
    fn each_command_is_told_from_the_parts_of_a_block() {
        use Part::{Command, Condition, Guarded, Text};
        let parts = |line: &str| parse(line).parts;
        assert_eq!(parts("[[ a && b ]] && c"), [Command, Guarded, Command]);
        assert_eq!(parts("[[ a || b && c ]]"), [Command, Condition, Condition]);
        assert_eq!(parts("[[ a && b; c"), [Command; 3], "never closed");
        assert_eq!(parts("(( a | b )); c"), [Condition, Condition, Command]);
        assert_eq!(
            parts("case x in a|b) c;; esac; d"),
            [Command, Text, Command, Text, Command]
        );
        assert_eq!(parts("cat <<E\na\nb\nE\nc"), [Command, Text, Text, Command]);
        assert_eq!(parts("sh <<E\na\nE\nc"), [Command; 3]);
    }

    #[test]
    fn a_substitution_ends_where_a_shell_ends_it() {
        for (line, inner) in [
            ("x $(case a in a) b;; esac) c", "case a in a) b;; esac"),
            ("x $(cat <<'E'\nit's (\nE\n) c", "cat <<'E'\nit's (\nE\n"),
            ("x $(a # it's )\n) c", "a # it's )\n"),
            ("x $((1 << $(y z))) c", "y z"),
            ("x $((a); (b)) c", "(a); (b)"),
            ("x <((a)) c", "(a)"),
        ] {
            let parsed = parse(line);
            assert_eq!(parsed.inner, [inner], "{line}");
            assert_eq!(parsed.commands[0].len(), 3, "{line}");
        }
    }

    #[test]
    fn a_parameter_and_an_escaped_quote_are_one_word() {
        assert_eq!(
            words(r#"x ${A%%;*} ${A:-b ${C:-d e}} ${A:-"}"f} $'it\'s' y"#)[0].len(),
            6
        );
        assert_eq!(parse("${A:-$(b)} ${A:-`c`}").inner, ["b", "c"]);
    }

    #[test]
    fn blocks_nested_without_end_are_read_to_the_end() {
        for open in [
            "$(",
            "((",
            "[[ a || ",
            "case a in a) ",
            "a <<E\n",
            "${a:-",
            "<(",
        ] {
            let parsed = parse(&open.repeat(20_000));
            assert_eq!(parsed.commands.len(), parsed.parts.len(), "{open}");
        }
    }
}
