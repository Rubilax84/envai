# envai: How it works, and what it is not

[Back to the README](../README.md)

## How it works

```
~/.config/envai/nests.json           which folder uses what, and what it is called
~/.config/envai/skin                 the dashboard's skin, once one is chosen (skins.md)
~/.config/envai/profiles/client/     a profile envai made
    bin/claude     Claude Code, an APFS clone that takes no extra disk
    home/          login, history, skills of its own
    settings/      what each launch is given

~/.config/envai/copies/              what each working copy held (copy.md)
~/.local/share/envai/copies/         the working copies themselves

~/work/shop/.envai/                  the same, for a folder with its own login
```

What envai needs for a profile that was there before is under `profiles/` too,
so nothing is added to yours, unless you give it a base. A folder told to use a
profile gets no files.

- **The login stays where it is.** Claude runs with `CLAUDE_CONFIG_DIR` set to
  the profile. macOS Keychain keys the login by that path, so a copied or moved
  one is signed out; on Linux Claude keeps it in the profile's
  `.credentials.json`. envai asks the Keychain, or on Linux the Secret Service
  through `secret-tool`, whether a login exists. It reads one only to ask
  Anthropic how much of the limits is used, and keeps it nowhere (see
  `envai limits` in [commands.md](commands.md)). When the login ends is what the profile's own Claude says to
  `claude auth status`: `envai status` shows it, and the dashboard marks a
  profile whose login ends within a week. It asks each signed-in profile in the
  background when it opens, every hour and after anything it starts.
- **Nothing leaks in.** Every `ANTHROPIC_*` and `CLAUDE_*` variable of your
  shell is dropped: a stray API key would outrank the login. `CLAUDE.md` and
  rules of the parent folders are excluded where a folder was told its profile.
  `~/.claude`, which Claude otherwise reads in every project under your home,
  whichever profile it runs on, is excluded everywhere but in main. In the home
  folder itself it would also count as the project's settings, hooks included,
  so other profiles read only their own there.
- **The binary is Anthropic's.** It comes from the address the official
  installer uses, or from the copy already on this computer, and is installed
  only if its SHA-256 matches the manifest, and that manifest is the asked
  version's and signed by Anthropic: the key and its fingerprint are kept in
  envai. Before 2.1.89 nothing was signed; a Mac then relies on the signature
  macOS checks on the program, and Linux refuses those versions.
- **It keeps up with yours.** A profile runs the version your plain `claude` is
  on. When that moves, the next start brings the profile to it. If that cannot
  be done, as without a network, the version that is there starts. A `channel`
  of its own turns this off. A Claude started from a terminal goes on as it
  started, so `envai list` and the dashboard say when a restart would run
  another version. One an app started runs the Claude that app carries.
- **It looks for a newer envai.** The dashboard asks GitLab once a day which
  release is the newest, sends nothing but that question, and offers it with
  `e`. Where codeglance is installed it asks crates.io the same way, once a
  day, which codeglance is the newest, saying only that envai asks and where
  envai is made. `ENVAI_NO_UPDATE_CHECK=1` keeps it from asking either.
  Typing `claude` never asks. One upgraded while the dashboard runs, in another terminal or by
  Homebrew, is named in its header, and `e` restarts the dashboard as it. `envai upgrade` puts a file in only if it matches the published
  checksum (and, from the first signed release on, the maintainer's signature over it) and starts; Homebrew's own is left to `brew upgrade`, after a second, forced `brew update` where the first did not find the version. A list that a
  newer envai wrote is refused, never read in part.
- **A repository cannot plant one.** The list is kept outside the folders. A
  cloned project that ships its own `.envai` is not in it, so none of it runs.
  An `.envrc` is only read, and only one you allowed in direnv and did not
  change since, as direnv itself would load it. Where it names
  a profile, `claude` goes past envai, unless the profile is confined. `init`
  refuses to adopt it too. A binary that was replaced, or a `.envai` that
  was committed, in capitals or not, stops the launch. git is asked only in a
  repository, runs none of its programs and fetches nothing; a git that cannot
  answer there stops the launch too, rather than being taken for a no.
- **`confine`** adds Claude's own file limits and its sandbox for shell
  commands: macOS's own, or on Linux bubblewrap with socat for the network
  (`apt install bubblewrap socat`). Without them a confined folder starts
  nothing, and `envai doctor` says what is missing. Claude reads and writes the folder, reads the base and the usual
  toolchains, and nothing else under your home: not the logins that cargo, git
  and Linux keyrings keep there, and of `~/.local` only `bin`, `lib`, `pipx`,
  `share/uv` and `share/mise`, not the histories other programs keep beside
  them. `~/.npmrc` stays readable, for npm does nothing
  without it: a token in it is readable too. Settings of the base or of your own
  `--settings` cannot widen these limits, while an `--add-dir` you pass does.
  The base, the `allow-read` folders and a profile inside the folder are not
  Claude's to change, by a command or by its editor. The `allow-edit` folders
  are its own as the session's folder is. The lists are the profile's, one for
  all its sessions, and the folder a session is in may be on them; a group's
  count in and under its folders to edit, beside the profile's, and of two
  rights to a folder the wider holds. A folder to
  read that holds one to edit, or the session's, opens the folders beside them
  that were there at the start; one to read inside a folder to edit stays as it
  is. Commands cannot change what others start in those folders: git's hooks and
  settings, those of worktrees and submodules too, the editors' and Claude's
  own, and the profile of any folder. Claude's editor cannot change git's, the
  profiles, `.mcp.json` and Claude's `settings.json` and `settings.local.json`;
  the rest it may, after asking, and in `bypassPermissions` without. A
  repository a command makes anew, or one that lies deeper than one folder down,
  can be given hooks by moving its `.git`, and a folder in them that is no
  repository by moving a `.claude` into it. Claude's sandbox shuts some more by
  itself, `git clone`, `git init` and `git worktree add` among it: do those
  outside. What Claude writes in passing goes to a place of the folder's own
  instead of the one all sessions share. With `allow-net`, commands reach the
  sites it names and no others: `github.com` is that one alone, `*.github.com`
  what is under it. WebFetch and WebSearch go past the sandbox, so they are off.
  Sites that the base, the project or your own `--settings` allow do not count,
  those in the profile's own settings do. With `allow-mcp`, confined or not, Claude is handed the
  servers it names, as you added them to the profile, and looks for no others:
  not those of the project, of plugins or agents, whatever they are called, nor
  your connectors and Chrome. An `--mcp-config` you pass counts too. Claude is
  told to start these alone, each by its command or address
  (`allowedMcpServers`), and an editor's link to Claude stays. Two things open
  this again: the same setting in the project's or the profile's own settings,
  which Claude adds to envai's and `envai doctor` tells of, and an
  `--mcp-config` that envai cannot read, such as a pipe. Memory and
  plans of a profile inside the folder are kept in `.envai/memory` and
  `.claude/plans`.
- **`allow-recall`** gives a confined Claude the memory its walls shut out.
  Transcripts and `envai recall` are out of its reach, so envai, outside the
  walls, writes copies before the start and the session is told where they
  are: `index.md`, and a file for each of the 20 newest Claude sessions of the
  folder and those below it. A copy holds what was asked and answered, at most
  64 KB with its heading, the newest kept, with secrets masked as recall masks them. Commands, what they
  printed, files that were read, and answers that drew on something from
  outside, such as a web page, are left out. Claude reads the copies and can
  change none. It is off until you turn it on: a session you held without
  walls may have told what one inside them cannot read, and masking finds what
  looks like a secret, not every private word. Only this folder counts, not a
  worktree kept elsewhere, and only this account. A start reads the sessions
  that went on since the last one and begins none after a second; the index
  says how many wait for the next start. With the setting off the copies are
  deleted at the next start, and those of a folder nobody started in after 30
  days. In the code they are `recall/earlier/`, and `commands/earlier.rs`
  brings them up to date. `recall/earlier/mod.rs` also says what a hook may
  tell a session (`Reach`): one with walls is not sent to `envai recall`, and
  its subagents are given nothing of other sessions.
- **`sandbox-commands`** takes one part of `confine`: the commands Claude runs
  go into its sandbox, so a poisoned test or build changes the folder it
  started in, what `allow-edit` names and the temporary folders, and with
  `allow-net` reaches only the sites named. No command may ask to run outside
  it, and where the sandbox cannot be built nothing starts. It is the weaker
  of the two: commands still read most of your home, Claude's own file tools are not
  held, and MCP servers and hooks run outside as ever. The base and your own
  `--settings` cannot loosen it. The settings files of the project and the
  profile can, such as with `sandbox.excludedCommands`; a start says which of
  them does, and only `strict` refuses it. With `confine` on it adds nothing.
  A profile the terminal names starts through envai with it too. Started in
  your home folder, commands may change what is there: start it in a project.
  Codex, Antigravity and your usual Claude refuse the setting.
- **`strict`** starts an agent in the folder only where every guarantee
  envai makes holds, and starts nothing where one does not: the start says
  which do not, why and what to change. There are four. *Instructions
  scanned*: the scan below has read them, and what it could not read through
  stops the start too. *Files walled*: the folder is confined, and neither
  `--add-dir` nor the settings files of the project or the profile open more.
  *Network closed*: `allow-net` names the sites or `none`, and those settings
  add no way out. *envai out of reach*: no folder it may change holds envai's
  own list and trust, a profile, or what starts outside the walls (git's hooks
  and the like). Only what envai puts in place counts: Codex and Antigravity
  are refused in a strict folder, for envai cannot wall them yet, whatever
  sandbox of their own they have. That holds for `envai run`, the shell's
  `claude`, `codex` and `agy`, `envai room start` and the dashboard. The
  setting belongs to the folder's profile and goes with it: a strict or
  confined profile that the terminal names is started through envai too.
  Signing in and out is not held to it. `envai doctor` says what holds here.
  It is checked before each start, not during the session. MCP servers and
  hooks still run outside the walls: `strict whole` is for that.
  In the code the guarantees are `confine/guarantees.rs`, what opens the walls
  `confine/widened.rs`, and the question before a start `commands/strict.rs`;
  the scan takes its answer, so no start can leave it out.
- **`strict whole`** asks all that `strict` asks, and that nothing Claude
  starts runs outside the walls. The sandbox is around its commands alone;
  what else it starts can do all that you can:

  | What | Held when |
  | --- | --- |
  | commands | `confine` or `sandbox-commands` is on |
  | MCP servers | `allow-mcp` is `none`, no settings let one in (`allowedMcpServers`), no `--mcp-config` or `--chrome` is given, and no settings or servers of an administrator are there |
  | hooks | `strict` is `whole`: envai hands Claude `disableAllHooks`, which nothing in a project, a plugin or a skill undoes; the status line goes with them |
  | helper programs | no settings name one (`apiKeyHelper` and the like) or turn a plugin on, and no `--settings` or `--plugin-dir` is given |

  Where one is not held, or it cannot be told, nothing starts and the start
  says what to change. envai's own hooks are off as well: codeglance's, the
  guard's, and the one `allow-recall` tells a session by. An administrator's
  hooks and MCP servers stay on whatever envai says, so a `managed-settings` or
  `managed-mcp.json` file on the computer stops the start; settings an
  organisation sends from its server are not seen here. It is what holds as Claude starts, not a watch over the
  session. Checked with Claude Code 2.1.355. An envai before this one cannot
  read its list of profiles while a profile has it. In every other start
  inside walls one line names what they do not hold, again only when that
  changes, and `envai doctor` tells the reasons. In the code it is
  `confine/outside.rs`.
- **What an agent reads is read first.** Before an agent starts through
  envai, its instructions (`CLAUDE.md`, settings with hooks, skills, agents,
  commands, rules, and the project's own) are read for what could make it
  harm you, such as a download piped into a shell or a key sent away. A
  danger stops the start until you trust the file as it is; a small model can
  give a second opinion, and `envai watch on` keeps reading them when envai is
  not started. See [The scan and the watch](scan.md).

## What it is not

envai separates accounts and instructions. It is not a wall against you
or against other programs: anyone who runs as your user can set
`CLAUDE_CONFIG_DIR` or `CODEX_HOME` by hand and use the login elsewhere. `confine` leans on
Claude Code's own limits and its sandbox, and is as strong as they are.
MCP servers run outside it, so do the programs that plugins, or a project you
trusted, name as hooks: `allow-mcp` chooses the servers, the hooks are chosen by
whom you trust, and `strict whole` starts Claude with neither. Commands can read what lies outside
your home, such as `/etc` and `/Applications`. Unless `allow-net` names the sites,
which ones Claude reaches is up to its own questions, and in `bypassPermissions`
it asks none.

Settings and lists that a project or an agent can change are read only from
plain files of at most 64 MB. Anything else there counts as unreadable: envai
changes nothing in it, and `strict` says that it cannot be read rather than
taking it for one with nothing in it.

Skills of a parent folder cannot be shut out when the project is not a git
repository. `envai doctor` says when that is the case.

`git clean -fdx` deletes `.envai` with everything else that is ignored.
Run `envai update` afterwards and sign in again; the history is gone.
