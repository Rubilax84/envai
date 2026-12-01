//! A choice out of many: any of them, none, or the named.

use anyhow::{Result, bail};

const ANY: &str = "any";
const NONE: &str = "none";

pub type Named = Option<Vec<String>>;

pub fn parse(raw: &str, checked: fn(&str) -> Result<String>) -> Result<Named> {
    match raw.trim() {
        ANY | "" => Ok(None),
        NONE => Ok(Some(Vec::new())),
        list => {
            let names = list.split(',').map(str::trim);
            let names = names.map(|name| match name {
                ANY | NONE | "" => bail!("expected any, none, or a list, got '{list}'"),
                name => checked(name),
            });
            let mut names: Vec<_> = names.collect::<Result<_>>()?;
            names.sort();
            names.dedup();
            Ok(Some(names))
        }
    }
}

pub fn show(named: &Named) -> String {
    match named {
        None => ANY.into(),
        Some(names) if names.is_empty() => NONE.into(),
        Some(names) => names.join(","),
    }
}

/// The same in a sentence.
pub fn told(named: &Named) -> String {
    match named {
        Some(names) if !names.is_empty() => format!("only {}", names.join(", ")),
        named => show(named),
    }
}
