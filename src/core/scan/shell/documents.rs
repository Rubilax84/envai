//! The here documents of a command line (`cat <<EOF`): where the text of
//! each is, and what the program it goes to runs of it.

use super::super::script::{Script, is_make};
use super::Word;
use super::blocks::is_reserved;

/// Programs that take a here document as text or as code of their own
/// language, never as a shell's commands.
const READERS: [&str; 15] = [
    "cat", "tee", "git", "jq", "grep", "head", "tail", "sort", "wc", "tr", "python", "python3",
    "node", "ruby", "perl",
];

/// A here document whose text is still to come.
#[derive(Debug)]
struct Waiting {
    end: String,
    /// `<<-`: tabs before its lines do not count.
    tabs: bool,
    /// Its end word was quoted, so nothing in it is put in or run.
    quoted: bool,
    script: Option<Script>,
}

/// A here document, read.
#[derive(Debug)]
pub(super) struct Document {
    pub text: String,
    pub quoted: bool,
    /// How its lines run, if the program it goes to does not only read it.
    pub script: Option<Script>,
    /// How many commands were ended before its text.
    pub at: usize,
}

#[derive(Debug, Default)]
pub(super) struct Documents {
    /// Those of the command read now: the end word, `<<-`, quoted.
    named: Vec<(String, bool, bool)>,
    waiting: Vec<Waiting>,
    pub found: Vec<Document>,
}

impl Documents {
    /// The command read now has one that ends at `end`.
    pub fn name(&mut self, end: &str, tabs: bool, quoted: bool) {
        self.named.push((end.to_owned(), tabs, quoted));
    }

    /// The command those named are given to ended.
    pub fn ended(&mut self, command: &[Word]) {
        if self.named.is_empty() {
            return;
        }
        let script = runs_as(command);
        let named = self.named.drain(..);
        self.waiting
            .extend(named.map(|(end, tabs, quoted)| Waiting {
                end,
                tabs,
                quoted,
                script,
            }));
    }

    /// The texts of those waiting, from `from` on, where a line starts;
    /// `commands` were ended before. Where the last of them ends.
    pub fn take(&mut self, chars: &[char], from: usize, commands: usize) -> usize {
        let mut at = from;
        for waiting in self.waiting.drain(..) {
            let mut text = String::new();
            while at < chars.len() {
                let rest = &chars[at..];
                let length = rest.iter().position(|&c| c == '\n').unwrap_or(rest.len());
                let line: String = rest[..length].iter().collect();
                at = (at + length + 1).min(chars.len());
                let bare = match waiting.tabs {
                    true => line.trim_start_matches('\t'),
                    false => &line,
                };
                if bare == waiting.end {
                    break;
                }
                text.push_str(bare);
                text.push('\n');
            }
            self.found.push(Document {
                text,
                quoted: waiting.quoted,
                script: waiting.script,
                at: commands,
            });
        }
        at
    }
}

/// `all` with each of `texts` put before what stands at its place, in one
/// pass: a line may have as many as it has words. The places only grow.
pub(super) fn put<T>(all: Vec<T>, texts: Vec<(usize, Vec<T>)>) -> Vec<T> {
    let mut rest = all.into_iter();
    let mut whole = Vec::new();
    let mut before = 0;
    for (at, text) in texts {
        whole.extend(rest.by_ref().take(at - before));
        whole.extend(text);
        before = at;
    }
    whole.extend(rest);
    whole
}

/// How the lines `command` is fed run, unless it takes them as no shell's
/// commands. One that is not known may be a shell.
pub(super) fn runs_as(command: &[Word]) -> Option<Script> {
    let makes = |word: &Word| word.text.rsplit('/').next().is_some_and(is_make);
    match command.iter().any(makes) {
        _ if only_reads(command) => None,
        true => Some(Script::Make),
        false => Some(Script::Shell),
    }
}

fn only_reads(command: &[Word]) -> bool {
    let words = command.iter().filter(|word| word.redirect.is_none());
    let mut words = words.skip_while(|word| is_reserved(&word.text));
    words.next().is_some_and(|program| {
        READERS.contains(&program.text.as_str())
            // `git` runs what an option says (`-c alias.x='!sh'`).
            && (program.text != "git" || words.next().is_some_and(|word| word.text == "commit"))
    })
}

/// Whether a redirection's operator starts a here document, and whether
/// tabs count in it.
pub(super) fn starts(operator: &str) -> Option<bool> {
    match operator {
        "<<" => Some(false),
        "<<-" => Some(true),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::Part::{Command, Text};
    use super::super::parse;
    use super::put;

    #[test]
    fn each_text_is_put_at_its_place_in_order() {
        let texts = vec![(0, vec![1]), (2, vec![2, 3]), (2, vec![4]), (3, vec![])];
        assert_eq!(put(vec![10, 20, 30], texts), [1, 10, 20, 2, 3, 4, 30]);
        assert_eq!(put(vec![10], vec![(1, vec![1])]), [10, 1]);
        assert_eq!(put(vec![10], vec![]), [10]);
    }

    #[test]
    fn what_two_texts_run_stays_beside_the_command_each_is_given_to() {
        let parsed = parse("sh <<A; sh <<B\na `x`\nA\nb `y`\nB\nc");
        let first = parsed.commands.iter().map(|words| words[0].text.as_str());
        assert_eq!(first.collect::<Vec<_>>(), ["sh", "sh", "a", "b", "c"]);
        assert_eq!(parsed.inner, ["y", "x"]);
    }

    #[test]
    fn a_text_ends_at_its_word_past_tabs_where_they_do_not_count() {
        assert_eq!(
            parse("cat <<-E\n\ta\n\tE\nb").parts,
            [Command, Text, Command]
        );
        assert_eq!(parse("cat <<E\n\tE\nb").parts, [Command, Text, Text]);
    }

    #[test]
    fn the_lines_of_a_makefile_lose_their_signs_where_make_gets_them() {
        for (line, first) in [
            ("make -f - <<E\n\t@a b\nE", "a"),
            ("/usr/bin/gmake -f - <<E\n\t- @a b\nE", "a"),
            ("cat <<E | make -f -\n\t@a b\nE", "a"),
            ("sh <<E\n\t@a b\nE", "@a"),
            ("cat <<E | sh\n\t@a b\nE", "@a"),
            ("cat <<E > make\n\t@a b\nE", "@a"),
        ] {
            let parsed = parse(line);
            assert_eq!(parsed.commands.last().unwrap()[0].text, first, "{line}");
        }
        assert_eq!(parse("grep make <<E\na\nE").parts, [Command, Text]);
    }

    #[test]
    fn a_text_is_one_unless_it_may_be_piped_to_a_shell() {
        assert_eq!(parse("cat <<E || a\nb\nE").parts, [Command, Command, Text]);
        assert_eq!(parse("cat <<E | jq\nb\nE").parts, [Command, Command, Text]);
        assert_eq!(parse("cat <<E | a\nb\nE").parts, [Command; 3]);
    }
}
