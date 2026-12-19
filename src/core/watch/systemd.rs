//! The watch on Linux: user units of systemd. A path unit starts the
//! one-shot service when a watched place changes, a timer every hour.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Result;

use super::service::{HOURLY, Plan, RUN, Service, plain, ran};
use crate::core::fsutil::write_readable;

const NAME: &str = "envai-watch";

pub struct Systemd {
    dir: PathBuf,
    tool: OsString,
}

impl Systemd {
    pub fn new(home: &Path, tool: OsString) -> Self {
        let dir = home.join(".config/systemd/user");
        Self { dir, tool }
    }

    fn file(&self, kind: &str) -> PathBuf {
        self.dir.join(format!("{NAME}.{kind}"))
    }

    fn started(&self) -> [String; 2] {
        [format!("{NAME}.path"), format!("{NAME}.timer")]
    }
}

impl Service for Systemd {
    fn install(&self, plan: &Plan) -> Result<()> {
        let units = units(plan)?;
        fs::create_dir_all(&self.dir)?;
        for (kind, text) in [
            ("service", &units.service),
            ("path", &units.path),
            ("timer", &units.timer),
        ] {
            write_readable(&self.file(kind), text.as_bytes())?;
        }
        ran(&self.tool, &["--user", "daemon-reload"])?;
        let [path, timer] = self.started();
        ran(&self.tool, &["--user", "enable", "--now", &path, &timer])?;
        let service = format!("{NAME}.service");
        ran(&self.tool, &["--user", "start", "--no-block", &service])
    }

    fn remove(&self) -> Result<()> {
        let [path, timer] = self.started();
        let _ = ran(&self.tool, &["--user", "disable", "--now", &path, &timer]);
        for kind in ["service", "path", "timer"] {
            match fs::remove_file(self.file(kind)) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(error.into()),
                _ => {}
            }
        }
        let _ = ran(&self.tool, &["--user", "daemon-reload"]);
        Ok(())
    }

    fn unit_file(&self) -> PathBuf {
        self.file("service")
    }

    fn installed_binary(&self) -> Option<PathBuf> {
        let text = fs::read_to_string(self.file("service")).ok()?;
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix("ExecStart="))?;
        Some(PathBuf::from(first_quoted(line)?))
    }

    fn installed_env(&self, name: &str) -> Option<String> {
        let text = fs::read_to_string(self.file("service")).ok()?;
        text.lines()
            .filter_map(|line| first_quoted(line.strip_prefix("Environment=")?))
            .find_map(|pair| Some(pair.strip_prefix(name)?.strip_prefix('=')?.to_owned()))
    }
}

pub struct Units {
    pub service: String,
    pub path: String,
    pub timer: String,
}

/// The three units for `plan`.
pub fn units(plan: &Plan) -> Result<Units> {
    let mut exec = vec![quoted(plain(&plan.binary.to_string_lossy())?)];
    exec.extend(RUN.map(quoted));
    let mut service = vec![
        "[Unit]".to_owned(),
        "Description=envai watch: reads what the agents load as instructions".into(),
        String::new(),
        "[Service]".into(),
        "Type=oneshot".into(),
        format!("ExecStart={}", exec.join(" ")),
    ];
    for (name, value) in &plan.env {
        let pair = format!("{}={}", plain(name)?, plain(value)?);
        service.push(format!("Environment={}", quoted(&pair)));
    }
    let mut path = vec![
        "[Unit]".to_owned(),
        "Description=envai watch: the places the agents read".into(),
        String::new(),
        "[Path]".into(),
    ];
    for watched in &plan.paths {
        path.push(format!(
            "PathChanged={}",
            specifiers(plain(&watched.to_string_lossy())?)
        ));
    }
    path.extend([
        format!("Unit={NAME}.service"),
        String::new(),
        "[Install]".into(),
        "WantedBy=default.target".into(),
    ]);
    let timer = [
        "[Unit]".to_owned(),
        "Description=envai watch, every hour".into(),
        String::new(),
        "[Timer]".into(),
        format!("OnUnitActiveSec={HOURLY}s"),
        "OnBootSec=300s".into(),
        format!("Unit={NAME}.service"),
        String::new(),
        "[Install]".into(),
        "WantedBy=timers.target".into(),
    ];
    let end = |lines: &[String]| lines.join("\n") + "\n";
    Ok(Units {
        service: end(&service),
        path: end(&path),
        timer: end(&timer),
    })
}

/// A word in double quotes, as systemd reads it: its own escapes, and `%`
/// and `$` doubled so nothing in it is expanded.
fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' => out.push_str("%%"),
            '$' => out.push_str("$$"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A path as a unit's value: `%` doubled.
fn specifiers(text: &str) -> String {
    text.replace('%', "%%")
}

/// The first word of an `ExecStart` written by `quoted`.
fn first_quoted(line: &str) -> Option<String> {
    let mut chars = line.strip_prefix('"')?.chars();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        match c {
            '\\' => out.push(chars.next()?),
            '%' | '$' => {
                chars.next();
                out.push(c);
            }
            '"' => return Some(out),
            c => out.push(c),
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn plan() -> Plan {
        Plan {
            binary: "/opt/my \"envai\"/50%/$HOME\\bin".into(),
            paths: vec!["/u/me/.claude/skills".into(), "/u/me/100% odd".into()],
            env: vec![
                ("PATH".into(), "/usr/bin:/a b".into()),
                ("ENVAI_DIR".into(), "/t 5%".into()),
            ],
        }
    }

    #[test]
    fn every_value_of_the_units_is_escaped() {
        let units = units(&plan()).unwrap();
        let exec = r#"ExecStart="/opt/my \"envai\"/50%%/$$HOME\\bin" "watch" "--run""#;
        assert!(units.service.contains(exec), "{}", units.service);
        assert!(units.service.contains("Type=oneshot"));
        assert!(
            units
                .service
                .contains(r#"Environment="PATH=/usr/bin:/a b""#)
        );
        assert!(
            units
                .path
                .contains("PathChanged=/u/me/.claude/skills\nPathChanged=/u/me/100%% odd\n"),
            "{}",
            units.path
        );
        assert!(units.path.contains("Unit=envai-watch.service"));
        assert!(units.timer.contains("OnUnitActiveSec=3600s"));
        let broken = Plan {
            binary: "/a\nb".into(),
            ..plan()
        };
        assert!(super::units(&broken).is_err());
    }

    #[test]
    fn they_are_written_enabled_and_their_envai_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("systemctl");
        let calls = dir.path().join("calls");
        fs::write(
            &tool,
            format!("#!/bin/sh\necho \"$*\" >> {}\n", calls.display()),
        )
        .unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let service = Systemd::new(dir.path(), tool.into());
        assert_eq!(service.installed_binary(), None);
        assert_eq!(service.installed_env("PATH"), None, "nothing there");
        service.install(&plan()).unwrap();
        let user = dir.path().join(".config/systemd/user");
        assert!(user.join("envai-watch.path").exists() && user.join("envai-watch.timer").exists());
        assert_eq!(service.unit_file(), user.join("envai-watch.service"));
        assert_eq!(service.installed_binary(), Some(plan().binary));
        let env = |name| service.installed_env(name);
        assert_eq!(env("PATH").as_deref(), Some("/usr/bin:/a b"));
        assert_eq!(env("ENVAI_DIR").as_deref(), Some("/t 5%"));
        assert_eq!(env("ENVAI"), None, "a whole name");
        let said = fs::read_to_string(&calls).unwrap();
        let wanted = "--user daemon-reload\n--user enable --now envai-watch.path envai-watch.timer\n--user start --no-block envai-watch.service\n";
        assert_eq!(said, wanted);
        fs::remove_file(&calls).unwrap();
        service.remove().unwrap();
        assert!(
            !user.join("envai-watch.service").exists() && !user.join("envai-watch.path").exists()
        );
        let said = fs::read_to_string(&calls).unwrap();
        assert_eq!(
            said,
            "--user disable --now envai-watch.path envai-watch.timer\n--user daemon-reload\n"
        );
        service.remove().unwrap();
    }
}
