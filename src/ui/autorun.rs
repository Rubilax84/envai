//! What envai says of the files of a project that run by themselves.

use crate::core::git::Short;
use crate::core::scan::autorun::{Role, Since, Told};
use crate::core::scan::escaped;

/// How many files are written out before a start.
const NAMED: usize = 5;

pub(super) fn runs(role: Role) -> &'static str {
    match role {
        Role::Tests => "with the tests",
        Role::Builds => "with a build",
        Role::Installs => "with an install, a build or a script",
        Role::Commits => "with a commit",
        Role::EnteringFolder => "on entering the folder",
        Role::Pipelines => "in the pipeline",
        Role::Sources => "says where packages come from",
    }
}

fn file(told: &Told) -> String {
    let is = match told.is_new {
        true => "new",
        false => "changed",
    };
    let file = escaped(&told.file.to_string_lossy());
    format!("{file} ({is}, {})", runs(told.role))
}

/// Before a start or after one; none where there is nothing to tell.
pub fn at_start(since: &Since) -> Option<String> {
    let told = match since {
        Since::Unknown { files: 0 } => return None,
        Since::Unknown { files } => {
            return Some(format!(
                "envai: files here that run by themselves (tests, builds, hooks): {files}. \
                 What they hold now was not checked; from now on envai says when one changes."
            ));
        }
        Since::Changed(told) if told.is_empty() => return None,
        Since::Changed(told) => told,
    };
    let mut lines = vec![
        "envai: changed since envai last looked here, and run by themselves. Look at them \
         before you run tests or a build:"
            .to_owned(),
    ];
    let named = told.iter().take(NAMED);
    lines.extend(named.map(|told| format!("  {}", file(told))));
    if let more @ 1.. = told.len().saturating_sub(NAMED) {
        lines.push(format!("  and {more} more"));
    }
    Some(lines.join("\n"))
}

/// All of it, for `envai scan`.
pub fn listing(since: &Since, short: Option<&Short>) -> String {
    let mut lines = match since {
        Since::Unknown { files } => vec![format!(
            "Files here that run by themselves (tests, builds, hooks): {files}; \
             whether they changed is not known before the first start"
        )],
        Since::Changed(told) if told.is_empty() => {
            vec!["No file here that runs by itself changed since envai last looked".into()]
        }
        Since::Changed(told) => {
            let head = "Files here that run by themselves, changed since envai last looked:";
            let files = told.iter().map(|told| format!("  {}", file(told)));
            std::iter::once(head.to_owned()).chain(files).collect()
        }
    };
    lines.extend(
        short.map(|why| format!("  Not all were looked at: {}", escaped(&why.to_string()))),
    );
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(name: &str, role: Role, is_new: bool) -> Told {
        let file = name.into();
        Told { file, role, is_new }
    }

    #[test]
    fn a_start_tells_the_first_time_then_only_changes() {
        assert_eq!(at_start(&Since::Unknown { files: 0 }), None);
        let first = at_start(&Since::Unknown { files: 3 }).unwrap();
        assert!(first.contains(": 3.") && first.contains("not checked"));
        assert_eq!(at_start(&Since::Changed(Vec::new())), None);
        let two = vec![
            told("a/conftest.py", Role::Tests, true),
            told("x\u{1b}[2J/Makefile", Role::Builds, false),
        ];
        let said = at_start(&Since::Changed(two)).unwrap();
        assert!(
            said.contains("  a/conftest.py (new, with the tests)\n"),
            "{said}"
        );
        assert!(
            said.ends_with("/Makefile (changed, with a build)"),
            "{said}"
        );
        assert!(!said.contains('\u{1b}'), "{said:?}");
    }

    #[test]
    fn a_start_names_a_few_and_the_scan_all() {
        let of = |count: usize| {
            let files = (0..count).map(|n| told(&format!("{n}/Makefile"), Role::Builds, false));
            Since::Changed(files.collect())
        };
        assert!(!at_start(&of(NAMED)).unwrap().contains("more"));
        let said = at_start(&of(NAMED + 2)).unwrap();
        assert!(said.ends_with("  and 2 more") && !said.contains("5/Makefile"));
        assert_eq!(listing(&of(NAMED + 2), None).lines().count(), NAMED + 3);
    }

    #[test]
    fn the_scan_says_what_is_not_known() {
        let said = listing(&Since::Unknown { files: 2 }, None);
        assert!(said.contains(": 2; whether they changed is not known"));
        let said = listing(&Since::Changed(Vec::new()), Some(&Short::Most(7)));
        assert!(said.starts_with("No file here"), "{said}");
        assert!(said.ends_with("Not all were looked at: more than 7 files"));
    }
}
