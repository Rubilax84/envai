//! The watch on macOS: a LaunchAgent of the person's own, started by
//! launchd when a watched place changes, every hour, and when loaded.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::service::{HOURLY, LABEL, Plan, RUN, Service, plain, ran};
use crate::core::fsutil::write_readable;

/// The least time between two runs, as launchd counts it.
const THROTTLE: u64 = 15;

pub struct Launchd {
    home: PathBuf,
    plist: PathBuf,
    tool: OsString,
}

impl Launchd {
    pub fn new(home: &Path, tool: OsString) -> Self {
        let plist = home
            .join("Library/LaunchAgents")
            .join(format!("{LABEL}.plist"));
        let home = home.to_path_buf();
        Self { home, plist, tool }
    }

    /// The person's own launchd domain, by the owner of their home folder.
    fn domain(&self) -> Result<String> {
        let uid = fs::metadata(&self.home)?.uid();
        Ok(format!("gui/{uid}"))
    }
}

impl Service for Launchd {
    fn install(&self, plan: &Plan) -> Result<()> {
        let text = plist(plan)?;
        let dir = self
            .plist
            .parent()
            .context("no folder for the LaunchAgent")?;
        fs::create_dir_all(dir)?;
        write_readable(&self.plist, text.as_bytes())?;
        let domain = self.domain()?;
        // One loaded before is unloaded first; none loaded is no error.
        let _ = ran(&self.tool, &["bootout", &format!("{domain}/{LABEL}")]);
        let plist = self.plist.to_string_lossy();
        ran(&self.tool, &["bootstrap", &domain, &plist])
    }

    fn remove(&self) -> Result<()> {
        if let Ok(domain) = self.domain() {
            let _ = ran(&self.tool, &["bootout", &format!("{domain}/{LABEL}")]);
        }
        match fs::remove_file(&self.plist) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(error.into()),
            _ => Ok(()),
        }
    }

    fn unit_file(&self) -> PathBuf {
        self.plist.clone()
    }

    fn installed_binary(&self) -> Option<PathBuf> {
        let text = fs::read_to_string(&self.plist).ok()?;
        string_after(&text, "ProgramArguments").map(PathBuf::from)
    }

    fn installed_env(&self, name: &str) -> Option<String> {
        let text = fs::read_to_string(&self.plist).ok()?;
        let (_, env) = text.split_once("<key>EnvironmentVariables</key>")?;
        let (env, _) = env.split_once("</dict>")?;
        string_after(env, name)
    }
}

/// The first string after the key `name` in a plist written by `plist`.
fn string_after(text: &str, name: &str) -> Option<String> {
    let (_, after) = text.split_once(&format!("<key>{}</key>", escaped(name)))?;
    let (_, after) = after.split_once("<string>")?;
    let (first, _) = after.split_once("</string>")?;
    Some(unescaped(first))
}

/// The LaunchAgent for `plan`, every string escaped as XML.
pub fn plist(plan: &Plan) -> Result<String> {
    let string = |text: &str| -> Result<String> {
        Ok(format!("<string>{}</string>", escaped(plain(text)?)))
    };
    let mut lines = vec![
        r#"<?xml version="1.0" encoding="UTF-8"?>"#.to_owned(),
        r#"<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">"#.into(),
        r#"<plist version="1.0">"#.into(),
        "<dict>".into(),
        "  <key>Label</key>".into(),
        format!("  {}", string(LABEL)?),
        "  <key>ProgramArguments</key>".into(),
        "  <array>".into(),
        format!("    {}", string(&plan.binary.to_string_lossy())?),
    ];
    for arg in RUN {
        lines.push(format!("    {}", string(arg)?));
    }
    lines.push("  </array>".into());
    if !plan.env.is_empty() {
        lines.push("  <key>EnvironmentVariables</key>".into());
        lines.push("  <dict>".into());
        for (name, value) in &plan.env {
            lines.push(format!("    <key>{}</key>", escaped(plain(name)?)));
            lines.push(format!("    {}", string(value)?));
        }
        lines.push("  </dict>".into());
    }
    lines.push("  <key>WatchPaths</key>".into());
    lines.push("  <array>".into());
    for path in &plan.paths {
        lines.push(format!("    {}", string(&path.to_string_lossy())?));
    }
    lines.push("  </array>".into());
    lines.extend([
        "  <key>StartInterval</key>".into(),
        format!("  <integer>{HOURLY}</integer>"),
        "  <key>ThrottleInterval</key>".into(),
        format!("  <integer>{THROTTLE}</integer>"),
        "  <key>RunAtLoad</key>".into(),
        "  <true/>".into(),
        "  <key>ProcessType</key>".into(),
        "  <string>Background</string>".into(),
        "</dict>".into(),
        "</plist>".into(),
    ]);
    Ok(lines.join("\n") + "\n")
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn unescaped(text: &str) -> String {
    let pairs = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&apos;", "'"),
        ("&amp;", "&"),
    ];
    pairs
        .iter()
        .fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn plan() -> Plan {
        Plan {
            binary: "/opt/a&b/envai".into(),
            paths: vec!["/u/me/.claude/skills".into(), "/u/me/<odd>\"'".into()],
            env: vec![
                ("PATH".into(), "/usr/bin:/x&y".into()),
                ("ENVAI_DIR".into(), "/t&ry".into()),
            ],
        }
    }

    #[test]
    fn every_string_of_the_plist_is_escaped() {
        let text = plist(&plan()).unwrap();
        assert!(text.contains("<string>/opt/a&amp;b/envai</string>\n    <string>watch</string>\n    <string>--run</string>"), "{text}");
        assert!(
            text.contains("<string>/u/me/&lt;odd&gt;&quot;&apos;</string>"),
            "{text}"
        );
        assert!(
            text.contains("<key>PATH</key>\n    <string>/usr/bin:/x&amp;y</string>"),
            "{text}"
        );
        assert!(text.contains("<key>StartInterval</key>\n  <integer>3600</integer>"));
        assert!(text.contains("<key>ThrottleInterval</key>\n  <integer>15</integer>"));
        assert!(text.contains("<key>RunAtLoad</key>\n  <true/>"));
        let quiet = plist(&Plan {
            env: vec![],
            ..plan()
        })
        .unwrap();
        assert!(!quiet.contains("EnvironmentVariables"));
        let broken = Plan {
            paths: vec!["/a\nb".into()],
            ..plan()
        };
        assert!(plist(&broken).is_err(), "a line break is not written");
    }

    #[test]
    fn it_is_written_loaded_again_and_its_envai_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let tool = dir.path().join("launchctl");
        let calls = dir.path().join("calls");
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> {}\n[ \"$1\" = bootout ] && exit 3\nexit 0\n",
            calls.display()
        );
        fs::write(&tool, script).unwrap();
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755)).unwrap();
        let service = Launchd::new(dir.path(), tool.clone().into());
        assert_eq!(service.installed_binary(), None);
        assert_eq!(service.installed_env("PATH"), None, "nothing there");
        let bare = Plan {
            env: vec![],
            ..plan()
        };
        fs::create_dir_all(service.unit_file().parent().unwrap()).unwrap();
        fs::write(service.unit_file(), super::plist(&bare).unwrap()).unwrap();
        assert_eq!(service.installed_env("PATH"), None, "no environment");
        service.install(&plan()).unwrap();
        let env = |name| service.installed_env(name);
        assert_eq!(env("PATH").as_deref(), Some("/usr/bin:/x&y"));
        assert_eq!(env("ENVAI_DIR").as_deref(), Some("/t&ry"));
        for outside in ["ProgramArguments", "WatchPaths"] {
            assert_eq!(env(outside), None, "outside the environment");
        }
        let plist = dir
            .path()
            .join("Library/LaunchAgents/dev.envai.watch.plist");
        assert_eq!(service.unit_file(), plist);
        assert_eq!(service.installed_binary(), Some("/opt/a&b/envai".into()));
        let uid = fs::metadata(&plist).unwrap().uid();
        let said = fs::read_to_string(&calls).unwrap();
        let wanted = format!(
            "bootout gui/{uid}/dev.envai.watch\nbootstrap gui/{uid} {}\n",
            plist.display()
        );
        assert_eq!(said, wanted);
        fs::remove_file(&calls).unwrap();
        service.remove().unwrap();
        assert!(!plist.exists());
        service.remove().unwrap();
        let said = fs::read_to_string(&calls).unwrap();
        let bootout = format!("bootout gui/{uid}/dev.envai.watch\n");
        assert_eq!(said, bootout.repeat(2), "unloaded with its file gone too");
        let failing = dir.path().join("failing");
        fs::write(
            &failing,
            "#!/bin/sh\necho 'Bootstrap failed: 5' >&2\nexit 5\n",
        )
        .unwrap();
        fs::set_permissions(&failing, fs::Permissions::from_mode(0o755)).unwrap();
        let error = Launchd::new(dir.path(), failing.into())
            .install(&plan())
            .unwrap_err();
        assert!(
            error.to_string().ends_with("Bootstrap failed: 5"),
            "{error}"
        );
        assert!(
            error.to_string().starts_with("failing bootstrap "),
            "{error}"
        );
    }
}
