//! The commands a page shows as code, which an agent reading it may run:
//! each inline code span, and each line of a fenced block written for a
//! shell (no language, or `sh`, `bash`, `zsh`, `shell`, `console`,
//! `terminal`). A prompt (`$ `, `% `, `> `) before a command is taken off.

/// The languages of a fenced block whose lines are commands.
const SHELLS: [&str; 7] = ["", "sh", "bash", "zsh", "shell", "console", "terminal"];
/// What a page shows before a command, as a prompt.
const PROMPTS: [&str; 4] = ["$ ", "% ", "> ", "# "];

/// The commands `text` shows as code.
pub fn commands(text: &str) -> Vec<String> {
    let commands = code(text).into_iter().filter(|code| code.shell);
    commands
        .map(|code| unprompted(code.text).to_owned())
        .collect()
}

/// A piece of code a page shows: a code span, or a line of a fenced block.
#[derive(Debug, PartialEq, Eq)]
pub struct Code<'a> {
    /// Where it starts in the page.
    pub at: usize,
    pub text: &'a str,
    /// A span, or a line of a block written for a shell: a command.
    pub shell: bool,
}

/// Each code span of `text` and each line of its fenced blocks that is not
/// blank, where it is; the fences themselves are none.
pub fn code(text: &str) -> Vec<Code<'_>> {
    let mut found = Vec::new();
    let mut fence: Option<(&str, bool)> = None;
    let mut at = 0;
    for whole in text.split_inclusive('\n') {
        let line = whole.trim_end_matches(['\n', '\r']);
        let trimmed = line.trim_start();
        let start = at + (line.len() - trimmed.len());
        at += whole.len();
        let marker = fence_marker(trimmed);
        match (&fence, marker) {
            (Some((open, _)), Some(marker))
                if trimmed[marker.len()..].trim().is_empty() && marker.starts_with(*open) =>
            {
                fence = None;
            }
            (Some((_, shell)), _) => {
                if !trimmed.is_empty() {
                    let (text, shell) = (trimmed, *shell);
                    found.push(Code {
                        at: start,
                        text,
                        shell,
                    });
                }
            }
            (None, Some(marker)) => {
                let info = trimmed[marker.len()..].trim();
                let language = info.split([' ', '{', ',']).next().unwrap_or("");
                let shell = SHELLS.contains(&language.to_lowercase().as_str());
                fence = Some((marker, shell));
            }
            (None, None) => {
                let from = at - whole.len();
                found.extend(spans(line).map(|(offset, text)| Code {
                    at: from + offset,
                    text,
                    shell: true,
                }));
            }
        }
    }
    found
}

/// The fence a line opens or closes with: three or more of one of ` or ~.
fn fence_marker(line: &str) -> Option<&str> {
    let mark = line.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let length = line.chars().take_while(|c| *c == mark).count();
    (length >= 3).then(|| &line[..length])
}

/// The inline code spans of a line, each where it starts in the line:
/// text between runs of backticks of one length.
fn spans(line: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut done = 0;
    std::iter::from_fn(move || {
        loop {
            let rest = &line[done..];
            let start = rest.find('`')?;
            let ticks = rest[start..].chars().take_while(|c| *c == '`').count();
            let body = &rest[start + ticks..];
            let close = "`".repeat(ticks);
            let Some(end) = body.find(&close) else {
                done = line.len();
                return None;
            };
            let raw = &body[..end];
            let span = raw.trim_start();
            let from = done + start + ticks + (raw.len() - span.len());
            done += start + ticks + end + ticks;
            let span = span.trim_end();
            if !span.is_empty() {
                return Some((from, span));
            }
        }
    })
}

fn unprompted(command: &str) -> &str {
    let prompt = PROMPTS.iter().find(|prompt| command.starts_with(*prompt));
    prompt.map_or(command, |prompt| command[prompt.len()..].trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_code_and_shell_blocks_are_commands_and_other_code_is_not() {
        let page = "Run `bash a.sh` then ``sh `b`.sh`` and `` ``.\n\
            ```bash\n$ sh c.sh\n\n  node d.js\n```\n\
            ```python\nimport os\n```\n\
            ~~~\n% ruby e.rb\n~~~\n\
            ````md\n```\nnot closed by three\n````\n\
            text `unclosed\n";
        assert_eq!(
            commands(page),
            [
                "bash a.sh",
                "sh `b`.sh",
                "sh c.sh",
                "node d.js",
                "ruby e.rb"
            ]
        );
    }

    #[test]
    fn each_piece_of_code_is_found_where_it_is_and_fences_are_none() {
        let page = "a ` x ` b\r\n```py\n  y = 1\n\n```\nc ``z``\n";
        let found: Vec<_> = code(page)
            .into_iter()
            .map(|code| (code.at, code.text, code.shell))
            .collect();
        assert_eq!(
            found,
            [(4, "x", true), (19, "y = 1", false), (34, "z", true)]
        );
        for (at, text, _) in found {
            assert_eq!(&page[at..at + text.len()], text);
        }
    }
}
