//! What a transcript holds that is not the conversation itself, for every
//! format: tagged blocks an agent injects into user turns, and recall's own
//! calls, whose output would only find the search that printed it.

/// Removes every `<tag ...>...</tag>` block of the given tags.
pub(super) fn strip_tags(text: &str, tags: &[&str]) -> String {
    let mut current = text.to_owned();
    for tag in tags {
        current = replace_tag_blocks(&current, tag, |_| String::new());
    }
    current
}

/// Whether the first line of a shell command runs `envai recall` (or
/// `codeglance recall`, or `$VAR recall`).
pub(super) fn is_recall(command: &str) -> bool {
    first_line_parts(command).any(|segment| {
        let mut prev: Option<&str> = None;
        for token in segment.split_whitespace() {
            if token == "recall" && prev.is_some_and(is_recall_program) {
                return true;
            }
            prev = Some(token);
        }
        false
    })
}

/// The parts of a shell command's first line between `;`, `|` and `&&`:
/// the commands it runs, never a heredoc's body or a script's later lines.
pub(super) fn first_line_parts(command: &str) -> impl Iterator<Item = &str> {
    command
        .lines()
        .next()
        .into_iter()
        .flat_map(|first| first.split([';', '|']))
        .flat_map(|segment| segment.split("&&"))
}

fn is_recall_program(token: &str) -> bool {
    token.starts_with('$') || matches!(token.rsplit('/').next(), Some("envai" | "codeglance"))
}

/// Every `<tag ...>body</tag>` block of `tag` as `shown(body)`; a block
/// never closed runs to the end.
pub(super) fn replace_tag_blocks(text: &str, tag: &str, shown: impl Fn(&str) -> String) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(&open) {
        let after_open = &rest[start + open.len()..];
        let valid_open = after_open
            .as_bytes()
            .first()
            .is_some_and(|&b| b == b'>' || b.is_ascii_whitespace());
        if !valid_open {
            let step = start + open.len();
            out.push_str(&rest[..step]);
            rest = &rest[step..];
            continue;
        }
        let Some(gt) = after_open.find('>') else {
            break;
        };
        let body = &after_open[gt + 1..];
        out.push_str(&rest[..start]);
        let (inside, after) = match body.find(&close) {
            Some(end) => (&body[..end], &body[end + close.len()..]),
            None => (body, ""),
        };
        out.push_str(&shown(inside));
        rest = after;
    }
    out.push_str(rest);
    out
}
