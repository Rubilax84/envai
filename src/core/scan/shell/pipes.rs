//! What feeds what in a command line: whose output each command is given,
//! by a pipe or as a part of a group that is (`(a; b) | { c; d; }`). Told of
//! the words and the separators in order, by the blocks they stand in, and
//! of a block that proves to be none: what was in it is joined after all.
//! Each command's output is handed on once, so a line is gone through once,
//! however its groups lie in one another.

use super::blocks::{Written, is_reserved};

/// Words that start a group, and leave the next one the first of a command.
const OPEN: [&str; 4] = ["{", "if", "while", "until"];
/// Those after which something else stands first.
const OPEN_WITH: [&str; 4] = ["for", "case", "select", "function"];
const CLOSE: [&str; 4] = ["}", "fi", "done", "esac"];

/// Whether `word` ends a group.
pub fn is_closing(word: &str) -> bool {
    CLOSE.contains(&word)
}

/// How a command is joined to others, by the numbers of the pipes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Pipe {
    /// Where its output goes: with what else goes there, in order.
    pub into: Option<usize>,
    /// What it is fed by.
    pub from: Option<usize>,
}

impl Pipe {
    /// The same in a line that has `more` pipes before.
    pub(super) fn after(self, more: usize) -> Self {
        Self {
            into: self.into.map(|pipe| pipe + more),
            from: self.from.map(|pipe| pipe + more),
        }
    }
}

/// A number none of `pipes` has, nor any after it.
pub(super) fn past(pipes: &[Pipe]) -> usize {
    let numbers = pipes.iter().flat_map(|pipe| [pipe.into, pipe.from]);
    numbers.flatten().max().map_or(0, |last| last + 1)
}

/// What was read of a line, as far as it joins commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// A word that starts a group, and whether a command starts after it.
    Opens(bool),
    Closes,
    Reserved,
    /// Any other word.
    Word,
    /// A command ended.
    Command,
    /// One that is a part of a condition, a sum or a pattern.
    Value,
    Pipe,
    Open,
    Close,
    /// Any other separator.
    Over,
}

impl Read {
    fn word(text: &str) -> Self {
        match text {
            text if OPEN.contains(&text) => Self::Opens(true),
            text if OPEN_WITH.contains(&text) => Self::Opens(false),
            text if is_closing(text) => Self::Closes,
            text if is_reserved(text) => Self::Reserved,
            _ => Self::Word,
        }
    }
}

/// What was read, until all blocks are known for what they are.
#[derive(Debug, Default)]
pub(super) struct Pipes {
    read: Vec<Read>,
    /// Where the block open now starts.
    block: Option<usize>,
}

impl Pipes {
    pub fn word(&mut self, text: &str, written: Written) {
        let word = match written {
            // What a group reads is written after its end.
            Written::Target => return,
            Written::Quoted => Read::Word,
            Written::Plain => Read::word(text),
        };
        // Of words that say nothing one is enough.
        if word != Read::Word || self.read.last() != Some(&Read::Word) {
            self.read.push(word);
        }
    }

    /// The command read now ended, and is kept.
    pub fn ended(&mut self) {
        self.read.push(Read::Command);
    }

    /// A separator, `alone` where the same does not stand beside it.
    pub fn mark(&mut self, c: char, alone: bool) {
        self.read.push(match c {
            '|' if alone => Read::Pipe,
            '(' => Read::Open,
            ')' => Read::Close,
            _ => Read::Over,
        });
    }

    /// What follows is a block that holds no commands, as it seems.
    pub fn block(&mut self) {
        self.block = Some(self.read.len());
    }

    /// The block ended, and was one.
    pub fn held(&mut self) {
        let Some(start) = self.block.take() else {
            return;
        };
        let block = &self.read[start.min(self.read.len())..];
        let commands = block.iter().filter(|read| **read == Read::Command).count();
        self.read.truncate(start);
        self.read.extend(std::iter::repeat_n(Read::Value, commands));
    }

    /// The block was none.
    pub fn undone(&mut self) {
        self.block = None;
    }

    /// How each command is joined to others.
    pub fn finish(self) -> Vec<Pipe> {
        let mut joins = Joins::new();
        for read in self.read {
            joins.read(read);
        }
        joins.all
    }
}

#[derive(Debug)]
struct Group {
    /// How many outputs were open before it.
    outputs: usize,
    /// What its commands are fed by.
    fed: usize,
}

/// The commands of a line as they are joined, one after another.
#[derive(Debug)]
struct Joins {
    /// Of each command ended so far.
    all: Vec<Pipe>,
    /// The commands whose output goes nowhere yet.
    open: Vec<usize>,
    /// The first of `open` that a pipe here would take.
    left: usize,
    groups: Vec<Group>,
    /// The pipe whose other end is still to come.
    pending: Option<usize>,
    /// The next word is the first of a command.
    first: bool,
    /// What fed the group that ended just now: only redirections of it
    /// were read since.
    closed: Option<usize>,
    /// How many pipes there are.
    count: usize,
}

impl Joins {
    fn new() -> Self {
        Self {
            all: Vec::new(),
            open: Vec::new(),
            left: 0,
            groups: Vec::new(),
            pending: None,
            first: true,
            closed: None,
            count: 0,
        }
    }

    fn read(&mut self, read: Read) {
        match read {
            Read::Opens(_) | Read::Closes | Read::Reserved | Read::Word => self.word(read),
            Read::Command => self.command(),
            Read::Value => {
                self.all.push(Pipe::default());
                self.first = true;
            }
            Read::Pipe => self.pipe(),
            Read::Open => {
                self.group();
                self.closed = None;
            }
            Read::Close => self.close(),
            Read::Over => self.closed = None,
        }
    }

    fn word(&mut self, word: Read) {
        if !std::mem::take(&mut self.first) {
            return;
        }
        self.closed = None;
        match word {
            Read::Closes => self.close(),
            Read::Opens(first) => {
                self.group();
                self.first = first;
            }
            word => self.first = word == Read::Reserved,
        }
    }

    fn command(&mut self) {
        let pipe = match self.closed.take() {
            // The end of a group and its redirections: what these read is
            // what the group is fed.
            Some(fed) => Pipe {
                into: Some(fed),
                from: None,
            },
            None => {
                self.left = self.open.len();
                self.open.push(self.all.len());
                let around = self.groups.last().map(|group| group.fed);
                Pipe {
                    into: None,
                    from: self.pending.take().or(around),
                }
            }
        };
        self.all.push(pipe);
        self.first = true;
    }

    fn pipe(&mut self) {
        let pipe = self.next();
        for at in self.open.drain(self.left..) {
            self.all[at].into = Some(pipe);
        }
        self.pending = Some(pipe);
        self.closed = None;
    }

    fn group(&mut self) {
        let around = self.groups.last().map(|group| group.fed);
        let fed = self.pending.take().or(around);
        let fed = fed.unwrap_or_else(|| self.next());
        self.groups.push(Group {
            outputs: self.open.len(),
            fed,
        });
    }

    fn close(&mut self) {
        if let Some(group) = self.groups.pop() {
            self.left = group.outputs.min(self.open.len());
            self.closed = Some(group.fed);
        }
    }

    fn next(&mut self) -> usize {
        self.count += 1;
        self.count - 1
    }
}

#[cfg(test)]
mod tests {
    use super::super::parse;
    use super::CLOSE;

    /// For each command that is fed, its first word and those of the
    /// commands that feed it.
    fn fed(line: &str) -> Vec<String> {
        let parsed = parse(line);
        assert_eq!(parsed.commands.len(), parsed.pipes.len(), "{line}");
        let name = |at: usize| {
            let words = parsed.commands[at].iter();
            words
                .map(|word| word.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let mut found = Vec::new();
        for (at, pipe) in parsed.pipes.iter().enumerate() {
            let by = (0..parsed.pipes.len())
                .filter(|&other| pipe.from.is_some() && parsed.pipes[other].into == pipe.from);
            // The end of a group that reads nothing feeds it nothing.
            let by = by.map(name).filter(|by| !CLOSE.contains(&by.as_str()));
            let by: Vec<String> = by.collect();
            if !by.is_empty() {
                found.push(format!("{} < {}", name(at), by.join(", ")));
            }
        }
        found
    }

    #[test]
    fn a_pipe_joins_the_two_commands_beside_it() {
        for (line, joined) in [
            ("a | b", vec!["b < a"]),
            ("a |& b", vec!["b < a"]),
            ("a |\n b", vec!["b < a"]),
            ("a | b | c", vec!["b < a", "c < b"]),
            ("x; a | b; y", vec!["b < a"]),
            ("x && a | b && y", vec!["b < a"]),
            ("a || b", vec![]),
            ("a; b & c\nd", vec![]),
            ("a '|' b", vec![]),
            ("a >| b", vec![]),
            ("[[ a | b ]]", vec![]),
            ("(( a | b ))", vec![]),
            ("case x in a | b) c; esac", vec![]),
        ] {
            assert_eq!(fed(line), joined, "{line}");
        }
    }

    #[test]
    fn all_of_a_group_feeds_and_is_fed() {
        for (line, joined) in [
            ("(a; b) | c", vec!["c < a, b"]),
            ("x; { a; b; } | c", vec!["c < { a, b"]),
            // What is written to is there too, and feeds nothing.
            ("(a; b) 2>1 | c", vec!["a < 1", "b < 1", "c < a, b"]),
            ("a | (b; c)", vec!["b < a", "c < a"]),
            ("a | { b; (c); }", vec!["{ b < a", "c < a"]),
            ("if a; then b; fi | c", vec!["c < if a, then b"]),
            ("while a; do b; done | c", vec!["c < while a, do b"]),
            ("for a in x; do b; done | c", vec!["c < for a in x, do b"]),
            ("case x in y) b;; esac | c", vec!["c < b"]),
            ("((a | b); c) | d", vec!["b < a", "d < b, c"]),
            ("((a) | b)", vec!["b < a"]),
            ("(a || b) | c", vec!["c < a, b"]),
            ("if a; then { b; c; } | d; fi", vec!["d < then { b, c"]),
            ("{ { a; b; }; c; } | d", vec!["d < { { a, b, c"]),
            ("a | ((b); c)", vec!["b < a", "c < a"]),
            ("[[ a | b", vec!["b < [[ a"]),
            ("(( 1 )) | a", vec![]),
            ("a | [[ x ]]; b", vec!["[[ x ]] < a"]),
            ("x=(a | b)", vec!["b < a"]),
            ("x=(a b); a | b", vec!["b < a"]),
            ("a | case x in y) b;; z) c;; esac", vec!["b < a", "c < a"]),
            ("(a; (( 1 )); b) | c", vec!["c < a, b"]),
            ("function f { a; b; } | c", vec!["c < function f { a, b"]),
            ("echo { ; a | b", vec!["b < a"]),
            ("'{' ; a; '}' x | b", vec!["b < } x"]),
        ] {
            assert_eq!(fed(line), joined, "{line}");
        }
    }

    #[test]
    fn what_a_group_reads_feeds_its_commands() {
        assert_eq!(fed("{ a; } < f"), ["{ a < } f"]);
        assert_eq!(fed("(a) < f"), ["a < f"]);
        assert_eq!(fed("while a; do b; done < f").len(), 2);
        assert!(fed("(a); < f").is_empty());
        assert!(fed("(a)\nb < f").is_empty());
    }

    #[test]
    fn the_pipes_of_a_here_document_are_its_own() {
        assert_eq!(
            fed("a | sh <<E\nb | c\nE\nd | e"),
            ["sh E < a", "c < b", "e < d"]
        );
        assert_eq!(
            fed("sh <<E\nb | c\nE\nsh <<E\nd | e\nE"),
            ["c < b", "e < d"]
        );
    }

    #[test]
    fn groups_that_end_or_start_alone_are_gone_through() {
        for line in [
            "} | a",
            ") | a",
            "fi; done | a",
            "| a",
            "a | | b",
            "( { ( |",
        ] {
            let parsed = parse(line);
            assert_eq!(parsed.commands.len(), parsed.pipes.len(), "{line}");
        }
    }
}
