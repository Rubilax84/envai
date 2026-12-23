use std::fs;
use std::os::unix::fs::symlink;

use super::*;

fn folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

fn noted(links: &[(&str, &str)]) -> Names {
    let mut names = Names::default();
    for (link, real) in links {
        names.note(PathBuf::from(link), Path::new(real));
    }
    names
}

fn names_of(names: &mut Names, real: &str) -> Vec<String> {
    let named = names.of(Path::new(real), 0);
    assert!(!named.more);
    let each = named.names.iter().map(|name| name.display().to_string());
    each.collect()
}

#[test]
fn a_link_is_told_by_its_name_and_what_it_leads_to() {
    let (_dir, root) = folder();
    fs::create_dir_all(root.join("real/sub")).unwrap();
    fs::write(root.join("real/sub/a.md"), "x").unwrap();
    symlink(root.join("real"), root.join("other")).unwrap();
    symlink(root.join("real/sub/a.md"), root.join("SKILL.md")).unwrap();
    let at = |path: &str| {
        let path = root.join(path);
        link_at(&path, &path.canonicalize().unwrap())
    };
    let to = |link: &str, real: &str| Some((root.join(link), root.join(real)));
    assert_eq!(at("SKILL.md"), to("SKILL.md", "real/sub/a.md"));
    assert_eq!(at("other"), to("other", "real"));
    assert_eq!(
        at("other/sub/a.md"),
        to("other", "real"),
        "the folder above"
    );
    assert_eq!(at("other/../SKILL.md"), to("SKILL.md", "real/sub/a.md"));
    symlink(root.join("other/sub"), root.join("real/sub/in")).unwrap();
    let two = at("other/sub/in/a.md");
    assert_eq!(two, to("real/sub/in", "real/sub"), "the last of two");
    assert_eq!(at("real/sub/a.md"), None);
    assert_eq!(at("real/../real/sub/a.md"), None, "no link on the way");
    let more_above = link_at(Path::new("/var/x"), Path::new("/private/var/x"));
    assert_eq!(more_above, None, "every name is the same");
}

#[test]
fn a_file_has_a_name_by_each_link_to_it_or_a_folder_above_it() {
    let mut names = noted(&[
        ("/p/SKILL.md", "/r/sub/a.txt"),
        ("/p/commands", "/r"),
        ("/q", "/p"),
        ("/x", "/elsewhere"),
        ("/r/sub/a.txt", "/r/sub/a.txt"),
    ]);
    let mut all = names_of(&mut names, "/r/sub/a.txt");
    all.sort();
    let want = [
        "/p/SKILL.md",
        "/p/commands/sub/a.txt",
        "/q/SKILL.md",
        "/q/commands/sub/a.txt",
    ];
    assert_eq!(all, want, "and by links to where those stand");
    assert!(names_of(&mut names, "/r2/a.txt").is_empty());
}

#[test]
fn links_in_a_ring_end() {
    let mut names = noted(&[("/r/in", "/r"), ("/s", "/r"), ("/r/back", "/s")]);
    let all = names_of(&mut names, "/r/a");
    assert!(all.contains(&"/r/in/a".to_owned()) && all.contains(&"/s/a".to_owned()));
    assert!(all.len() < 10, "{all:?}");
}

#[test]
fn a_file_of_more_names_than_are_read_says_so() {
    let mut names = Names::default();
    let real = Path::new("/r/a");
    for n in 0..MOST {
        names.note(PathBuf::from(format!("/l/{n}")), real);
    }
    let named = names.of(real, 0);
    assert_eq!((named.names.len(), named.more), (MOST, false));
    for n in 0..5 {
        names.note(PathBuf::from(format!("/m/{n}")), real);
    }
    let named = names.of(real, 0);
    assert_eq!((named.names.len(), named.more), (MOST, true));
    assert_eq!(names.links[real].len(), MOST + 1, "no more is kept");
}

#[test]
fn no_more_names_are_given_in_all_than_there_is_time_for() {
    let mut names = noted(&[("/l", "/r"), ("/m", "/r")]);
    names.given = ALL - 3;
    assert!(!names.of(Path::new("/r/a"), 0).more);
    let last = names.of(Path::new("/r/b"), 0);
    assert_eq!((last.names.len(), last.more), (1, true));
    let again = names.of(Path::new("/r/a"), 2);
    assert_eq!((again.names.len(), again.more), (2, false), "it had them");
    assert_eq!(names.given, ALL, "not given anew");
}

#[test]
fn what_is_new_is_told_once() {
    let mut names = noted(&[("/l", "/r")]);
    assert!(names.any_new());
    assert_eq!(names.take_new(), HashSet::from([PathBuf::from("/r")]));
    names.note("/l".into(), Path::new("/r"));
    names.note("/r".into(), Path::new("/r"));
    names.add(noted(&[("/l", "/r")]));
    assert!(!names.any_new(), "known already");
    names.add(noted(&[("/l", "/r"), ("/m", "/r")]));
    assert!(names.any_new());
}

#[test]
fn the_links_near_a_path_are_those_to_it_into_it_and_above_it() {
    let names = noted(&[
        ("/d", "/r/unit/in"),
        ("/a", "/r"),
        ("/b", "/r/unit"),
        ("/c", "/r/other"),
    ]);
    let near = names.leading_to(Path::new("/r/unit"));
    let links: Vec<_> = near
        .iter()
        .map(|(link, _)| link.to_str().unwrap())
        .collect();
    assert_eq!(links, ["/a", "/b", "/d"]);
}

#[test]
fn a_file_is_read_from_each_of_its_folders_once() {
    let (_dir, root) = folder();
    for dir in ["real", "other", "deck/.claude-plugin", "deck/sub"] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    symlink(root.join("other"), root.join("alias")).unwrap();
    let paths = ["real/a", "real/b", "other/a", "alias/a", "deck/sub/a"];
    let paths = paths.map(|name| root.join(name));
    let of = |most: usize| Folders::of(paths.iter().map(PathBuf::as_path), most);
    let all = of(9);
    let deck = root.join("deck");
    let each: Vec<_> = all.iter().map(|it| (it.name, it.plugin)).collect();
    let want = [
        (&*paths[0], Some(&*deck)),
        (&*paths[2], Some(&*deck)),
        (&*paths[4], None),
    ];
    assert_eq!(each, want, "one in no plugin has that of another");
    assert!(!all.more && !of(3).more);
    let few = of(2);
    assert_eq!((few.iter().count(), few.more), (2, true));
    let alone = Folders::alone(&paths[4]);
    let one: Vec<_> = alone.iter().collect();
    assert_eq!(
        (one.len(), one[0].name, one[0].plugin),
        (1, &*paths[4], None)
    );
}
