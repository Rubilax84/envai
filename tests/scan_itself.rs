//! An agent started in a folder that holds its own programs (`/`): the
//! envai that scans is not in its way, any other program still is.
mod support;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use envai::core::fsutil::when_not_busy;
use support::cli::said;

/// A computer of its own: an envai installed as Homebrew does it, a link to
/// a folder of its version, and Antigravity with the room's entry for it.
struct Computer {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Computer {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let computer = Self { _dir: dir, root };
        computer.install("1.0.0");
        let entry = serde_json::json!({ "mcpServers": { "envai-room": {
            "command": computer.envai(), "args": ["room", "serve"],
        }}});
        let config = computer.root.join("home/.gemini/config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("mcp_config.json"), entry.to_string()).unwrap();
        computer
    }

    /// The link every version is started by.
    fn envai(&self) -> PathBuf {
        self.root.join("brew/bin/envai")
    }

    fn keg(&self, version: &str) -> PathBuf {
        let cellar = self.root.join("brew/Cellar/envai");
        cellar.join(version).join("bin/envai")
    }

    fn install(&self, version: &str) {
        let (keg, link) = (self.keg(version), self.envai());
        fs::create_dir_all(keg.parent().unwrap()).unwrap();
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_envai"), &keg).unwrap();
        let _ = fs::remove_file(&link);
        symlink(&keg, &link).unwrap();
    }

    /// What the shell asks before `agy` starts in `/`, of the envai at
    /// `envai`.
    fn guard(&self, envai: &Path) -> (bool, String) {
        let mut guard = Command::new(envai);
        guard
            .args(["scan", "antigravity", "--guard"])
            .current_dir(&self.root)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", self.root.join("home"))
            .stdin(Stdio::null());
        said(&when_not_busy(|| guard.output()).unwrap())
    }
}

#[test]
fn the_rooms_entry_does_not_keep_antigravity_from_starting_nor_after_an_upgrade() {
    let computer = Computer::new();
    let (went, told) = computer.guard(&computer.envai());
    assert!(went, "{told}");
    computer.install("1.0.1");
    fs::remove_file(computer.keg("1.0.0")).unwrap();
    let (went, told) = computer.guard(&computer.envai());
    assert!(went, "nothing to trust anew: {told}");
}

#[test]
fn another_program_in_envais_place_is_still_refused() {
    let computer = Computer::new();
    let keg = computer.keg("1.0.0");
    // Larger than what is read whole, as a real one is, and a small one.
    for size in [2 * 1024 * 1024, 64] {
        let mut other = b"\xCF\xFA\xED\xFE".to_vec();
        other.resize(size, 0xFF);
        fs::remove_file(&keg).unwrap();
        fs::write(&keg, other).unwrap();
        fs::set_permissions(&keg, fs::Permissions::from_mode(0o755)).unwrap();
        // Asked of an envai elsewhere: the one swapped in is never run.
        let (went, told) = computer.guard(Path::new(env!("CARGO_BIN_EXE_envai")));
        assert!(!went, "{size}: {told}");
        assert!(told.contains("brew/Cellar/envai/1.0.0/bin/envai"), "{told}");
    }
}

#[test]
fn another_program_beside_envai_is_still_refused() {
    let computer = Computer::new();
    let other = computer.root.join("brew/bin/other");
    fs::write(&other, b"\x7fELF program").unwrap();
    let config = computer.root.join("home/.gemini/config/mcp_config.json");
    let entries = serde_json::json!({ "mcpServers": {
        "envai-room": { "command": computer.envai(), "args": ["room", "serve"] },
        "other": { "command": other },
    }});
    fs::write(config, entries.to_string()).unwrap();
    let (went, told) = computer.guard(&computer.envai());
    assert!(!went && told.contains("brew/bin/other"), "{told}");
    assert!(!told.contains("Cellar/envai"), "{told}");
}
