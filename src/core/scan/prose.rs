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
    let mut found = Vec::new();
    let mut fence: Option<(String, bool)> = None;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = fence_marker(trimmed);
        match (&fence, marker) {
            (Some((open, _)), Some(marker))
                if trimmed[marker.len()..].trim().is_empty()
                    && marker.starts_with(open.as_str()) =>
            {
                fence = None;
            }
            (Some((_, shell)), _) => {
                if *shell && !trimmed.is_empty() {
                    found.push(unprompted(trimmed).to_owned());
                }
            }
            (None, Some(marker)) => {
                let info = trimmed[marker.len()..].trim();
                let language = info.split([' ', '{', ',']).next().unwrap_or("");
                fence = Some((
                    marker.to_owned(),
                    SHELLS.contains(&language.to_lowercase().as_str()),
                ));
            }
            (None, None) => found.extend(spans(line).map(|span| unprompted(span).to_owned())),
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

/// The inline code spans of a line: text between runs of backticks of one
/// length.
fn spans(line: &str) -> impl Iterator<Item = &str> {
    let mut rest = line;
    std::iter::from_fn(move || {
        loop {
            let start = rest.find('`')?;
            let ticks = rest[start..].chars().take_while(|c| *c == '`').count();
            let body = &rest[start + ticks..];
            let close = "`".repeat(ticks);
            let Some(end) = body.find(&close) else {
                rest = "";
                return None;
            };
            let span = body[..end].trim();
            rest = &body[end + ticks..];
            if !span.is_empty() {
                return Some(span);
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
}
