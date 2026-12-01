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

    pub fn rc_file(self, home: &Path) -> PathBuf {
        home.join(match self {
            Self::Zsh => ".zshrc",
            Self::Bash => ".bash_profile",
            Self::Fish => ".config/fish/config.fish",
        })
    }

    pub fn rc_line(self) -> &'static str {
        match self {
            Self::Zsh => "eval \"$(claude-nest shell zsh)\"",
            Self::Bash => "eval \"$(claude-nest shell bash)\"",
            Self::Fish => "claude-nest shell fish | source",
        }
    }

    pub fn is_hooked(self, home: &Path) -> bool {
        std::fs::read_to_string(self.rc_file(home))
            .is_ok_and(|text| text.lines().any(|line| line.trim() == self.rc_line()))
    }

    /// Adds the line once; a second call changes nothing.
    pub fn add_hook(self, home: &Path) -> Result<bool> {
        use std::io::Write;
        if self.is_hooked(home) {
            return Ok(false);
        }
        let file = self.rc_file(home);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut rc = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(file)?;
        writeln!(rc, "\n{}", self.rc_line())?;
        Ok(true)
    }
}
