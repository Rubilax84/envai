//! Claude Code's builds by platform, and the manifest that names their
//! checksums, believed only under Anthropic's signature.

mod support;

use std::cell::Cell;
use std::fs;
use std::io::{Cursor, Read};
use std::path::Path;

use anyhow::Result;
use envai::core::doctor::{Examined, Verdict, examine};
use envai::core::install::{Installer, Quiet, binary_signature};
use envai::core::os::Os;
use envai::core::platform::{Platform, is_musl};
use envai::core::release::{Line, ReleaseSource, Version, parse_manifest};
use envai::core::release_key::{ANTHROPIC_FINGERPRINT, ReleaseKey};
use envai::core::signed::{FIRST_SIGNED, Proof, SignedReleases, proof};
use sha2::{Digest, Sha256};
use support::*;

const BINARY: &[u8] = b"claude";
const REAL: &str = include_str!("fixtures/claude-2.1.332/manifest.json");
const REAL_SIGNATURE: &str = include_str!("fixtures/claude-2.1.332/manifest.json.sig");

/// A release as published: its manifest and, where there is one, the
/// signature over it. Counts how often the manifest was asked for.
struct Published {
    manifest: String,
    signature: Option<String>,
    asked: Cell<u32>,
}

impl Published {
    fn signed_by(key: &TestKey) -> Self {
        let manifest = manifest(BINARY);
        Self {
            signature: Some(key.sign(&manifest)),
            manifest,
            asked: Cell::new(0),
        }
    }
}

impl ReleaseSource for Published {
    fn newest(&self, _: Line) -> Result<Version> {
        "2.1.330".parse()
    }

    fn manifest(&self, _: &Version) -> Result<String> {
        self.asked.set(self.asked.get() + 1);
        Ok(self.manifest.clone())
    }

    fn manifest_signature(&self, _: &Version) -> Result<Option<String>> {
        Ok(self.signature.clone())
    }

    fn open(&self, _: &Version, _: Platform) -> Result<Box<dyn Read>> {
        Ok(Box::new(Cursor::new(BINARY.to_vec())))
    }
}

fn releases(source: &Published, platform: Platform) -> SignedReleases<'_> {
    SignedReleases {
        source,
        key: test_key().pinned(),
        platform,
    }
}

fn checksum() -> String {
    hex::encode(Sha256::digest(BINARY))
}

#[test]
fn each_system_and_processor_has_its_build() {
    let root = tempfile::tempdir().unwrap();
    let on = |os, arch| Platform::of(os, arch, root.path());
    for (os, arch, platform, name) in [
        (Os::Mac, "aarch64", Platform::DarwinArm64, "darwin-arm64"),
        (Os::Mac, "x86_64", Platform::DarwinX64, "darwin-x64"),
        (Os::Linux, "aarch64", Platform::LinuxArm64, "linux-arm64"),
        (Os::Linux, "x86_64", Platform::LinuxX64, "linux-x64"),
    ] {
        assert_eq!(on(os, arch).unwrap(), platform);
        assert_eq!((platform.name(), platform.os()), (name, os));
    }
    for os in [Os::Mac, Os::Linux] {
        let refused = on(os, "riscv64").unwrap_err().to_string();
        assert!(refused.contains("no build for riscv64"), "{refused}");
    }
}

/// musl's loader with no glibc beside it, as on Alpine.
#[test]
fn musl_is_told_by_its_loader() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    let put = |file: &str| {
        let file = root.join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "").unwrap();
    };
    put("lib/ld-musl-aarch64.so.1");
    put("lib/ld-musl-x86_64.so.1");
    assert!(is_musl(root, "aarch64") && is_musl(root, "x86_64"));
    for (arch, platform, name) in [
        ("aarch64", Platform::LinuxArm64Musl, "linux-arm64-musl"),
        ("x86_64", Platform::LinuxX64Musl, "linux-x64-musl"),
    ] {
        assert_eq!(Platform::of(Os::Linux, arch, root).unwrap(), platform);
        assert_eq!((platform.name(), platform.os()), (name, Os::Linux));
    }
    let mac = Platform::of(Os::Mac, "aarch64", root).unwrap();
    assert_eq!(mac, Platform::DarwinArm64, "a Mac has no musl build");
    put("lib/ld-linux-aarch64.so.1");
    put("lib64/ld-linux-x86-64.so.2");
    assert!(!is_musl(root, "aarch64") && !is_musl(root, "x86_64"));
    let glibc = Platform::of(Os::Linux, "x86_64", root).unwrap();
    assert_eq!(glibc, Platform::LinuxX64, "glibc beside musl wins");
}

#[test]
fn manifests_are_signed_from_2_1_89_on() {
    assert_eq!(FIRST_SIGNED, "2.1.89");
    for (raw, mac, linux) in [
        ("2.1.89", Proof::SignedManifest, Proof::SignedManifest),
        ("2.1.100", Proof::SignedManifest, Proof::SignedManifest),
        ("3.0.0", Proof::SignedManifest, Proof::SignedManifest),
        ("2.1.88", Proof::SignedBinary, Proof::Nothing),
        ("1.9.999", Proof::SignedBinary, Proof::Nothing),
    ] {
        assert_eq!(proof(Os::Mac, &version(raw)), mac, "{raw}");
        assert_eq!(proof(Os::Linux, &version(raw)), linux, "{raw}");
    }
}

#[test]
fn a_manifest_signed_by_the_trusted_key_is_believed() {
    let published = Published::signed_by(test_key());
    for platform in [Platform::DarwinArm64, Platform::LinuxX64Musl] {
        let artifact = releases(&published, platform)
            .artifact(&version("2.1.330"))
            .unwrap();
        assert_eq!(artifact.sha256, checksum());
        assert_eq!(artifact.size, BINARY.len() as u64);
    }
}

fn refusal(published: &Published, platform: Platform, raw: &str) -> String {
    let refused = releases(published, platform).artifact(&version(raw));
    format!("{:#}", refused.unwrap_err())
}

#[test]
fn a_manifest_changed_after_signing_is_refused() {
    let mut published = Published::signed_by(test_key());
    published.manifest = published.manifest.replace(&checksum(), &"0".repeat(64));
    for platform in [Platform::DarwinArm64, Platform::LinuxArm64] {
        let said = refusal(&published, platform, "2.1.330");
        assert!(said.contains("is not signed by Anthropic"), "{said}");
        assert!(said.contains("does not match"), "{said}");
    }
}

#[test]
fn a_manifest_signed_by_another_key_is_refused() {
    let published = Published::signed_by(stranger_key());
    for platform in [Platform::DarwinX64, Platform::LinuxX64] {
        let said = refusal(&published, platform, "2.1.89");
        assert!(said.contains("is not signed by Anthropic"), "{said}");
    }
}

#[test]
fn a_signed_version_without_its_signature_is_refused() {
    let mut published = Published::signed_by(test_key());
    published.signature = None;
    for platform in [Platform::DarwinArm64, Platform::LinuxArm64] {
        let said = refusal(&published, platform, "2.1.89");
        assert!(said.contains("has no signature on its manifest"), "{said}");
    }
}

#[test]
fn a_signature_that_is_not_one_is_refused() {
    let mut published = Published::signed_by(test_key());
    published.signature = Some("not a signature".into());
    let said = refusal(&published, Platform::LinuxX64, "2.1.330");
    assert!(said.contains("the signature is not readable"), "{said}");
}

/// Nothing vouches for it there, so nothing is even asked for.
#[test]
fn a_version_before_signatures_is_refused_on_linux() {
    let published = Published::signed_by(test_key());
    let said = refusal(&published, Platform::LinuxArm64, "2.1.88");
    assert!(said.contains("cannot be installed on Linux"), "{said}");
    assert!(said.contains("Choose 2.1.89 or newer"), "{said}");
    assert_eq!(published.asked.get(), 0);
}

/// A Mac still checks the binary's own signature, and the checksum.
#[test]
fn a_version_before_signatures_takes_the_old_way_on_a_mac() {
    let world = World::new();
    let mut unsigned = Published::signed_by(test_key());
    unsigned.signature = None;
    let install = |source: &Published, signature: &FakeSignature| {
        let installer = Installer {
            releases: releases(source, Platform::DarwinArm64),
            signature,
            cache_dir: world.paths.cache_dir.clone(),
            official_versions: world.paths.official_versions(),
        };
        installer.install(&world.nest(), &version("2.1.88"), &Quiet)
    };
    let installed = install(&unsigned, &FakeSignature::valid()).unwrap();
    assert_eq!(installed.sha256, checksum());
    assert_eq!(unsigned.asked.get(), 1);
    fs::remove_dir_all(&world.paths.cache_dir).unwrap();
    let forged = install(&unsigned, &FakeSignature::forged()).unwrap_err();
    assert!(forged.to_string().contains("not signed"), "{forged}");
    unsigned.manifest = unsigned.manifest.replace(&checksum(), &"0".repeat(64));
    let changed = install(&unsigned, &FakeSignature::valid()).unwrap_err();
    assert!(
        changed.to_string().contains("published checksum"),
        "{changed}"
    );
}

/// A real manifest of Anthropic's, checked against the key envai carries.
#[test]
fn anthropics_own_manifest_holds_under_the_key_envai_carries() {
    let key = ReleaseKey::anthropic();
    key.verify(REAL.as_bytes(), REAL_SIGNATURE).unwrap();
    let changed = REAL.replacen("2.1.332", "2.1.333", 1);
    assert!(key.verify(changed.as_bytes(), REAL_SIGNATURE).is_err());
    let published = Published {
        manifest: REAL.into(),
        signature: Some(REAL_SIGNATURE.into()),
        asked: Cell::new(0),
    };
    let anthropic = SignedReleases {
        source: &published,
        key: ReleaseKey::anthropic(),
        platform: Platform::LinuxArm64,
    };
    let artifact = anthropic.artifact(&version("2.1.332")).unwrap();
    assert_eq!(artifact, parse_manifest(REAL, "linux-arm64").unwrap());
    let ours = Published::signed_by(test_key());
    let anthropic = SignedReleases {
        source: &ours,
        ..anthropic
    };
    assert!(anthropic.artifact(&version("2.1.330")).is_err());
}

/// A key is believed only with the fingerprint it was pinned to.
#[test]
fn a_key_that_is_not_the_pinned_one_is_refused() {
    let manifest = manifest(BINARY);
    let signature = test_key().sign(&manifest);
    let swapped = ReleaseKey::pinned(test_key().armored(), ANTHROPIC_FINGERPRINT.into());
    let said = format!(
        "{:#}",
        swapped.verify(manifest.as_bytes(), &signature).unwrap_err()
    );
    assert!(said.contains("not the one envai trusts"), "{said}");
    let lower = test_key().fingerprint().to_lowercase();
    let pinned = ReleaseKey::pinned(test_key().armored(), lower);
    pinned.verify(manifest.as_bytes(), &signature).unwrap();
    let garbage = ReleaseKey::pinned("not a key".into(), ANTHROPIC_FINGERPRINT.into());
    let said = format!("{:#}", garbage.verify(b"", &signature).unwrap_err());
    assert!(said.contains("the signing key is not readable"), "{said}");
}

/// On Linux there is no signature on the binary to check; on a Mac there is.
#[test]
fn the_binarys_own_signature_is_checked_on_a_mac_alone() {
    let anything = Path::new("/nowhere");
    assert!(binary_signature(Os::Linux).check(anything).is_ok());
    assert!(binary_signature(Os::Mac).check(anything).is_err());
}

#[test]
fn the_doctor_says_what_vouches_for_a_build_on_linux() {
    let world = World::new();
    let (nest, record) = world.installed("#!/bin/sh\n");
    let linux = world.paths_of(Os::Linux);
    for sandboxed in [false, true] {
        let findings = examine(&Examined {
            nest: &nest,
            record: &record,
            paths: &linux,
            terminal: None,
            sandboxed,
            path: None,
        });
        let signed = findings.iter().find(|f| f.title == "Signed by Anthropic");
        let signed = signed.unwrap();
        assert_eq!(signed.verdict, Verdict::Good);
        assert!(signed.detail.contains("manifest Anthropic signed"));
    }
}

/// A manifest signed as truly, but of another version, served in its place.
#[test]
fn a_signed_manifest_of_another_version_is_refused() {
    let older = manifest(BINARY).replace("\"2.1.330\"", "\"2.1.95\"");
    let mut published = Published::signed_by(test_key());
    published.signature = Some(test_key().sign(&older));
    published.manifest = older;
    for platform in [Platform::DarwinArm64, Platform::LinuxX64] {
        let said = refusal(&published, platform, "2.1.330");
        assert!(said.contains("is of Claude 2.1.95, not 2.1.330"), "{said}");
    }
    let named = releases(&published, Platform::LinuxX64).artifact(&version("2.1.95"));
    assert_eq!(
        named.unwrap().sha256,
        checksum(),
        "asked for by its own version"
    );
}

#[test]
fn a_signed_manifest_that_does_not_say_its_version_is_refused() {
    for named in [None, Some("2.1.330x"), Some("")] {
        let mut manifest: serde_json::Value = serde_json::from_str(&manifest(BINARY)).unwrap();
        match named {
            None => drop(manifest.as_object_mut().unwrap().remove("version")),
            Some(named) => manifest["version"] = named.into(),
        }
        let manifest = manifest.to_string();
        let published = Published {
            signature: Some(test_key().sign(&manifest)),
            manifest,
            asked: Cell::new(0),
        };
        let said = refusal(&published, Platform::LinuxArm64, "2.1.330");
        assert!(
            said.contains("does not say its version"),
            "{named:?} {said}"
        );
    }
}
