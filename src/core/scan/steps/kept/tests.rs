use std::sync::Arc;

use super::*;

fn raw(bytes: usize) -> Raw {
    Raw::Whole(Arc::new(vec![b'x'; bytes]))
}

fn keep(kept: &mut Kept, known: &Known, path: &str, bytes: usize) {
    let taken = Taken::alone(PathBuf::from(path), false);
    let reads = known.of(&taken);
    kept.keep(taken, reads, raw(bytes));
}

fn paths(changed: Vec<Taken>) -> Vec<PathBuf> {
    changed.into_iter().map(|file| file.path).collect()
}

#[test]
fn a_file_is_given_out_again_once_for_each_new_name_of_it() {
    let (mut kept, mut known) = (Kept::default(), Known::default());
    for path in ["/r/b.txt", "/r/a.txt", "/s/c.txt"] {
        keep(&mut kept, &known, path, 1);
    }
    assert!(!kept.is_behind(&known));
    known.names.note("/l".into(), Path::new("/r"));
    assert!(kept.is_behind(&known));
    let changed = kept.changed(&mut known);
    assert_eq!(changed.files[0].named.names, [Path::new("/l/a.txt")]);
    let both = [PathBuf::from("/r/a.txt"), PathBuf::from("/r/b.txt")];
    assert_eq!(paths(changed.files), both);
    assert!(!kept.is_behind(&known) && kept.changed(&mut known).files.is_empty());
    // To a folder the file is in only by the name it has now.
    known.names.note("/m".into(), Path::new("/l"));
    assert_eq!(paths(kept.changed(&mut known).files), both);
    known.names.note("/n".into(), Path::new("/elsewhere"));
    assert!(kept.changed(&mut known).files.is_empty());
}

#[test]
fn a_file_said_to_be_a_manifest_after_it_was_read_is_given_out_again() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::create_dir(root.join(".claude-plugin")).unwrap();
    let manifest = root.join(".claude-plugin/plugin.json");
    std::fs::write(&manifest, "{}").unwrap();
    let (mut kept, mut known) = (Kept::default(), Known::default());
    for path in [manifest.to_str().unwrap(), "/r/a"] {
        keep(&mut kept, &known, path, 1);
    }
    known.manifests.note(&root.join(".claude-plugin"));
    assert!(kept.is_behind(&known));
    assert_eq!(paths(kept.changed(&mut known).files), [manifest]);
    assert!(!kept.is_behind(&known));
}

#[test]
fn a_file_found_in_a_folder_after_it_was_led_to_is_given_out_again() {
    let (mut kept, mut known) = (Kept::default(), Known::default());
    keep(&mut kept, &known, "/r/a", 1);
    let again = |in_tree: bool| Taken::alone(PathBuf::from("/r/a"), in_tree);
    kept.found_again(&again(false));
    kept.found_again(&Taken::alone(PathBuf::from("/r/b"), true));
    assert!(!kept.is_behind(&known));
    kept.found_again(&again(true));
    assert!(kept.is_behind(&known));
    let changed = kept.changed(&mut known).files;
    assert!(changed.len() == 1 && changed[0].in_tree);
    kept.found_again(&again(true));
    assert!(!kept.is_behind(&known), "it is known to be");
}

#[test]
fn past_the_most_bytes_a_file_is_not_kept_and_is_told_of_where_it_changed() {
    let (mut kept, mut known) = (Kept::default(), Known::default());
    keep(&mut kept, &known, "/r/a", MOST - 1);
    keep(&mut kept, &known, "/r/b", 2);
    keep(&mut kept, &known, "/r/c", 1);
    assert_eq!(kept.bytes, MOST);
    assert!(kept.raw(Path::new("/r/b")).is_none() && kept.raw(Path::new("/r/c")).is_some());
    known.names.note("/l".into(), Path::new("/r"));
    let changed = kept.changed(&mut known);
    assert_eq!(paths(changed.files), [Path::new("/r/a"), Path::new("/r/c")]);
    assert_eq!(changed.lost, [Path::new("/r/b")]);
    keep(&mut kept, &known, "/r/a", MOST - 1);
    assert_eq!(kept.bytes, MOST, "read again, it is kept once");
}
