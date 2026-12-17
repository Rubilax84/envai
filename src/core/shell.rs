use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use super::agent::AgentKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shell {
    Zsh,
    Bash,
    Fish,
}

/// What `which --quiet` exits with when no profile is used here, and when it
/// cannot tell. Only the first, or no envai at all, means the usual Claude: a
/// wrong guess, as after a crash, is another account.
pub const NONE_HERE: i32 = 1;
pub const CANNOT_TELL: i32 = 2;

/// The same for every agent: `{command}`, `{agent}`, `{scanned}` and
/// `{title}` are filled in. Claude's is asked without naming it, as before
/// there were others. Where envai uses no profile the agent starts as it
/// is, once envai found nothing dangerous in what it would read; without
/// envai at all it starts as it is.
const POSIX: &str = r#"# envai: `{command}` starts the profile this folder uses.
unalias {command} 2>/dev/null
function {command} {
  local answer=0
  command envai which {agent}--quiet 2>/dev/null || answer=$?
  case $answer in
    0) command envai run {agent}-- "$@" ;;
    1) command envai scan {scanned}--guard -- "$@" && command {command} "$@" ;;
    127) command {command} "$@" ;;
    2) command envai which {agent}>/dev/null ;;
    *)
      echo "envai could not tell which profile works here, so no {title} was started (exit $answer)" >&2
      return "$answer"
      ;;
  esac
}
"#;

const FISH: &str = r#"# envai: `{command}` starts the profile this folder uses.
function {command} --wraps {command}
  command envai which {agent}--quiet 2>/dev/null
  set -l answer $status
  switch $answer
    case 0
      command envai run {agent}-- $argv
    case 1
      command envai scan {scanned}--guard -- $argv; and command {command} $argv
    case 127
      command {command} $argv
    case 2
      command envai which {agent}>/dev/null
    case '*'
      echo "envai could not tell which profile works here, so no {title} was started (exit $answer)" >&2
      return $answer
  end
end
"#;

/// Without its own completion set up zsh has the older one, which knows
/// nothing of what a name means.
const ZSH_TAB: &str = r#"
function _envai_ask {
  names=() shown=() kind=
  local name about
  while IFS=$'\t' read -r name about; do
    case $name in
      :*) kind=$name ;;
      *) names+=("$name") shown+=("${(r:14:)name}  $about") ;;
    esac
  done < <(command envai complete -- "$@" 2>/dev/null)
}
function _envai {
  local -a names shown
  local kind
  _envai_ask "${(@Q)words[2,CURRENT-1]}" "${(Q)PREFIX}"
  case $kind in
    :dirs) _files -/ ;;
    :files) _files ;;
    *) compadd -l -d shown -a names ;;
  esac
}
function _envai_older {
  local -a names shown words
  local kind at
  read -cA words
  read -cn at
  _envai_ask "${(@Q)words[2,at]}"
  reply=("${names[@]}")
}
if (( $+functions[compdef] )); then
  compdef _envai envai
else
  compctl -K _envai_older + -f envai
fi
"#;

/// Where it offers nothing, bash goes on with the files.
const BASH_TAB: &str = r#"
function _envai {
  local name about
  COMPREPLY=()
  while IFS=$'\t' read -r name about; do
    case $name in
      :*) ;;
      *) COMPREPLY+=("$name") ;;
    esac
  done < <(command envai complete -- "${COMP_WORDS[@]:1:COMP_CWORD}" 2>/dev/null)
}
complete -o bashdefault -o default -F _envai envai
"#;

const FISH_TAB: &str = r#"
function __envai_offers
  set -l words (commandline -opc)
  set -l offers (command envai complete -- $words[2..-1] (commandline -ct) 2>/dev/null)
  switch "$offers[1]"
    case ':dirs*'
      __fish_complete_directories (commandline -ct)
    case ':files*'
      __fish_complete_path (commandline -ct)
    case '*'
      printf '%s\n' $offers
  end
end
complete -c envai -f -a '(__envai_offers)'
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

    /// A function for each agent, so that typing its name starts the
    /// profile the folder uses.
    pub fn hook(self) -> String {
        let template = match self {
            Self::Zsh | Self::Bash => POSIX,
            Self::Fish => FISH,
        };
        let hook = |kind: AgentKind| {
            let agent = kind.agent();
            let (named, scanned) = match kind.is_claude() {
                true => (String::new(), String::new()),
                false => (
                    format!("--agent {} ", agent.command()),
                    format!("{} ", agent.command()),
                ),
            };
            template
                .replace("{command}", agent.command())
                .replace("{agent}", &named)
                .replace("{scanned}", &scanned)
                .replace("{title}", agent.title())
        };
        AgentKind::ALL.map(hook).join("\n")
    }

    /// Makes Tab finish what is typed to envai.
    pub fn tab(self) -> &'static str {
        match self {
            Self::Zsh => ZSH_TAB,
            Self::Bash => BASH_TAB,
            Self::Fish => FISH_TAB,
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
