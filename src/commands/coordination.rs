//! Codeglance currently exposes its board as text. Interpret only active
//! claim rows, never history or free-form notes. No command uses board data.
use super::{app::App, codeglance};
use crate::core::{codeglance as board, recall::mask::mask, text::printable};
use anyhow::{Context, Result};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const HINT: &str = "For independent edits, run from the repository root in a new folder: git worktree add --detach ../envai-parallel HEAD";
type Overlaps = BTreeMap<String, BTreeSet<String>>;

fn file(path: &str) -> &str {
    path.split_once('#')
        .map_or(path, |(file, _)| file)
        .trim_start_matches("./")
}

fn overlaps(text: &str, paths: &[String]) -> Overlaps {
    let mut held = Overlaps::new();
    let mut rows = text.lines().skip_while(|line| *line != "Claimed:").skip(1);
    for row in rows.by_ref().map_while(|line| line.strip_prefix("- ")) {
        let mut fields = row.split(" · ");
        let (Some(files), Some(owner)) = (fields.next(), fields.next()) else {
            continue;
        };
        let mut owner = owner.to_owned();
        if let Some(session) = fields.next().filter(|s| s.starts_with("session ")) {
            owner.push_str(" · ");
            owner.push_str(session);
        }
        for item in files.split(", ") {
            let path = file(item);
            if !path.is_empty() {
                held.entry(path.to_owned())
                    .or_default()
                    .insert(owner.clone());
            }
        }
    }
    held.retain(|path, owners| {
        if paths.is_empty() {
            owners.len() > 1
        } else {
            paths.iter().any(|p| Path::new(path).starts_with(file(p)))
        }
    });
    held
}

fn describe(found: &Overlaps) -> String {
    let mut lines = vec!["Possible overlapping edits".to_owned()];
    for (path, owners) in found {
        lines.push(format!(
            "  {} · {}",
            printable(&mask(path)),
            printable(&mask(
                &owners.iter().cloned().collect::<Vec<_>>().join(", ")
            ))
        ));
    }
    lines.push(HINT.into());
    lines.join("\n")
}

pub fn annotated(text: String, paths: &[String]) -> String {
    let found = overlaps(&text, paths);
    if found.is_empty() {
        text
    } else {
        format!("{}\n{text}", describe(&found))
    }
}

pub fn run(app: &App, paths: &[PathBuf], json: bool) -> Result<()> {
    let program = codeglance::program(app).context("envai conflicts needs codeglance")?;
    let text = board::board(&program, &app.cwd)?;
    let root = app
        .cwd
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(&app.cwd);
    let paths: Vec<_> = paths
        .iter()
        .map(|p| {
            p.strip_prefix(root)
                .unwrap_or(p)
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    let found = overlaps(&text, &paths);
    let partial = text.contains(" … ") || text.contains("... more");
    if json {
        let rows:Vec<_> = found.iter().map(|(path,owners)| serde_json::json!({
            "path":printable(&mask(path)), "owners": owners.iter().map(|s| printable(&mask(s))).collect::<Vec<_>>()
        })).collect();
        println!(
            "{}",
            serde_json::json!({"overlaps":rows,"partial":partial,"suggestion":(!found.is_empty()).then_some(HINT)})
        );
    } else {
        if found.is_empty() {
            println!("No overlap in the visible active claims.");
        } else {
            println!("{}", describe(&found));
        }
        if partial {
            println!("The board is truncated. Some claims may be missing.");
        }
    }
    Ok(())
}
