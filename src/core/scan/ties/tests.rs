use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

fn lead(path: &str, imports: bool, runs: bool) -> Lead {
    let path = PathBuf::from(path);
    let blocked = None;
    Lead {
        path,
        imports,
        runs,
        script: None,
        blocked,
    }
}

fn ties(imports: &[(&str, &str)], links: &[(&str, &str)]) -> Ties {
    let mut ties = Ties::default();
    for (from, to) in imports {
        ties.tie(Path::new(from), &lead(to, true, false));
    }
    for (link, to) in links {
        ties.names.note(PathBuf::from(link), Path::new(to));
    }
    ties
}

fn paths(all: &[&str]) -> Vec<PathBuf> {
    all.iter().map(PathBuf::from).collect()
}

#[test]
fn a_unit_is_told_who_outside_imports_its_pages_up_to_the_first() {
    let ties = ties(
        &[
            ("/p/a.md", "/u/page.md"),
            ("/p/CLAUDE.md", "/p/a.md"),
            ("/p/a.md", "/p/CLAUDE.md"),
            ("/u/page.md", "/u/next.md"),
            ("/u/page.md", "/p/a.md"),
            ("/p/CLAUDE.md", "/p/other.md"),
            ("/p/CLAUDE.md", "/unit/page.md"),
        ],
        &[],
    );
    let outside = ties.outside(Path::new("/u"));
    assert_eq!(outside.leading, paths(&["/p/a.md", "/p/CLAUDE.md"]));
    assert_eq!(outside.imported, paths(&["/u/page.md"]));
    assert!(outside.links.is_empty() && !outside.more);
    assert_eq!(ties.outside(Path::new("/z")), Outside::default());
}

#[test]
fn what_is_imported_is_told_from_what_runs_and_what_is_only_named_is_not_told() {
    let mut all = Ties::default();
    let mut more = Ties::default();
    all.tie(Path::new("/p/a.md"), &lead("/u/page.md", true, false));
    all.tie(Path::new("/p/a.md"), &lead("/u/named", false, false));
    all.tie(Path::new("/p/a.md"), &lead("/u/run", false, true));
    all.tie(Path::new("/p/c.md"), &lead("/u/named", false, false));
    more.tie(Path::new("/p/b"), &lead("/u/page.md", false, true));
    more.tie(Path::new("/u/run"), &lead("/u/own", true, true));
    all.append(more);
    let outside = all.outside(Path::new("/u"));
    assert_eq!(outside.leading, paths(&["/p/a.md", "/p/b"]));
    assert_eq!(outside.imported, paths(&["/u/page.md"]));
    assert_eq!(outside.running, paths(&["/u/page.md", "/u/run"]));
    assert_eq!(outside.as_it_was().running, outside.running);
}

#[test]
fn a_unit_is_told_the_links_outside_to_it_and_to_those_that_import_it() {
    let links = [
        ("/s/SKILL.md", "/u/notes.txt"),
        ("/s/unit", "/u"),
        ("/u/in", "/u/notes.txt"),
        ("/p/CLAUDE.md", "/p/a.md"),
        ("/t", "/s"),
        ("/x", "/y"),
    ];
    let ties = ties(&[("/p/a.md", "/u/page.md")], &links);
    let mut told = ties.outside(Path::new("/u")).links;
    told.sort();
    let told: Vec<_> = told
        .iter()
        .map(|(link, _)| link.to_str().unwrap())
        .collect();
    assert_eq!(told, ["/p/CLAUDE.md", "/s/SKILL.md", "/s/unit", "/t"]);
}

#[test]
fn past_the_most_there_is_more_than_is_told() {
    let importers = |count: usize| {
        let mut ties = Ties::default();
        for n in 0..count {
            ties.tie(Path::new(&format!("/p/{n}")), &lead("/u/a", true, false));
        }
        ties.outside(Path::new("/u")).more
    };
    assert!(!importers(MOST) && importers(MOST + 1));
    // Links count as well as what leads to it, and with it.
    let both = |importers: usize, links: usize| {
        let mut ties = Ties::default();
        for n in 0..importers {
            ties.tie(Path::new(&format!("/p/{n}")), &lead("/u/a", true, false));
        }
        for n in 0..links {
            let link = PathBuf::from(format!("/l/{n}"));
            ties.names.note(link, Path::new("/u/a"));
        }
        ties.outside(Path::new("/u")).more
    };
    assert!(!both(0, MOST) && both(0, MOST + 1));
    assert!(!both(MOST / 2, MOST / 2) && both(MOST / 2, MOST / 2 + 1));
}

#[test]
fn what_a_shell_is_given_is_told_from_what_only_runs() {
    let script = |path: &str| Lead {
        script: Some(Script::Shell),
        ..lead(path, false, true)
    };
    let mut all = Ties::default();
    let mut more = Ties::default();
    all.tie(Path::new("/p/a"), &script("/u/a.txt"));
    all.tie(Path::new("/p/a"), &lead("/u/a.txt", false, true));
    all.tie(Path::new("/p/a"), &lead("/u/b.py", false, true));
    all.tie(Path::new("/p/a"), &lead("/u/c.txt", false, true));
    more.tie(Path::new("/p/b"), &script("/u/c.txt"));
    let make = |path: &str| Lead {
        script: Some(Script::Make),
        ..script(path)
    };
    all.tie(Path::new("/p/a"), &make("/u/d.txt"));
    more.tie(Path::new("/p/b"), &script("/u/d.txt"));
    all.append(more);
    let outside = all.outside(Path::new("/u"));
    let shell = |path: &str| (PathBuf::from(path), Script::Shell);
    let made = (PathBuf::from("/u/d.txt"), Script::Make);
    assert_eq!(
        outside.scripts,
        [shell("/u/a.txt"), shell("/u/c.txt"), made]
    );
    assert_eq!(outside.running.len(), 4);
    assert_eq!(outside.as_it_was().scripts, outside.scripts);
}

#[test]
fn ties_of_several_scans_are_told_together() {
    let mut all = ties(&[("/a", "/u/a")], &[("/l", "/u")]);
    all.append(ties(&[("/b", "/u/a"), ("/c", "/u/c")], &[("/m", "/u")]));
    let outside = all.outside(Path::new("/u"));
    assert_eq!(outside.leading, paths(&["/a", "/b", "/c"]));
    assert_eq!(outside.links.len(), 2);
    let said = outside.as_it_was();
    assert_eq!(
        (said.imported, said.links),
        (outside.imported, outside.links)
    );
}

#[test]
fn a_link_counts_while_it_leads_where_it_did() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::create_dir_all(root.join("shut")).unwrap();
    for name in ["a", "b"] {
        fs::write(root.join(name), "x").unwrap();
    }
    for (name, to) in [("same", "a"), ("moved", "b"), ("shut/in", "a")] {
        symlink(root.join(to), root.join(name)).unwrap();
    }
    let now = |names: &[&str]| {
        let links = names.iter().map(|name| (root.join(name), root.join("a")));
        let outside = Outside {
            links: links.collect(),
            ..Outside::default()
        };
        let (links, known) = outside.links_now();
        (links.len(), known)
    };
    assert_eq!(
        now(&["same", "moved", "gone", "a/below", "shut/in"]),
        (2, true)
    );
    let mode = |mode| fs::set_permissions(root.join("shut"), fs::Permissions::from_mode(mode));
    mode(0o000).unwrap();
    let shut = now(&["same", "shut/in"]);
    mode(0o700).unwrap();
    assert_eq!(shut, (1, false), "it cannot be told");
}
