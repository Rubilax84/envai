use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
}

/// What `which --quiet` exits with when it cannot tell. Anything else that is
/// not success means the usual Claude, and a wrong guess is another account.
pub const CANNOT_TELL: i32 = 2;

const POSIX: &str = r#"# envai: `claude` runs the folder's own Claude inside a nest.
unalias claude 2>/dev/null
function claude {
  local nest=0
  command envai which --quiet 2>/dev/null || nest=$?
  case $nest in
    0) command envai run -- "$@" ;;
    2) command envai which >/dev/null ;;
    *) command claude "$@" ;;
  esac
}
"#;

const FISH: &str = r#"# envai: `claude` runs the folder's own Claude inside a nest.
function claude --wraps claude
  command envai which --quiet 2>/dev/null
  switch $status
    case 0
      command envai run -- $argv
    case 2
      command envai which >/dev/null
    case '*'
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

    /// Quiet in a terminal where envai is gone or not in PATH.
    pub fn rc_line(self) -> &'static str {
        match self {
            Self::Zsh => r#"if command -v envai >/dev/null; then eval "$(envai shell zsh)"; fi"#,
            Self::Bash => r#"if command -v envai >/dev/null; then eval "$(envai shell bash)"; fi"#,
            Self::Fish => "type -q envai; and envai shell fish | source",
        }
    }

    /// What every form of the line has in common, the older ones included.
    fn call(self) -> &'static str {
        match self {
            Self::Zsh => "envai shell zsh",
            Self::Bash => "envai shell bash",
            Self::Fish => "envai shell fish",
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
