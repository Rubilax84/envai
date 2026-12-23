use std::fs;
use std::os::unix::fs::symlink;

use super::*;

impl Disk {
    /// How many paths named were asked of the disk.
    pub fn asked(&self) -> usize {
        self.named.borrow().len()
    }
}

fn root() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    (dir, root)
}

#[test]
fn a_path_is_told_by_what_stands_there() {
    let (_dir, root) = root();
    fs::write(root.join("a"), "x").unwrap();
    symlink(root.join("a"), root.join("l")).unwrap();
    symlink(root.join("gone"), root.join("broken")).unwrap();
    let _socket = std::os::unix::net::UnixListener::bind(root.join("s")).unwrap();
    let disk = Disk::default();
    let is = |name: &str| disk.at(&root.join(name)).map(|found| found.is);
    assert_eq!(is("a"), Some(Is::File));
    assert_eq!(is(""), Some(Is::Folder));
    assert_eq!(is("s"), Some(Is::Other));
    assert_eq!((is("gone"), is("broken")), (None, None));
    let linked = disk.at(&root.join("l")).unwrap();
    assert_eq!(linked.real, root.join("a"));
    assert_eq!(linked.link, Some((root.join("l"), root.join("a"))));
    assert_eq!(disk.at(&root.join("a")).unwrap().link, None);
}

#[test]
fn what_stands_there_is_asked_once() {
    let (_dir, root) = root();
    fs::create_dir(root.join(".claude-plugin")).unwrap();
    let (there, gone) = (root.join("a"), root.join("b"));
    fs::write(&there, b"\x7fELF").unwrap();
    let disk = Disk::default();
    let all = || {
        let at = [&there, &gone].map(|path| disk.at(path).is_some());
        let folder = disk.real(&root).is_some();
        let plugin = disk.plugin_root(&there).is_some();
        (at, folder, plugin, disk.program(&there))
    };
    let first = all();
    assert_eq!(first, ([true, false], true, true, Program::Other));
    fs::remove_file(&there).unwrap();
    fs::write(&gone, "x").unwrap();
    fs::remove_dir(root.join(".claude-plugin")).unwrap();
    assert_eq!(all(), first);
    assert_eq!(disk.asked(), 2);
}

#[test]
fn a_program_is_told_from_text_and_from_the_envai_that_reads() {
    let (_dir, root) = root();
    let disk = Disk::default();
    let of = |name: &str, text: &[u8]| {
        let path = root.join(name);
        fs::write(&path, text).unwrap();
        disk.program(&path)
    };
    assert_eq!(of("a", b"#!/usr/bin/env node\n"), Program::No);
    assert_eq!(of("b", b"echo\n#!/bin/sh\n"), Program::Bare);
    assert_eq!(of("c", b""), Program::Bare);
    assert_eq!(of("d", b"\x7fELF"), Program::Other);
    let running = std::env::current_exe().unwrap().canonicalize().unwrap();
    assert_eq!(disk.program(&running), Program::Itself);
}

#[test]
fn no_more_paths_are_looked_for_than_the_most_and_that_is_told() {
    let (_dir, root) = root();
    fs::write(root.join("last"), "x").unwrap();
    let disk = Disk::default();
    for n in 0..MOST {
        assert!(disk.at(&root.join(n.to_string())).is_none());
    }
    assert!(!disk.more(), "as many as are looked for");
    assert!(disk.at(&root.join("0")).is_none() && !disk.more(), "known");
    assert!(disk.at(&root.join("last")).is_none());
    assert!(disk.more());
    assert_eq!(disk.asked(), MOST);
    assert!(disk.real(&root).is_some(), "a folder names start from is");
}
