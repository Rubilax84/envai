use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
}

const POSIX: &str = r#"# claude-nest: `claude` runs the folder's own Claude inside a nest.
unalias claude 2>/dev/null
function claude {
  if command claude-nest which --quiet 2>/dev/null; then
    command claude-nest run -- "$@"
  else
    command claude "$@"
  fi
}
"#;

const FISH: &str = r#"# claude-nest: `claude` runs the folder's own Claude inside a nest.
function claude --wraps claude
  if command claude-nest which --quiet 2>/dev/null
    command claude-nest run -- $argv
  else
    command claude $argv
  end
end
"#;

impl Shell {
    pub fn parse(raw: &str) -> Result<Self> {
        match Path::new(raw).file_name().and_then(|name| name.to_str()) {
            Some("zsh") => Ok(Self::Zsh),
            Some("bash") => Ok(Self::Bash),
            Some("fish") => Ok(Self::Fish),
            _ => bail!("expected zsh, bash or fish, got '{raw}'"),
        }
    }

    pub fn hook(self) -> &'static str {
        match self {
            Self::Zsh | Self::Bash => POSIX,
            Self::Fish => FISH,
        }
    }

    /// Quiet in a terminal where claude-nest is gone or not in PATH.
    pub fn rc_line(self) -> &'static str {
        match self {
            Self::Zsh => {
                r#"if command -v claude-nest >/dev/null; then eval "$(claude-nest shell zsh)"; fi"#
            }
            Self::Bash => {
                r#"if command -v claude-nest >/dev/null; then eval "$(claude-nest shell bash)"; fi"#
            }
            Self::Fish => "type -q claude-nest; and claude-nest shell fish | source",
        }
    }

    /// What every form of the line has in common, the older ones included.
    fn call(self) -> &'static str {
        match self {
            Self::Zsh => "claude-nest shell zsh",
            Self::Bash => "claude-nest shell bash",
            Self::Fish => "claude-nest shell fish",
        }
    }

    /// The file it reads in a new terminal. Bash reads the first of three, so
    /// a new one must not push the person's own aside.
    fn rc_file(self, dir: &Path) -> PathBuf {
        match self {
            Self::Zsh => dir.join(".zshrc"),
            Self::Fish => dir.join(".config/fish/config.fish"),
            Self::Bash => [".bash_profile", ".bash_login", ".profile"]
                .map(|name| dir.join(name))
                .into_iter()
                .find(|file| file.exists())
                .unwrap_or_else(|| dir.join(".bash_profile")),
        }
    }
}

/// The person's shell and the file it starts from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Terminal {
    pub shell: Shell,
    pub rc_file: PathBuf,
}

impl Terminal {
    /// Zsh alone can keep its files away from home.
    pub fn new(shell: Shell, home: &Path, zdotdir: Option<&Path>) -> Self {
        let dir = zdotdir
            .filter(|dir| shell == Shell::Zsh && dir.is_absolute())
            .unwrap_or(home);
        Self {
            shell,
            rc_file: shell.rc_file(dir),
        }
    }

    pub fn is_hooked(&self) -> bool {
        std::fs::read_to_string(&self.rc_file).is_ok_and(|text| {
            text.lines()
                .map(str::trim_start)
                .any(|line| !line.starts_with('#') && line.contains(self.shell.call()))
        })
    }

    /// Adds the line once; a second call changes nothing.
    pub fn add_hook(&self) -> Result<bool> {
        use std::io::Write;
        if self.is_hooked() {
            return Ok(false);
        }
        if let Some(parent) = self.rc_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut rc = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.rc_file)?;
        writeln!(rc, "\n{}", self.shell.rc_line())?;
        Ok(true)
    }
}
