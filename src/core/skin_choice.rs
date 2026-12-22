//! Which skin of the dashboard the person chose: one name in a file of its
//! own, so an envai that knows no skins never meets it. What the names mean
//! is not known here. A name some other envai wrote stays until the person
//! chooses again.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read};
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use rustix::fs::OFlags;

use super::fsutil::{private_dir, write_atomic};
use super::paths::Paths;

/// Longer than any name.
const MOST_BYTES: u64 = 64;

pub fn file(paths: &Paths) -> PathBuf {
    paths.config_dir.join("skin")
}

/// The name in the file, without the line's end an editor adds; none where
/// there is no file.
pub fn kept(paths: &Paths) -> Result<Option<String>> {
    let path = file(paths);
    // Opened without waiting: a pipe nobody writes to would hold envai.
    let opened = OpenOptions::new()
        .read(true)
        .custom_flags(OFlags::NONBLOCK.bits() as i32)
        .open(&path);
    let name = match opened {
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => Err(error.into()),
        Ok(file) => name_in(file),
    };
    name.map(Some)
        .with_context(|| format!("cannot read {}", path.display()))
}

/// Only a regular file is read, and no more of it than a name takes.
fn name_in(file: File) -> Result<String> {
    if !file.metadata()?.is_file() {
        bail!("it is not a file")
    }
    let mut bytes = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MOST_BYTES {
        bail!("it is too long for a name")
    }
    let text = String::from_utf8(bytes).ok().context("it is not text")?;
    Ok(text.strip_suffix('\n').unwrap_or(&text).to_owned())
}

pub fn keep(paths: &Paths, name: &str) -> Result<()> {
    private_dir(&paths.config_dir)?;
    write_atomic(&file(paths), name.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    struct Home {
        _dir: tempfile::TempDir,
        paths: Paths,
    }

    impl Home {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::new(dir.path(), Some(&dir.path().join("envai")));
            fs::create_dir_all(&paths.config_dir).unwrap();
            Self { _dir: dir, paths }
        }

        fn holding(text: impl AsRef<[u8]>) -> Self {
            let home = Self::new();
            fs::write(file(&home.paths), text).unwrap();
            home
        }

        fn kept(&self) -> Result<Option<String>, String> {
            kept(&self.paths).map_err(|error| format!("{error:#}"))
        }
    }

    #[test]
    fn no_file_is_no_choice() {
        assert_eq!(Home::new().kept(), Ok(None));
    }

    #[test]
    fn a_name_is_read_as_it_stands_but_for_the_end_of_its_line() {
        for (text, name) in [
            ("neon", "neon"),
            ("neon\n", "neon"),
            ("neon\n\n", "neon\n"),
            (" Neon ", " Neon "),
            ("", ""),
        ] {
            assert_eq!(
                Home::holding(text).kept(),
                Ok(Some(name.into())),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_file_longer_than_a_name_is_refused_and_one_as_long_is_not() {
        let most = "n".repeat(MOST_BYTES as usize);
        assert_eq!(Home::holding(&most).kept(), Ok(Some(most.clone())));
        let error = Home::holding(most + "n").kept().unwrap_err();
        assert!(error.contains("too long"), "{error}");
    }

    #[test]
    fn what_is_no_text_is_refused() {
        let error = Home::holding([0xff, 0xfe]).kept().unwrap_err();
        assert!(error.contains("not text"), "{error}");
    }

    #[test]
    fn a_folder_and_a_file_nobody_may_read_are_told_of() {
        let home = Home::new();
        fs::create_dir(file(&home.paths)).unwrap();
        let error = home.kept().unwrap_err();
        assert!(
            error.contains("cannot read") && error.contains("not a file"),
            "{error}"
        );

        let home = Home::holding("neon");
        let closed = fs::Permissions::from_mode(0o000);
        fs::set_permissions(file(&home.paths), closed).unwrap();
        let error = home.kept().unwrap_err();
        assert!(error.contains("cannot read"), "{error}");
    }

    #[test]
    fn a_link_is_read_as_the_file_it_leads_to() {
        let home = Home::new();
        let named = home.paths.config_dir.join("elsewhere");
        symlink(&named, file(&home.paths)).unwrap();
        assert_eq!(home.kept(), Ok(None), "it leads nowhere");
        fs::write(&named, "neon").unwrap();
        assert_eq!(home.kept(), Ok(Some("neon".into())));
    }

    #[test]
    fn a_pipe_is_refused_and_never_waited_on() {
        let home = Home::new();
        let mut mkfifo = std::process::Command::new("mkfifo");
        assert!(mkfifo.arg(file(&home.paths)).status().unwrap().success());
        let (tell, told) = mpsc::channel();
        std::thread::spawn(move || tell.send(home.kept()));
        let kept = told.recv_timeout(Duration::from_secs(5)).expect("it waits");
        assert!(kept.unwrap_err().contains("not a file"));
    }

    #[test]
    fn a_choice_is_kept_for_its_owner_alone_and_takes_the_place_of_the_last() {
        let home = Home::new();
        fs::remove_dir(&home.paths.config_dir).unwrap();
        keep(&home.paths, "neon").unwrap();
        keep(&home.paths, "classic").unwrap();
        assert_eq!(fs::read_to_string(file(&home.paths)).unwrap(), "classic");
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&file(&home.paths)), 0o600);
        assert_eq!(mode(&home.paths.config_dir), 0o700);
        assert_eq!(fs::read_dir(&home.paths.config_dir).unwrap().count(), 1);
    }

    #[test]
    fn one_that_cannot_be_kept_is_an_error() {
        let home = Home::new();
        fs::remove_dir(&home.paths.config_dir).unwrap();
        fs::write(&home.paths.config_dir, "").unwrap();
        assert!(keep(&home.paths, "neon").is_err());
    }
}
