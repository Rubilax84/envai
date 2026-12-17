//! A second view for execution rules. Keep original line numbers and never
//! show substituted values (which may come from elsewhere in the file).
use super::{
    checks::{Hit, Pattern, Text},
    rules::Checked,
};
use std::collections::HashMap;

static SET: Pattern = Pattern::new(r#"^\s*(?:export\s+)?([A-Za-z_]\w*)=(.*)$"#);
static VAR: Pattern = Pattern::new(r#""?\$(?:\{([A-Za-z_]\w*)\}|([A-Za-z_]\w*))"?"#);
static HOOK: Pattern = Pattern::new(r#""command"\s*:\s*("(?:[^"\\]|\\.)*")"#);
static HERE: Pattern = Pattern::new(r#"\b(?:sh|bash|zsh|dash|ksh)\s+(?:-s\s+)?<<-?\s*['"]?(\w+)"#);

#[derive(Default)]
struct Variables {
    values: HashMap<String, String>,
    budget: usize,
}

impl Variables {
    fn expand(&mut self, part: &str) -> String {
        let mut out = String::new();
        let mut at = 0;
        if part.contains('$') {
            for caps in VAR.regex().captures_iter(part) {
                let m = caps.get(0).unwrap();
                let name = caps.get(1).or_else(|| caps.get(2)).unwrap().as_str();
                if let Some(value) = self.values.get(name)
                    && value.len() <= self.budget
                {
                    self.budget -= value.len();
                    out.push_str(&part[at..m.start()]);
                    out.push_str(value);
                    at = m.end();
                }
            }
        }
        out.push_str(&part[at..]);
        if out.contains('=') && SET.regex().is_match(&out) {
            let parsed = super::shell::parse(&out);
            if let Some(words) = parsed.commands.first() {
                for word in words.iter().skip_while(|w| w.text == "export") {
                    let Some((key, value)) = word.text.split_once('=') else {
                        break;
                    };
                    if value.len() <= 2048
                        && (self.values.len() < 128 || self.values.contains_key(key))
                    {
                        self.values.insert(key.to_owned(), value.to_owned());
                    } else {
                        self.values.remove(key);
                    }
                }
            }
        }
        out
    }
}

fn reconstructed(text: &Text) -> Option<String> {
    if !text.clean.contains(['$', '|', '&', '\\', '<', '"']) {
        return None;
    }
    let mut vars = Variables {
        budget: text.clean.len() + 8192,
        ..Default::default()
    };
    let mut end = None;
    let mut out = String::new();
    let mut skipped = 0;
    for line in text.clean.lines() {
        let hook = line
            .contains("\"command\"")
            .then(|| HOOK.regex().captures(line))
            .flatten()
            .and_then(|c| serde_json::from_str::<String>(&c[1]).ok());
        let line = hook.as_deref().unwrap_or(line).trim_end();
        if end.as_deref() == Some(line.trim()) {
            end = None;
        } else if end.is_some() {
            out.push_str("eval ");
        } else if line.contains("<<")
            && let Some(c) = HERE.regex().captures(line)
        {
            end = Some(c[1].to_owned());
        }
        let slash = line.strip_suffix('\\');
        let body = slash.unwrap_or(line);
        if body.trim_start().starts_with('#') || body.is_empty() {
            if skipped != 0 {
                skipped += 1;
                continue;
            }
            out.push_str(body);
        } else {
            for (i, part) in body.split(';').enumerate() {
                if i > 0 {
                    out.push(';');
                }
                for (j, segment) in part.split("&&").enumerate() {
                    if j > 0 {
                        out.push_str("&&");
                    }
                    out.push_str(&vars.expand(segment).replace('\n', ";"));
                }
            }
            if slash.is_some()
                || body.ends_with("&&")
                || (body.ends_with('|') && !body.starts_with('|'))
            {
                if slash.is_none() {
                    out.push(' ');
                }
                skipped += 1;
                continue;
            }
        }
        out.extend(std::iter::repeat_n('\n', skipped + 1));
        skipped = 0;
    }
    (out.trim_end() != text.clean.trim_end()).then_some(out)
}

pub struct Commands(Option<(String, String)>);

impl Commands {
    pub fn new(text: &Text) -> Self {
        Self(reconstructed(text).map(|clean| {
            let lower = clean.to_ascii_lowercase();
            (clean, lower)
        }))
    }

    pub fn find(&self, checked: &Checked, text: &Text) -> Vec<Hit> {
        let mut hits = checked.check.find(text);
        if matches!(
            checked.rule.id,
            "fetch-run" | "fetch-subshell" | "fetch-then-run" | "decode-run" | "archive-run"
        ) && let Some((clean, lower)) = &self.0
        {
            let more = checked.check.find(&Text {
                clean,
                lower,
                ..*text
            });
            let mut lines = text.raw.lines().enumerate();
            for mut hit in more {
                if let Some((_, line)) = lines.find(|(i, _)| *i + 1 == hit.line) {
                    hit.excerpt = line.chars().take(120).collect();
                    hits.push(hit);
                }
            }
            hits.sort_by_key(|hit| hit.line);
            hits.dedup_by_key(|hit| hit.line);
        }
        hits
    }
}
