# claude-nest

Claude Code installed into one folder, with a login, skills and rules that
work only there. For macOS.

You have a personal Claude and a work one. The work one belongs to one
project, with the team's skills and requirements; the personal one belongs
everywhere else. `claude-nest` keeps them apart without you thinking about it:

```
cd ~/work/shop
claude-nest init --base ~/team-claude
claude
```

In `~/work/shop` and everything under it, `claude` is now the work Claude. One
folder up it is yours again.

## Install

```
curl -fsSL https://gitlab.com/dryaglin.andrei/claude-nest/-/raw/main/install.sh | sh
```

It puts one program for Apple silicon and Intel into `~/.local/bin`, after
checking its SHA-256. It needs no sudo and does not touch your terminal's
settings. Run it again to update. To choose the folder or the version:

```
curl -fsSL https://gitlab.com/dryaglin.andrei/claude-nest/-/raw/main/install.sh |
  CLAUDE_NEST_INSTALL_DIR=~/bin CLAUDE_NEST_VERSION=0.1.0 sh
```

The program is not notarized by Apple: installed this way it runs, but macOS
stops a copy downloaded in a browser. The Intel half is built and not yet
tried on an Intel Mac.

To build it yourself you need [Rust](https://rustup.rs) 1.89 or newer:

```
cargo install --locked --git https://gitlab.com/dryaglin.andrei/claude-nest.git
```

Then run `claude-nest init` in a folder. It asks for the base, the version and
the limits, installs Claude, offers to add the shell hook and signs you in.

## Commands

| Command | What it does |
| --- | --- |
| `claude-nest` | the dashboard: every folder, its account, its base; `n` nests the folder you are in |
| `init [folder]` | install Claude into the folder and sign in |
| `run -- <args>` | run the folder's Claude; with the hook, just `claude` |
| `login`, `logout` | sign in or out of this folder's Claude |
| `status`, `list` | this folder, every folder; `--json` for scripts |
| `config [key] [value]` | show or change the folder's settings |
| `update` | install the newest Claude of the folder's channel, or repair it |
| `doctor` | check that the folder is still sealed |
| `remove` | sign out and move the folder's Claude to the Trash |
| `shell zsh` | print the hook, for `eval "$(claude-nest shell zsh)"` |

`init` takes `--base`, `--channel` and `--confine`; `--yes` asks nothing and
`--no-login` leaves the sign-in for later.

Without the hook, `claude` stays your usual one everywhere, the folder
included: `claude-nest run` starts the folder's. `status` names its account.

An IDE or a script that starts Claude by itself does not read the shell hook:
give it `claude-nest run --` as the command. The Claude desktop app runs its
own Claude and knows nothing of nests.

## The base

A base is a folder with what several projects share:

```
team-claude/
  CLAUDE.md          the requirements
  settings.json      permissions, hooks, plugins, model
  skills/  agents/  commands/  rules/  output-styles/
```

Every part is optional. The links are live: edit a skill in the base, and each
folder has it the next time Claude starts. A folder's own skill with the same
name wins, and Claude tells you so. Only these parts are taken, so a whole
profile such as `~/.claude-work` can be a base: its login and history stay
where they are.

A base's `settings.json` can run commands through hooks. Use one you trust. If
the base disappears, Claude does not start without its requirements.

## Settings

| Key | Default | Meaning |
| --- | --- | --- |
| `base` | none | folder with shared skills, rules and settings |
| `channel` | `stable` | `stable`, `latest`, or a version such as `2.1.330` |
| `confine` | `off` | keep Claude's file access inside the folder |
| `allow-read` | none | extra folders readable while confined |
| `inherit` | `off` | read `CLAUDE.md` of the parent folders too |
| `env` | none | `NAME=value` pairs for Claude |
| `env-keep` | none | `ANTHROPIC_*` and `CLAUDE_*` variables to let through |
| `args` | none | arguments added to every launch |

Lists are comma separated: `claude-nest config allow-read ~/docs,~/media`.

## How it works

`init` creates `.claude-nest` in the folder:

```
.claude-nest/
  .gitignore     one line, *: git never sees any of this
  bin/claude     Claude Code, an APFS clone that takes no extra disk
  home/          the profile: login, history, the folder's own skills
  settings/      what each launch is given
```

- **The login is the folder's.** Claude runs with `CLAUDE_CONFIG_DIR` set to
  `home/`. macOS Keychain keys the login by that path, so a copied or moved
  folder is signed out.
- **Nothing leaks in.** Every `ANTHROPIC_*` and `CLAUDE_*` variable of your
  shell is dropped: a stray API key would outrank the login. `CLAUDE.md` and
  rules of the parent folders are excluded. That includes `~/.claude`, which
  Claude otherwise reads in every project under your home, whichever profile
  it runs on.
- **The binary is Anthropic's.** It comes from the address the official
  installer uses, or from the copy already on your Mac, and is installed only
  if its SHA-256 matches the published manifest and macOS confirms the
  signature.
- **A repository cannot plant one.** Nested folders are listed outside the
  folders, in `~/.config/claude-nest/nests.json`. A cloned project that ships
  its own `.claude-nest` is not in that list, so none of it runs. `init`
  refuses to adopt it too. A binary that was replaced, or a `.claude-nest` that
  was committed, stops the launch.
- **`confine`** adds Claude's own file limits and the macOS sandbox for shell
  commands. Claude reads and writes the folder, reads the base and the usual
  toolchains, and nothing else under your home.

## What it is not

claude-nest separates accounts and instructions. It is not a wall against you
or against other programs: anyone who runs as your user can set
`CLAUDE_CONFIG_DIR` by hand and use the login elsewhere. `confine` leans on
Claude Code's own limits and its sandbox, and is as strong as they are.

Skills of a parent folder cannot be shut out when the project is not a git
repository. `claude-nest doctor` says when that is the case.

`git clean -fdx` deletes `.claude-nest` with everything else that is ignored.
Run `claude-nest update` afterwards and sign in again; the history is gone.

## Try it without touching your setup

`CLAUDE_NEST_DIR=/tmp/try claude-nest init ~/some/folder` keeps the list and
the download cache in `/tmp/try`.

## Develop

```
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

`scripts/build-release.sh` builds the program that `install.sh` downloads.

`src/core` knows nothing of the terminal, `src/ui` draws and decides nothing,
`src/commands` joins them, one file for each verb. Where Claude comes from, and
whether a binary is genuine, are traits (`ReleaseSource`, `SignatureCheck`), so
the tests download nothing. A new `doctor` check is one function in the list.

## License

MIT. An independent project, not affiliated with or endorsed by Anthropic.
Claude and Claude Code are Anthropic's; using them is subject to Anthropic's
terms.
