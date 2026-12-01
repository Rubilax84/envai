mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;

use claude_nest::core::install::{
    AnthropicSignature, Integrity, Origin, Quiet, SignatureCheck, verify,
};
use claude_nest::core::release::{Channel, Version, parse_manifest};
use support::*;

#[test]
fn downloads_verifies_and_places_an_executable() {
    let world = World::new();
    let (releases, signature, seen) = (
        FakeReleases::of(b"claude"),
        FakeSignature::valid(),
        Watched::default(),
    );
    let nest = world.nest();
    let done = world
        .installer(&releases, &signature)
        .install(&nest, &version("2.1.330"), &seen)
        .unwrap();
    assert_eq!(fs::read(nest.binary()).unwrap(), b"claude");
    assert_eq!(
        fs::metadata(nest.binary()).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(*seen.origin.borrow(), Some(Origin::Download));
    assert_eq!(seen.bytes.get(), 6);
    assert_eq!(verify(&nest, &done).unwrap(), Integrity::Untouched);
    assert!(leftovers(&world.paths.cache_dir).is_empty());
    assert!(leftovers(nest.binary().parent().unwrap()).is_empty());
}

#[test]
fn a_second_folder_takes_the_cached_copy() {
    let world = World::new();
    let (releases, signature, seen) = (
        FakeReleases::of(b"claude"),
        FakeSignature::valid(),
        Watched::default(),
    );
    let installer = world.installer(&releases, &signature);
    let nest = world.nest();
    installer
        .install(&nest, &version("2.1.330"), &Quiet)
        .unwrap();
    installer
        .install(&nest, &version("2.1.330"), &seen)
        .unwrap();
    assert_eq!(releases.downloads.get(), 1);
    assert_eq!(*seen.origin.borrow(), Some(Origin::Cache));
}

#[test]
fn a_damaged_cache_is_fetched_again() {
    let world = World::new();
    let (releases, signature) = (FakeReleases::of(b"claude"), FakeSignature::valid());
    fs::create_dir_all(&world.paths.cache_dir).unwrap();
    fs::write(world.paths.cache_dir.join("2.1.330"), b"broken").unwrap();
    let nest = world.nest();
    world
        .installer(&releases, &signature)
        .install(&nest, &version("2.1.330"), &Quiet)
        .unwrap();
    assert_eq!(fs::read(nest.binary()).unwrap(), b"claude");
}

#[test]
fn the_official_copy_saves_the_download_only_when_it_is_the_same() {
    for (local, downloads) in [(&b"claude"[..], 0), (&b"cIaude"[..], 1)] {
        let world = World::new();
        let (releases, signature) = (FakeReleases::of(b"claude"), FakeSignature::valid());
        fs::create_dir_all(world.paths.official_versions()).unwrap();
        fs::write(world.paths.official_versions().join("2.1.330"), local).unwrap();
        let nest = world.nest();
        world
            .installer(&releases, &signature)
            .install(&nest, &version("2.1.330"), &Quiet)
            .unwrap();
        assert_eq!(releases.downloads.get(), downloads);
        assert_eq!(fs::read(nest.binary()).unwrap(), b"claude");
    }
}

#[test]
fn a_wrong_or_endless_download_is_refused_and_leaves_nothing() {
    for served in [&b"cIaude"[..], &b"cla"[..], &b"claude and a lot more"[..]] {
        let world = World::new();
        let mut releases = FakeReleases::of(b"claude");
        releases.served = served.into();
        let (signature, seen) = (FakeSignature::valid(), Watched::default());
        let nest = world.nest();
        let error = world
            .installer(&releases, &signature)
            .install(&nest, &version("2.1.330"), &seen)
            .unwrap_err();
        assert!(error.to_string().contains("checksum"), "{error}");
        assert!(
            seen.bytes.get() <= 7,
            "reading stops one byte past the promised size"
        );
        assert!(!nest.binary().exists());
        assert_eq!(fs::read_dir(&world.paths.cache_dir).unwrap().count(), 0);
    }
}

#[test]
fn a_forged_binary_never_reaches_the_folder() {
    let world = World::new();
    let (releases, signature) = (FakeReleases::of(b"claude"), FakeSignature::forged());
    let nest = world.nest();
    assert!(
        world
            .installer(&releases, &signature)
            .install(&nest, &version("2.1.330"), &Quiet)
            .is_err()
    );
    assert!(!nest.binary().exists());
}

#[test]
fn a_replaced_binary_is_refused_and_a_restored_one_is_not() {
    let world = World::new();
    let (nest, record) = world.installed("claude");
    let installed = record.installed.unwrap();
    fs::remove_file(nest.binary()).unwrap();
    assert!(verify(&nest, &installed).is_err(), "missing");
    fs::write(nest.binary(), b"evil!!").unwrap();
    assert!(verify(&nest, &installed).is_err(), "same size, other bytes");
    fs::write(nest.binary(), b"claude").unwrap();
    let Integrity::Moved(stamp) = verify(&nest, &installed).unwrap() else {
        panic!("expected a new stamp")
    };
    assert_ne!(stamp, installed.stamp);
    fs::rename(nest.binary(), nest.dir().join("real")).unwrap();
    std::os::unix::fs::symlink(nest.dir().join("real"), nest.binary()).unwrap();
    assert!(
        verify(&nest, &installed).is_err(),
        "a link to the same bytes"
    );
}

#[test]
fn an_edit_in_place_with_the_old_mtime_is_noticed() {
    let world = World::new();
    let (nest, record) = world.installed("claude");
    let modified = fs::metadata(nest.binary()).unwrap().modified().unwrap();
    fs::write(nest.binary(), b"evil!!").unwrap();
    fs::File::options()
        .write(true)
        .open(nest.binary())
        .unwrap()
        .set_modified(modified)
        .unwrap();
    assert!(verify(&nest, &record.installed.unwrap()).is_err());
}

#[test]
fn apples_own_binary_is_not_anthropics() {
    assert!(AnthropicSignature.check("/bin/ls".as_ref()).is_err());
    assert!(AnthropicSignature.check("/nowhere".as_ref()).is_err());
}

#[test]
fn versions_cannot_leave_their_folder() {
    for good in ["2.1.330", "10.0.0", "2.1.330-beta-1"] {
        assert_eq!(good.parse::<Version>().unwrap().to_string(), good);
    }
    for bad in [
        "",
        "2.1",
        "2.1.x",
        "2..1",
        "2.1.1.1",
        "../2.1.1",
        "2.1.1-",
        "2.1.1-a/b",
        "2.1.1 ",
        "<html>",
    ] {
        assert!(bad.parse::<Version>().is_err(), "{bad}");
    }
    assert!(serde_json::from_str::<Version>("\"../x\"").is_err());
}

#[test]
fn channels_read_back_as_written() {
    for raw in ["stable", "latest", "2.1.330"] {
        assert_eq!(raw.parse::<Channel>().unwrap().to_string(), raw);
    }
    assert!("nightly".parse::<Channel>().is_err());
}

#[test]
fn the_manifest_must_hold_a_real_checksum_and_size() {
    let sha = "a".repeat(64);
    let with = |entry: String| format!("{{\"platforms\":{{\"darwin-arm64\":{entry}}}}}");
    let good = parse_manifest(
        &with(format!("{{\"checksum\":\"{sha}\",\"size\":5}}")),
        "darwin-arm64",
    )
    .unwrap();
    assert_eq!((good.sha256, good.size), (sha.clone(), 5));
    for bad in [
        with(format!("{{\"checksum\":\"{sha}\"}}")),
        with("{\"checksum\":\"abc\",\"size\":5}".into()),
        with(format!(
            "{{\"checksum\":\"{}\",\"size\":5}}",
            "A".repeat(64)
        )),
        with("{}".into()),
        "<html>".into(),
    ] {
        assert!(parse_manifest(&bad, "darwin-arm64").is_err(), "{bad}");
    }
    assert!(
        parse_manifest(
            &with(format!("{{\"checksum\":\"{sha}\",\"size\":5}}")),
            "darwin-x64"
        )
        .is_err()
    );
}
