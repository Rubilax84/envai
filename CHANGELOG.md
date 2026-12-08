# Changelog

## Unreleased

### Added

- `envai recall --set on` also adds a `SubagentStart` hook. A subagent starts
  with up to five entries of this folder's past sessions closest to its task,
  each under its `--show` address. The task is read from the parent's waiting
  Agent call. The parent's own transcript, entries younger than five minutes,
  and entries holding too little of the task's rarer words are left out. The
  search gives up after 2.5 s and never fails the start.

### Changed

- `envai recall --tune` asks `python3.13` what it is before anything else,
  and refuses any build but CPython 3.13 on Apple silicon (arm64), the only
  one its pinned wheels exist for. Before, such a build failed inside pip.
- The crate builds on Linux without dead-code warnings: the recall@5 check and
  the tune package path are compiled only where they run.

### Fixed

- `envai recall` masks a secret in a code span after its key
  (``password: `x` ``, ``DB_PASSWORD=`x` ``); a backtick reads as a command
  only when a program's name and a blank follow it. A command without a
  description is split as the shell splits it, so `NAME="a b c" prog` shows
  `prog` and no word of the value; a quoted word ends what is shown, and a
  quote never closed shows nothing.
- A `CLAUDE_CONFIG_DIR` naming a directory that is no known profile, or no
  directory at all, no longer falls back to the folder's profile: recall
  searches that directory alone, or with the profiles of its own account.
- The output of a command run in shell mode (`!`) is no longer indexed or
  shown: Claude Code's `<bash-stdout>` and `<bash-stderr>` and Codex's
  `<user_shell_command>` are dropped, and `<bash-input>` is kept as a call's
  command is.
- A tool call's field is masked before it is cut, so a token cut short no
  longer escapes its rule. Also masked: `the password is x`, a markdown table
  cell after a secret's cell, a key named `пароль`, and Hugging Face tokens of
  letters only. Caches built before are rebuilt.
