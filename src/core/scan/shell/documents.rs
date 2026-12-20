//! The here documents of a command line (`cat <<EOF`): where the text of
//! each is, and whether the program it goes to only reads it.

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
    read: bool,
}

/// A here document, read.
#[derive(Debug)]
pub(super) struct Document {
    pub text: String,
    pub quoted: bool,
    /// The program it goes to only reads it.
    pub read: bool,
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
        let read = only_reads(command);
        let named = self.named.drain(..);
        self.waiting
            .extend(named.map(|(end, tabs, quoted)| Waiting {
                end,
                tabs,
                quoted,
                read,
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
                read: waiting.read,
                at: commands,
            });
        }
        at
    }
}

/// Whether `command` takes what it is fed as no shell's commands.
pub(super) fn only_reads(command: &[Word]) -> bool {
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

    #[test]
    fn a_text_ends_at_its_word_past_tabs_where_they_do_not_count() {
        assert_eq!(
            parse("cat <<-E\n\ta\n\tE\nb").parts,
            [Command, Text, Command]
        );
        assert_eq!(parse("cat <<E\n\tE\nb").parts, [Command, Text, Text]);
    }

    #[test]
    fn a_text_is_one_unless_it_may_be_piped_to_a_shell() {
        assert_eq!(parse("cat <<E || a\nb\nE").parts, [Command, Command, Text]);
        assert_eq!(parse("cat <<E | jq\nb\nE").parts, [Command, Command, Text]);
        assert_eq!(parse("cat <<E | a\nb\nE").parts, [Command; 3]);
    }
}
