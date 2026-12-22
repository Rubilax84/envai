//! Where macOS and Linux keep what programs leave, and what envai does
//! there: caches, settings, the Trash, the logins the system holds. Both
//! systems' ways are tried on either.

mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use envai::core::fsutil::url_path;
use envai::core::identity::{Login, Logins, SystemLogins, store_name};
use envai::core::os::{Os, Places, THIS_COMPUTER};
use envai::core::outside_live::first_there;
use envai::core::paths::Paths;
use envai::core::secret_service::SecretService;
use envai::core::trash::{Trash, local_now, put_dated};
use envai::core::utc;
use support::*;

fn unset(_: &str) -> Option<OsString> {
    None
}

/// What the XDG variables say in these tests.
fn told(name: &str) -> Option<OsString> {
    let dir = match name {
        "XDG_CACHE_HOME" => "/c",
        "XDG_CONFIG_HOME" => "/s",
        "XDG_DATA_HOME" => "/d",
        _ => return None,
    };
    Some(dir.into())
}

#[test]
fn a_person_is_told_of_this_computer_by_the_name_of_its_kind() {
    assert_eq!(Os::Mac.this_computer(), "this Mac");
    assert_eq!(Os::Linux.this_computer(), "this computer");
    assert_eq!(THIS_COMPUTER, Os::here().this_computer());
}

#[test]
fn a_mac_keeps_its_things_in_its_library_whatever_xdg_says() {
    let home = Path::new("/h");
    let mac = Places::of(Os::Mac, home, told);
    assert_eq!(mac.os, Os::Mac);
    assert_eq!(mac.caches, home.join("Library/Caches"));
    assert_eq!(mac.settings, home.join("Library/Application Support"));
    assert_eq!(mac.trash, Trash::Mac(home.join(".Trash")));
}

#[test]
fn linux_keeps_its_things_where_xdg_says_or_where_it_usually_does() {
    let home = Path::new("/h");
    let usual = Places::of(Os::Linux, home, unset);
    assert_eq!(usual.os, Os::Linux);
    assert_eq!(usual.caches, home.join(".cache"));
    assert_eq!(usual.settings, home.join(".config"));
    assert_eq!(
        usual.trash,
        Trash::Freedesktop(home.join(".local/share/Trash"))
    );
    let moved = Places::of(Os::Linux, home, told);
    assert_eq!(moved.caches, Path::new("/c"));
    assert_eq!(moved.settings, Path::new("/s"));
    assert_eq!(moved.trash, Trash::Freedesktop("/d/Trash".into()));
    let relative = Places::of(Os::Linux, home, |_| Some("relative".into()));
    assert_eq!(relative, usual, "a relative path is ignored");
}

#[test]
fn envai_keeps_its_cache_among_the_systems_and_its_settings_in_one_place() {
    let home = Path::new("/h");
    let on = |os, var: fn(&str) -> Option<OsString>, moved: Option<&Path>| {
        Paths::with(home, moved, Places::of(os, home, var))
    };
    let mac = on(Os::Mac, unset, None);
    assert_eq!(mac.cache_dir, home.join("Library/Caches/envai"));
    let linux = on(Os::Linux, unset, None);
    assert_eq!(linux.cache_dir, home.join(".cache/envai"));
    assert_eq!(on(Os::Linux, told, None).cache_dir, Path::new("/c/envai"));
    for paths in [&mac, &linux] {
        assert_eq!(paths.config_dir, home.join(".config/envai"));
    }
    let moved = on(Os::Linux, told, Some(Path::new("/m")));
    assert_eq!(moved.cache_dir, Path::new("/m/cache"));
    assert_eq!(moved.config_dir, Path::new("/m/config"));
}

#[test]
fn a_mac_trash_takes_a_thing_as_it_is_under_a_free_name() {
    let world = World::new();
    let dir = world.home.join(".Trash");
    let trash = Trash::Mac(dir.clone());
    let first = world.write("work/x", "1");
    assert_eq!(trash.put(&first, "x").unwrap(), dir.join("x"));
    let second = world.write("work/x", "2");
    assert_eq!(trash.put(&second, "x").unwrap(), dir.join("x 2"));
    assert_eq!(fs::read_to_string(dir.join("x")).unwrap(), "1");
    assert!(!dir.join("info").exists() && !dir.join("files").exists());
}

#[test]
fn a_freedesktop_trash_notes_where_a_thing_came_from_and_when() {
    let world = World::new();
    let dir = world.home.join(".local/share/Trash");
    let from = world.write("work/my app/x%y", "1");
    let target = put_dated(&dir, &from, "envai app", "2026-12-05T10:11:12").unwrap();
    assert_eq!(target, dir.join("files/envai app"));
    assert!(!from.exists() && target.is_file());
    let note = fs::read_to_string(dir.join("info/envai app.trashinfo")).unwrap();
    let home = url_path(&world.home);
    assert_eq!(
        note,
        format!(
            "[Trash Info]\nPath={home}/work/my%20app/x%25y\nDeletionDate=2026-12-05T10:11:12\n"
        )
    );
    for part in ["", "files", "info"] {
        let mode = fs::metadata(dir.join(part)).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700, "{part}");
    }
}

/// A name is free only where neither a thing nor a note has it.
#[test]
fn a_freedesktop_trash_never_takes_a_name_in_use() {
    let world = World::new();
    let dir = world.home.join("Trash");
    let put = |text: &str| {
        let from = world.write("work/x", text);
        put_dated(&dir, &from, "x", "2026-12-05T10:11:12").unwrap()
    };
    assert_eq!(put("1"), dir.join("files/x"));
    assert_eq!(put("2"), dir.join("files/x 2"));
    fs::write(dir.join("info/x 3.trashinfo"), "somebody's").unwrap();
    fs::write(dir.join("files/x 4"), "somebody's").unwrap();
    assert_eq!(put("5"), dir.join("files/x 5"));
    assert_eq!(fs::read_to_string(dir.join("files/x")).unwrap(), "1");
    let stray = fs::read_to_string(dir.join("info/x 3.trashinfo")).unwrap();
    assert_eq!(stray, "somebody's");
    assert!(!dir.join("info/x 4.trashinfo").exists());
}

#[test]
fn a_thing_that_cannot_be_moved_leaves_no_note() {
    let world = World::new();
    let dir = world.home.join("Trash");
    let gone = world.home.join("gone");
    let failed = put_dated(&dir, &gone, "gone", "2026-12-05T10:11:12").unwrap_err();
    assert_eq!(
        failed.to_string(),
        format!("cannot move {} to the Trash", gone.display())
    );
    assert!(!dir.join("info/gone.trashinfo").exists());
}

#[test]
fn a_freedesktop_trash_dates_its_note_by_the_clock() {
    let world = World::new();
    let dir = world.home.join("Trash");
    let from = world.write("work/x", "1");
    let target = Trash::Freedesktop(dir.clone()).put(&from, "x").unwrap();
    assert_eq!(target, dir.join("files/x"));
    let note = fs::read_to_string(dir.join("info/x.trashinfo")).unwrap();
    let date = note.lines().last().unwrap();
    let date = date.strip_prefix("DeletionDate=").unwrap();
    assert!(is_moment(date), "{date}");
}

fn is_moment(text: &str) -> bool {
    let shape = "dddd-dd-ddTdd:dd:dd";
    text.len() == shape.len()
        && text.chars().zip(shape.chars()).all(|(c, s)| match s {
            'd' => c.is_ascii_digit(),
            _ => c == s,
        })
}

/// A `date` that prints `text` and ends with `status`.
fn date(world: &World, text: &str, status: i32) -> PathBuf {
    let file = world.write(
        &format!("tools/date-{status}-{}", text.len()),
        &format!("#!/bin/sh\nprintf '%s\\n' '{text}'\nexit {status}\n"),
    );
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file
}

/// What `date` says when it can; the universal time when it cannot, or
/// says what is not a moment.
#[test]
fn the_time_of_a_deletion_is_the_clocks_or_else_universal() {
    let world = World::new();
    let said = "2001-02-03T04:05:06";
    assert_eq!(local_now(&date(&world, said, 0)), said);
    assert!(is_moment(&local_now(Path::new("date"))));
    let universal = |date: &Path| {
        let before = utc::written(SystemTime::now());
        let now = local_now(date);
        let after = utc::written(SystemTime::now());
        before <= now && now <= after
    };
    assert!(universal(&date(&world, said, 1)), "it failed");
    assert!(universal(&date(&world, "tomorrow", 0)), "not a moment");
    assert!(universal(&world.home.join("nowhere")), "no date at all");
}

#[test]
fn a_path_is_escaped_as_a_url_writes_it() {
    let path = Path::new("/a b/\u{fc}%~._-/Z9");
    assert_eq!(url_path(path), "/a%20b/%C3%BC%25~._-/Z9");
}

#[test]
fn where_a_login_kept_by_the_system_is_found_by_hand() {
    assert_eq!(store_name(Os::Mac), "Keychain Access");
    assert!(store_name(Os::Linux).contains("keyring"));
}

/// A `secret-tool` that writes each command line it gets to `calls`, and
/// ends well only for the line `held`.
fn secret_tool(world: &World, held: &str) -> OsString {
    let calls = world.home.join("calls");
    let file = world.write(
        "tools/secret-tool",
        &format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\necho the secret\n[ \"$*\" = '{held}' ]\n",
            calls.display()
        ),
    );
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    file.parent().unwrap().as_os_str().into()
}

fn calls(world: &World) -> String {
    let calls = world.home.join("calls");
    let said = fs::read_to_string(&calls).unwrap_or_default();
    let _ = fs::remove_file(calls);
    said
}

#[test]
fn a_mac_asks_its_keychain() {
    let world = World::new();
    let logins = SystemLogins::of(Os::Mac, &world.home, Some(secret_tool(&world, "")));
    assert!(matches!(logins, SystemLogins::Keychain(_)));
}

#[test]
fn linux_asks_the_secret_service_for_a_name() {
    let world = World::new();
    let path = secret_tool(&world, "lookup service S");
    let logins = SystemLogins::of(Os::Linux, &world.home, Some(path));
    assert!(matches!(logins, SystemLogins::SecretService(_)));
    assert_eq!(logins.find("S", None), Login::Held);
    assert_eq!(calls(&world), "lookup service S\n");
    assert_eq!(logins.find("T", None), Login::Absent);
    assert_eq!(calls(&world), "lookup service T\n");
}

/// Either way programs name an account there counts.
#[test]
fn linux_asks_for_an_account_by_both_its_names() {
    let world = World::new();
    let by = |held: &str| {
        let path = secret_tool(&world, held);
        let login = SystemLogins::of(Os::Linux, &world.home, Some(path)).find("S", Some("A"));
        (login, calls(&world))
    };
    let account = "lookup service S account A\n";
    let username = "lookup service S username A\n";
    assert_eq!(
        by("lookup service S account A"),
        (Login::Held, account.into())
    );
    assert_eq!(
        by("lookup service S username A"),
        (Login::Held, format!("{account}{username}"))
    );
    assert_eq!(by("none"), (Login::Absent, format!("{account}{username}")));
}

#[test]
fn without_secret_tool_nothing_is_held() {
    let world = World::new();
    let path = world.home.join("empty").into_os_string();
    let logins = SystemLogins::of(Os::Linux, &world.home, Some(path));
    assert!(matches!(
        logins,
        SystemLogins::SecretService(SecretService { program: None })
    ));
    assert_eq!(logins.find("S", Some("A")), Login::Absent);
}

#[test]
fn lsof_is_taken_from_the_first_place_that_has_it() {
    let world = World::new();
    let gone = world.home.join("gone");
    let dir = world.home.join("work");
    let first = world.write("one/lsof", "");
    let second = world.write("two/lsof", "");
    let names = [&gone, &dir, &first, &second].map(|path| path.to_str().unwrap());
    assert_eq!(first_there(&names), Some(names[2]));
    assert_eq!(first_there(&names[..2]), None);
}

#[test]
fn the_system_is_the_one_envai_was_built_for() {
    let mac = std::env::consts::OS == "macos";
    assert_eq!(Os::here() == Os::Mac, mac);
}

#[test]
fn a_moved_list_is_known_by_its_folder_however_it_is_named() {
    let world = World::new();
    let dir = world.home.join("try");
    let link = world.home.join("link");
    fs::create_dir_all(&dir).unwrap();
    std::os::unix::fs::symlink(&dir, &link).unwrap();
    let usual = Paths::new(&world.home, None);
    let moved = Paths::new(&world.home, Some(&link));
    assert!(usual.is_list_in(None) && !usual.is_list_in(Some(&dir)));
    assert!(moved.is_list_in(Some(&dir)) && moved.is_list_in(Some(&link)));
    assert!(!moved.is_list_in(None) && !moved.is_list_in(Some(&world.home)));
    assert_eq!((usual.moved_list(), moved.moved_list()), (None, Some(dir)));
}
