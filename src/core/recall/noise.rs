//! What a transcript holds that is not the conversation itself, for every
//! format: tagged blocks an agent injects into user turns, and recall's own
//! calls, whose output would only find the search that printed it.

/// Removes every `<tag ...>...</tag>` block of the given tags.
pub(super) fn strip_tags(text: &str, tags: &[&str]) -> String {
    let mut current = text.to_owned();
    for tag in tags {
        current = remove_tag_blocks(&current, tag);
    }
    current
}

/// Whether the first line of a shell command runs `envai recall` (or
/// `codeglance recall`, or `$VAR recall`).
pub(super) fn is_recall(command: &str) -> bool {
    let Some(first) = command.lines().next() else {
        return false;
    };
    first
        .split([';', '|'])
        .flat_map(|segment| segment.split("&&"))
        .any(|segment| {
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

fn is_recall_program(token: &str) -> bool {
    token.starts_with('$') || matches!(token.rsplit('/').next(), Some("envai" | "codeglance"))
}

fn remove_tag_blocks(text: &str, tag: &str) -> String {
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
        rest = match body.find(&close) {
            Some(end) => &body[end + close.len()..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}
