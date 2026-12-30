# envai: Commands

[Back to the README](../README.md)

## Commands

`envai` alone opens the dashboard, where all of this is one key away. It shows
which agents are at work, where and for how long. On a Claude or Codex
profile, `h` lists recent conversations, one a line: how long ago, the
title and the folder's name. Above the list stand the selected one's whole
folder, its time and whether it is open elsewhere or its folder is gone.
Enter resumes one in its folder with the selected profile. `/` finds one:
type words of its title or folder, in any order and in any case, and only those
that have all of them stay. Esc shows all again, and a second Esc closes the
list. Up, Down, the page keys, Home and End move along it, and where not all of
them have room for a blank line between them the list goes without.

A conversation with no title of its own is called by the start of the first
message you wrote in it, in this list and among the profile's sessions. A key,
token or password `envai recall` would mask is masked there too, before the
message is cut to the line. What an agent or a program put there for you is
passed over, and so is the conversation of a member of an envai room. Only the
screen shows it: it goes to no log and no file of envai's, and not to `--json`.
`untitled` stands where there is no message yet, where the conversation of a
running session is not found, or where two Antigravity windows are open in one
folder: Antigravity does not say which conversation is whose.

The bottom line has the keys used most, and what is offered now: a newer
envai or codeglance. **?** opens the page of all keys: the selected profile's,
envai's, and the screens. Each is named by what it would do now, and one that
would do nothing is left out. Up, Down, the page keys, Home and End scroll it on
a small terminal; Esc, `q` or **?** closes it. **i** opens the selected profile's details
as a page of their own, scrolled the same way; Esc, `q` or **i** closes it.
Where the terminal is too low for the list of profiles, a line at its place says
how many others there are, how many of them have a limit used up, and the
selected one's tightest limit. **R** opens [discussion rooms](room.md#rooms-in-the-dashboard).
**,** opens [the settings](settings.md#in-the-dashboard), with [the
skins](skins.md), how the dashboard looks, among them. **R**, **L**, **!** and
**,** also lead from one page straight to another, from the details and the board
too, while the page asks you nothing. Left and Right move through the profiles as Up and Down do.
Esc closes the current view, and so does `q` where nothing is typed or asked.
Press `q` on the main screen to leave envai. Opened in your home folder, it
offers the profile's own folders to start Claude in: Claude asks to trust the
home folder at every start, and any other folder once. A confined profile does
not start in the home folder, which holds everything else, nor where it could
let itself out: among envai's own files or in a profile.

Where envai refuses to start an agent, or the agent ends with an error, what
was said stays on the terminal until you press Enter. Only then does the
dashboard come back.

An agent with no profile yet, Codex or Antigravity, has a row of its own under
the profiles: Enter offers to install one this Mac lacks, and starts one
installed and never run in the folder you are in, after which its usual
profile takes the row's place.

An agent this Mac lacks is offered, not failed on: Enter or `l` on a profile
whose Claude, Codex or Antigravity is not installed, or Enter on `codeglance`
in its [settings](settings.md#in-the-dashboard), says so and offers to install
it its own way: Claude and Codex with npm (`npm install -g
@anthropic-ai/claude-code`, `@openai/codex`), Antigravity with Google's
installer (`curl -fsSL https://antigravity.google/cli/install.sh | bash`,
shown whole before it runs; the script is fetched to the end, and given to
bash only if it all came). The commands say the same where they would start
it, and an agent installed into `~/.local/bin` starts before a new terminal
has it on `PATH`. Any program envai starts by its name is looked for only in
the entries of `PATH` that are whole paths, never in `.` or another folder of
the project. envai brings the Claude of its own profiles itself; only
the usual one is the `claude` you install.

| Command | What it does |
| --- | --- |
| `ls` | every profile, its account, its folders, who works on it now and its Claude limits; `--json` for scripts |
| `current` | what `claude` starts in this folder, and why |
| `use [profile] [folder]` | this folder uses the profile; without a name it offers a list |
| `unuse [folder]` | the folder goes back to what starts without it |
| `add <name>` | a new profile, signed in |
| `alias <old> <new>` | another name for a profile; folders stay on it |
| `default [profile]` | what starts everywhere else; `--agent` shows another agent's, and is refused with a profile of another agent |
| `init [folder]` | guided setup, `--preview` for a dry run or `--profile NAME` to reuse a profile; turns [the watch](scan.md#the-watch) on unless you turned it off |
| `limits` | [usage across profiles](agent-workflows.md#compare-usage), also on **L**, with `--agent` and `--json` |
| `memory [query]` | [decisions and reasons](agent-workflows.md#find-a-past-decision) from scoped sessions, with source addresses |
| `conflicts [paths...]` | [overlapping Codeglance claims](agent-workflows.md#check-for-overlapping-work) and worktree advice |
| `login [profile]` | sign in |
| `logout [profile]` | sign out |
| `status [profile]` | one profile closely |
| `config [key] [value]` | show or change settings; `--profile` for another one |
| `group [name] [folders]` | folders that belong together, for the sessions in one of them |
| `update [profile]` | its newest Claude, or the same one repaired; `--to 2.1.330` for that one |
| `why <path>` | whether a confined Claude may read and change it, and what decides that; with no `--profile`, for the Claude `current` names |
| `ide` | VS Code and the like start the Claude of the folder they have open; `--undo` |
| `github` | a GitHub login only the profile's Claude uses; `--logout` |
| `handoff [session]` | one masked packet to go on with a session: the last asks, why it stopped, its files and commands, the git state and codeglance board of the folder it ran in; `--max-bytes` |
| `guard [on\|off] [profile]` | a journal of what the profile's agent is about to run that the scan's rules would mind or that goes outside this computer; it asks and stops nothing. Alone, where it is on and what it holds. See [guard.md](guard.md) |
| `review [session]` | what the agents of earlier sessions ran, by the same rules: this folder's last week, or one session; `--since`, `--everywhere`, `--all` |
| `room list` | List rooms with their latest activity, open rooms first. Press **R** in the dashboard to browse their history, read a decision (**d**) or reopen a room (**o**). |
| `room <verb> <name>` | Discuss a topic in turns with `open --topic`, `start`, `show --follow` and `say`. `decision` prints what was decided, and `reopen --fact TEXT` reviews it for a new fact. `open --turn-limit MINUTES` sets 1 to 20 minutes per turn (default 5). `start --turn-limit MINUTES` overrides it for one run. A member over the limit is dropped and the room goes on. See [room.md](room.md). |
| `recall [query]` | search earlier Claude, Codex and Antigravity sessions of this account; `--everywhere`, `--since`, `--agent`, `--per-session`, `--limit`, `--show`, `--session`, `--commit`, `--stats`, `--tune` |
| `codeglance [on\|off] [profile]` | give the profile's agent codeglance, or take it away; alone, which have it |
| `approval [ask\|usual] [profile]` | tell the profile's agent to ask you before it acts outside its sandbox (Codex), or go back to its own default; alone, what each profile says |
| `upgrade` | the newest envai itself, brought the way this one came |
| `versions` | the versions of Claude on this Mac and who uses them |
| `install <program>` | `claude@2.1.337`, `claude@stable` or `claude@latest` into envai's store; `codex`, `agy` or `codeglance` by its own installer |
| `uninstall <program>` | a Claude version out of envai's store, or `codex`, `agy`, `codeglance` by whatever put it here; asks first, `--yes` does not |
| `ls-remote [program]` | the newest of each, and which this Mac has and who uses it |
| `doctor [profile]` | check that it works and nothing else can use it; with no name, the profile `current` names here |
| `scan [agent]` | [what the agent reads as instructions here](scan.md), checked; `--trust <path>...` trusts files as they are, or what stops a start in a folder, `--trusted` lists them, `--judge` asks the second opinion on every file not judged yet, `--judge-preview <file>` shows what a judge would be sent, `--profile` for another one |
| `skin [name]` | [how the dashboard looks](skins.md); alone, the skins there are and the one it wears |
| `watch [on\|off\|restore <id>\|forget <id>]` | [read the instructions whenever they change](scan.md#the-watch) and move away what holds a danger; alone, its state and the quarantine |
| `rm [profile]` | sign out and move it to the Trash |
| `run -- <args>` | run the folder's Claude; or just `claude`. `--agent codex` or `--agent agy` for theirs |

Without a name, a command speaks of the profile that `current` names; `logout`
and `rm` only of one that envai itself was told. `init` and
`add` take `--base`; `init` also takes `--channel` and `--confine`, and `--yes`
asks nothing.

`install` and `uninstall` work as nvm does, for every agent envai knows.
`envai install claude@2.1.337` keeps that Claude in envai's store, checked
and signed as `update` checks it, and `envai update work --to 2.1.337` then
puts it in a profile at once, without a download; a version nobody uses any
more may be dropped from the store when a profile moves off it. Codex, Antigravity and
codeglance come only as their newest: their installers take no version, so
`install` runs the installer and shows it first, and leaves one already here
as it is (`envai upgrade` and their own updates bring newer ones).
`uninstall claude@<version>` deletes only what envai keeps: a version a
profile uses, or one of your usual Claude's own, stays. A program goes the
way it came: `brew uninstall` for Homebrew's (`--cask` for a cask), `npm uninstall -g` for npm's,
`cargo uninstall` for cargo's, and one an install script put in place goes to
the Trash. codeglance stays while a profile's agent starts it. `ls-remote`
asks Anthropic, npm and crates.io; Antigravity publishes no versions, so its
line says so.

Typing `claude` works by itself: the first command that needs it adds one line
to `~/.zshrc` (bash and fish work too). `ENVAI_KEEP_SHELL=1` keeps envai from
it; `envai run` works without the line. The same line makes Tab finish the
commands, the profiles, the groups, the programs, the folders, the rooms, the copies
and what is in quarantine as you type to envai.

In zsh the list shows whole names in the order of their use, the rooms by when
something was last said in them, each with what it is on one line. Where the
plugin [zsh-autosuggestions](https://github.com/zsh-users/zsh-autosuggestions)
is loaded before envai's line, it also shows the rest of a command in grey as
you type, for commands of envai only and after what your history has: the right
arrow takes it. To go without, put
`ZSH_AUTOSUGGEST_STRATEGY=(${ZSH_AUTOSUGGEST_STRATEGY:#envai})` after envai's
line.

An IDE gets the Claude of the folder it has open. The JetBrains plugin types
`claude` into the terminal, so there is nothing to do. For VS Code, VSCodium,
Cursor and Windsurf run `envai ide` once, or press Enter on `IDE setup` in the
dashboard's [settings](settings.md#in-the-dashboard), a row there while one is
not set up: it
puts one line into their settings, `claudeCode.claudeProcessWrapper`, and
`--undo` takes it out. A folder with no profile, or on main, keeps the Claude
the extension came with. The setting is the extension's; what the extension
reads by itself, past the Claude it starts, stays with `~/.claude`.

A profile can have a GitHub login of its own: `envai github --profile work`
signs in with gh, by the browser or a token you paste. Its Claude then sees
that login and no other: `gh` uses it, `git` pushes to github.com with it over
https, and a `GH_TOKEN` or `GITHUB_TOKEN` of your shell does not get in. Your
own gh login, `~/.gitconfig` and SSH keys stay as they are, and a confined
session may read the profile's login but not change it. The login is kept in a
file only you can read, as Claude's own is, and `--logout` forgets it on this
Mac; it stays valid on GitHub until you revoke it there.

`gh` keeps one active GitHub account for the whole Mac, so an agent in a work
folder would use your personal one. A profile can name the folder gh keeps its
GitHub login in, for every agent in its folders:

```
envai config --profile work gh-config ~/.config/gh-work
GH_CONFIG_DIR=~/.config/gh-work gh auth login     # once, if it holds no login yet
```

- The work profile's Claude gets `GH_CONFIG_DIR` in the `env` of its
  `settings.json`. Only that variable is put in; other keys and comments stay,
  a file envai cannot read is left alone and nothing is kept, the file keeps
  its mode, and a link to it is written through.
- Codex, Antigravity and terminals get the same through a small `sh` script
  named `gh` in `~/.local/bin`, which must be on `PATH` ahead of the real gh. At
  each call it picks the login by the folder it runs in, matching a whole
  folder name (`~/work/shop` does not take in `~/work/shopping`; the nearer of
  two nested folders wins), then runs the real gh by the path found when the
  script was written. Outside the profiles' folders gh is left as it is.
  envai writes the script, rewrites it when `use`, `unuse` or `rm` change a
  profile's folders, and removes it when no profile names a gh folder. It
  recognises its own file by a marker line and never writes over a `gh` there
  that is not its own: it says so, and the setting is kept all the same. The
  same goes for a script made for another list of profiles (`ENVAI_DIR`): a
  comment in it names that list.
- envai never signs in, and never reads, copies or keeps a token: it only names
  the folder. `gh-config none` takes the variable out of the settings (one you
  pointed elsewhere by hand stays) and the folders out of the script.
- `envai doctor` says which GitHub account gh uses in the profile's folders,
  asking the real gh (`gh api user`, at most 5 seconds), or how to sign in
  when the folder holds no login. It is the only place envai asks GitHub.
- Where a profile also has a login of `envai github`, the folder named here
  goes before it, and envai says so; that login is kept until you forget it
  with `envai github --logout`. `envai github` itself refuses to sign in a
  profile that names a gh folder, as the new login would go unused. The setting is for Claude profiles; a Codex or
  Antigravity profile's folders get it from the Claude profile used there. A
  folder the default profile covers without being told gets gh's own login.
  A confined session reads the gh folder only once it is in `allow-read`.

Codex's default profile runs with requests to leave its sandbox switched off,
so it cannot ask to run, say, a GUI app outside it: it just fails. `envai
approval ask work` puts `approval_policy = "on-request"` at the top of that
profile's `config.toml`, and Codex then asks you, command by command, from its
next start; `usual` takes the line out again. Only that one line changes, wherever a
value of the key already stands, and one set by hand to something else (`never`)
is shown as it is and replaced only when you say `ask` or `usual`. A key of the
same name inside a table such as `[profiles.x]` is that table's and is never
touched. A `profile = "x"` at the top of the file makes Codex take that table's
`approval_policy` instead, so `envai approval` then says what the root holds, not
what Codex runs with. Without a profile name the command takes the Codex profile
the folder starts. Claude and Antigravity have no such setting in envai yet, and say so.

Any profile's agent, Claude, Codex or Antigravity, can have
[codeglance](https://github.com/Rubilax84/codeglance): a map of the code,
so the agent reads the lines it needs instead of whole files, and a board the
agents working in one folder share: who is there, which files each is
changing, and notes for each other. Turn on `codeglance` in the profile's
[settings](settings.md#in-the-dashboard) in the dashboard, or run `envai
codeglance on work`. Where codeglance is not installed, envai says
what it is and offers to install it: with Homebrew where `brew` is, `brew
install rubilax84/tap/codeglance`, a ready binary in seconds; elsewhere
`cargo install --locked codeglance` builds it.
envai adds it with the agent's own command (`claude mcp add`, `codex mcp add`,
`agy mcp add`), so it is there from the profile's next session. A Claude
profile also gets codeglance's entries in its `settings.json`, which bring the
board's news into the conversation, give each subagent a seat of its own
at the board (`SubagentStart`), claim a file for the session before it first
edits it (the edit tools in the `PreToolUse` matcher) and release the claims
when it ends (`SessionEnd`). A profile an older envai set up is brought up to
date by `envai codeglance on`, and `envai doctor` says when it is not. A confined Claude that takes only the MCP servers it names
gets codeglance among them. A Codex profile gets the same entries in its
`hooks.json`, beside its `config.toml`: the board's news, and word when Codex
changes a file another agent claimed. Codex runs them only once you trust
them, with `/hooks` in Codex; until then the dashboard's details and
`envai codeglance` say that Codex waits for your OK. Each agent also gets a
few lines in its global instructions, between `envai:begin`/`envai:end`
markers: Claude's `CLAUDE.md` in its profile, Codex's `AGENTS.md` in its
`CODEX_HOME`, Antigravity's `~/.gemini/GEMINI.md`. They say what `envai recall`
and codeglance's board, claims and code tools are for, to note a full build or
test suite on the board while it runs in a checkout other agents work in, and
to check a failure against other agents' edits before taking it for one's
own; the rest of the file
stays as written, and `off` takes them out. With `ENVAI_CODEGLANCE_NAVIGATION=1`
in the environment, `envai codeglance on <profile>` also adds the line
`codeglance instructions` prints for that agent, on how to look code up
(codeglance 0.12.0 or later; an older one adds nothing). It is an experiment,
off by default: `on` run again without the variable takes the line out. Each agent also gets two skills
in its skills folder, envai's own and codeglance's, as described under
[A skill for the agent](agents.md#a-skill-for-the-agent). Marker lines count only as lines
of their own outside a code fence; a file whose markers do not make one
block, a link to a missing file, or a file envai cannot read is left alone
and said so. The file may be one other agents share, such as a `CLAUDE.md`
linked from another profile, or `~/.gemini/GEMINI.md`, which Gemini CLI
reads too. Entries an older envai wrote are brought up to
date when the profile's Claude next starts. A `settings.json` envai cannot
read, a link to a file that is not there, or one that changed while envai
was writing it, is left as it is; its permissions and a link to it stay.
`on` checks that the hook can be written before the agent is told to add
the server, so a settings file it cannot use leaves codeglance wholly off.
`off` takes all of it out and leaves the rest as it was, the hook groups and
events you left empty included. `t` in the dashboard shows the board of the folder
you are in; the arrows, the page keys, Home and End scroll a long one.

The details of a Claude profile whose agent has codeglance say what it looked
up through it this week and how many files it still read whole, counted by
`codeglance stats` when the dashboard opens and after each action. When
crates.io has a newer codeglance than the one installed, `p` in the dashboard
offers it and brings it up to date the way it was installed: `brew upgrade`
for Homebrew's, `cargo install` for one cargo built. `envai doctor` checks codeglance for a profile that has it:
Claude asks it before each read, the program is there and answers, only one
copy of it is installed (two drift apart: an upgrade reaches one), Claude
starts its tools, and its search model is on this Mac (`codeglance model`
downloads it); each finding says what to do. For your usual Claude it checks codeglance alone, the one thing envai
keeps there. `envai codeglance` marks a profile whose entry an older envai
wrote, or whose agent's instructions lack envai's lines or whose skills are older or missing, and `envai codeglance on <profile>` writes it again. It also moves a
server that starts another codeglance, such as one cargo installed before
Homebrew's, to the one installed now.

A script that starts Claude by itself does not read the shell's line: give it
`envai run --` as the command. The Claude desktop app runs its own Claude and
knows nothing of envai.

`envai recall <query>` searches earlier Claude sessions (including subagent
transcripts), Codex sessions and Antigravity conversations for a command, path, number or decision, and `envai recall --show
<address>#<n>` prints a matched entry whole. `--show` takes several addresses,
a span (`<address>#480-489`) and the last entries of a transcript
(`<address>#-10`). An entry or a transcript it cannot find is a warning on
stderr beside what it did find (`no entry #490 in e25cff4e: the transcript
has 489`); it fails only when it finds nothing, or when an address does not
parse. An address of another folder's session is found only with
`--everywhere`. It searches only Claude profiles
signed in to the calling profile's account, the same email in the same
organization (work sessions never appear in personal ones, even under one
email; a profile whose email or organization is unknown is searched only as
the calling profile), in this folder, the folders under it and the git worktrees
its repository lists (by the folder each session recorded it ran in, so a
sibling such as `app-other` or `app.x` next to `app-x` is not this folder; a
transcript that records no folder is found only with `--everywhere`; a listed
worktree counts while its own folder points back to this repository, so the
sessions of one that is gone are found only with `--everywhere` too), or
everywhere with `--everywhere`. A line of a transcript over 32 MB, near three
times the longest an agent was seen to write, is passed over, and so it is in
`envai handoff`, `envai limits` and `envai review`. The calling profile is the one
`CLAUDE_CONFIG_DIR` names; without it, the profile the folder uses (`envai
use`, in this folder or one above it), else the default. So an agent that is
not Claude (Codex, Antigravity) searches a work folder's work account with
no `CLAUDE_CONFIG_DIR` set, and a profile of another account is never
searched from there. The first line of a search and of `--show` says what
was searched and why, for example `searched: ~/.claude-work (this folder's
profile)`; other profiles of the same account follow as `(same account)`, and
Codex homes as `(Codex)` and Antigravity's as `(Antigravity)`. A terminal whose `CLAUDE_CONFIG_DIR` names a directory that
is no known profile searches that directory alone, or with the profiles of
its own account, never the folder's. Codex sessions come from `~/.codex` only, and only when the
calling Claude profile and the folder's Codex profile are the usual ones: envai
reads no Codex login, so it cannot tell another Codex home's account.
Antigravity conversations come from `~/.gemini/antigravity-cli` the same way,
only when the calling Claude profile is the usual one: of each conversation
under `brain/<id>/`, the transcript Antigravity keeps in
`.system_generated/logs/transcript.jsonl` is read (the request without the
metadata Antigravity adds to it, the answers, and the calls the way Claude's
are), and the folder it ran in is the first `file://` URI of
`conversations/<id>.db`, read with the system's own `sqlite3`, read-only. A
conversation whose database is missing or cannot be read, or any on a machine
with no `/usr/bin/sqlite3`, is found only with `--everywhere`; the next search
tries it again. Databases that answer slowly or fail are waited for about four
seconds a search in all (a failure counts for a tenth of a second at least),
and those not reached then are left for the next one. A database Antigravity
has closed is read as a file nobody writes to, which leaves nothing beside it.
Only the newest 500 conversations are searched, addressed by the first eight
characters of their id (`0a1b2c3d antigravity #3`).

A search can be narrowed. `--since` keeps only entries written since then: a
span back from now (`30m`, `3h`, `2d`, `1w`) or a day (`2026-12-08`, from
midnight UTC). A transcript last written before then is not read at all.
`--agent claude`, `codex` or `antigravity` (`agy`) keeps one agent's
sessions. One session gives at most three hits (`--per-session K` for
another number), so a chatty session cannot fill the whole top. A session's
hits are printed together, where its best hit ranks, and what the cap left
out is counted after them:

```
c1a0de03  #12  2026-12-08 09:00  user  the deploy script…
c1a0de03  #40  2026-12-08 09:30  assistant  deploy runs…
  +6 more in this session
```

`--session` searches its one session uncapped, and none of the three goes
with `--show`, `--session` or `--commit`.

`envai recall --compact <query>` prints one hit per line as
`<address>#<n> <agent> <YYYY-MM-DD> <role> | <snippet>`. It omits `asked:`
lines, `+N more in this session`, and the trailing hint while keeping the
`searched:` scope line and any warning of sessions not read yet or
unreadable. Snippets aim for 160 characters, cut at word boundaries, flatten
line breaks to spaces, and mark omitted sides with `…`.
Copy the address intact into `envai recall --show <address>` to inspect the
full entry, and verify truncated excerpts before acting.

A search quoted whole may begin with a dash: `envai recall "--show cuts the
output"` looks for those words, and so does `envai memory`. A single word that
begins with a dash is an option; put `--` before it to search for it.

Only the first three whitespace-separated fields are safe to parse.
The agent is `claude`, `codex` or `agy`. The date is
the entry’s UTC day, or `?` if unavailable or malformed. Tool labels and
snippets can both contain ` | `.

`envai recall --compact --session <ID> <query>` requires search words and
returns that session’s hits in rank order, with only `--limit` applied.
Default output and `--show` are unchanged. `--compact` conflicts with `--show`,
`--commit`, `--stats`, `--set`, `--tune`, `--untune`, `--get-model` and
`--event`.

Of a session recall keeps the user's and the assistant's messages, and of each
tool call only what names it: a shell command's description, or without one
its program and the words after it up to the first flag, assignment or quoted
word, split as the shell splits them (four words and 80 bytes at most, and
nothing when a quote is never closed); the files a patch adds, updates,
deletes or moves; and of any other call its description and the fields that
name a file, path, pattern, URL, agent or skill (each masked, then cut to 200
bytes). A command run in shell mode (`!`) is kept as a call's command is.
Tool output, shell mode's output, file contents, edit and patch bodies,
scripts, other tool arguments and thinking are never indexed, cached or
printed; the one exception is the `[<branch> <hash>]` git prints for a
commit, kept for `--commit`, and only of a shell call that runs `git commit`,
`merge`, `cherry-pick` or `revert`: a line exactly in git's shape (a branch
name git would take or `detached HEAD`, a hash of lowercase hexadecimal with
at least one letter, 192 bytes at most), cut to its bracket. Any other
output, a list or log line that looks like it included, is dropped unread.
`--show` alone, which reads the transcript again and stores nothing, also
prints a shell call's whole command and the head of its output (20 lines and
2 KB at most, then `[cut: 20 of 312 lines shown]`), each masked before it is
cut: a token, a key or a password in a known form is masked there too, but a
word with no secret's shape (a password typed as a plain word) is not, so
what a command printed is shown much as it was printed.
What is kept is masked before it is cached or printed. Characters that show
nothing (zero-width spaces and joiners, a byte-order mark, a soft hyphen,
direction marks) are taken out first. Then come named forms (known token
prefixes, JWTs, private key blocks, passwords in URLs, and in
`user:password@host` without a scheme when the password holds a digit or a
symbol, webhook URLs, Authorization and cookie headers, a long
flag that says secret, the password of `-u user:password`, the password switch
of `mysql -pX`, `sshpass -p`, `redis-cli -a`, `openssl -k`, `docker login -p`
or `az login -p` within the same command, the column under a secret's header
in a markdown table (with or without its delimiter row) or a CSV split by
commas, semicolons or tabs, and, once a secret's name stands on a line, the
rest of that line whatever marks, quotes or punctuation come between, or the
next line when the name ends its own or only a trailing `\` or a comment
follows it, past a rule or a setext underline, a fenced block's body up to
its closing fence (16 lines or about 1 KB at most); a quoted name's value in
a block (`variable "db_password" { default = "x" }`) or after a separator on
the next line (`{"password"` then `: "x"}`) too, and in YAML the `value:` of a
list item named by a secret (`- name: DB_PASSWORD`) or the `value:` or
`default:` of a block a secret's name opens, within six lines; a name is read
as the letters it shows, so full-width forms (`ｐａｓｓｗｏｒｄ`) and a few
Cyrillic and Greek look-alikes of Latin letters count too; kept is only a
rest that is plainly code, such as `process.env.X`, a type or a call), then a
backstop that masks
any word that reads as random. It weighs each two neighbouring characters: a
turn between letters and digits, a capital inside a word, a two-letter word
and a pair of letters that English words and code names seldom join weigh for
random; pairs words often join and the digits of a number weigh against. A
password's symbols (`!@#$%^&*?~`) inside a word weigh for it and do not split
it, and a base64 key is judged whole across its `/` and `+`. The weights add
up, so the longer a key, the more surely it is masked: in a seeded test of
1000 keys each, random keys of 20 characters or more (letters and digits,
base64, base64url, base36, hex, passwords with symbols) are missed at most 7
times in 1000, 16-character passwords with symbols 21 times. Hashes (4 to 16,
40 or 64 hex digits), UUIDs, paths, versions, numbers, words and identifiers
are left alone (5 of 6696 identifiers, paths and hashes in the test are
masked).

What the masking does not catch, because catching it would mask ordinary
text as well: a value that is plain words or a weak password under a name
that does not say secret (`key=correcthorsebatterystaple`, where `key` names a
map's key in code; `mysql -p hunter2`, where `-p` with a blank asks for the
password and the next word is the database; `bob:correcthorse@host`, or a
CSV header such as `db.password` that is not a name alone); a 40- or
64-digit hex secret whose name does not say secret, which reads as a git or
SHA-256 hash; a random key shorter than 12 characters; and a CSV cell holding
a comma.

When the masking learns a new form, the first search deletes every cache an
older envai built (an older envai leaves a newer one's caches alone), and
term bags are kept in envai's cache with owner-only permissions so repeated
searches stay fast. On a Mac, `envai recall --get-model` downloads a 113 MB Core
ML model once so `envai recall` reorders its top hits by meaning on the CPU, finding answers even when you ask in different words. Passage vectors
are cached owner-only in each profile's folder and removed with it; without the
model, or on Linux, recall stays keyword-only. The model is loaded only where
two entries or more matched: about 40 MB of memory and 40 ms. Where it cannot
answer, the hits come in keyword order and a line beside them says why.

`envai recall --tune` fine-tunes that model on your own sessions, on your Mac,
and recall switches to the result only if it finds clearly more. It says what
it will do and asks first (`--yes` agrees without the question; with no
terminal and no `--yes` it does nothing), and it does not start on battery.
It makes a Python 3.13 environment in envai's cache folder (`tune/`, yours
alone) from wheels pinned by version and sha256. Those wheels exist only for
CPython 3.13 on Apple silicon (arm64), so `python3.13` on the PATH is asked
what it is first, and any other build is refused by name before the question.
It downloads the base weights at
their pinned revision and sha256, and pairs each question you asked in this
account's sessions with its answers, masked like everything recall keeps:
training uses every answer of a turn, the check only its last. About 10% of
the sessions, picked by a hash of their id, are never
trained on: the old and the new model are both scored on them (recall@5,
through the same Core ML package recall loads), and the new one is kept only
when it scores at least 0.02 higher. Training runs about 10-30 minutes on the
GPU at a background priority; the pairs and the trained weights stay on the
computer and are deleted when the run ends, also when Ctrl-C stops it (Python
stops, envai cleans up and exits with an error); what a run killed outright
leaves, the next `--tune` or `--untune` deletes. A kept model lives beside the
downloaded one under a name made of its digest, so its passage vectors are
cached apart, and deleted with it; `envai recall --untune` switches back to
the model used before.

`envai recall --session <id>` lists one session's latest entries (10, or
`--limit N`), newest last, its subagents' among them, under the same masked
lines and addresses `--show` takes. Six characters of the id are enough (the
first eight are what the codeglance board shows); a prefix that starts more
than one id lists them, with their project and last write, and stops. With
words, `--session <id> <query>` searches that session alone. The id is found
by file name in the same profiles and folder as a search: a session of another
folder needs `--everywhere`, and without it reads as one that never was. Of
the sessions the id starts, only the first lines are read to tell their
folder; one from another account reads `no session <id> in this account's
transcripts` either way. A Codex session
is named by the UUID its rollout file ends in, and found by its start or by
the last eight characters recall shows as its address; only the newest 500
Codex sessions are searched. An Antigravity conversation is named by the UUID
of its `brain/<id>` folder, and found by its start (the eight characters recall
shows) among the newest 500 conversations, only where a search reads
Antigravity at all.

`envai recall --commit <sha>` goes from `git blame` to the conversation behind
a line: it prints the entry whose tool call git answered with its own
`[<branch> <hash>]` (the session that made the commit) under the three entries
before it in that transcript, which say why, then up to `--limit N` other
entries that name the commit, newest first, all under the addresses `--show`
takes. Give 7 to 64 hexadecimal digits; inside a git repository the prefix is
first resolved to the full hash. An entry names the commit when any prefix of
its hash of 7 or more digits stands as a whole word in its text, the kept
commit bracket included; where git cannot resolve it (no repository, or one without that
commit), a longer hash that starts with the digits given names it too. It searches the same profiles and folders as a search, all of
the account's folders with `--everywhere`. A commit is often made in a session
of another folder: where none here made it, the last line says so and reads no
other by itself. It takes no words, `--session` or `--show`. Only transcripts whose bytes hold the first seven digits are opened as
entries. Secrets are masked as everywhere else.

`envai recall --stats` counts how often agents looked something up: for each
Claude profile a search would read, the `envai recall` searches (with
`--session`), `--show`, `--commit` and `envai handoff` calls its sessions'
tool calls made in the last 7 days (or since `--since`), and in how many of
its sessions and subagent transcripts. It reads this folder's sessions, or
every folder's with `--everywhere`, under the same account boundary as a
search. A call counts where a command starts on the first line of a shell
call (at its head or after `;`, `|`, `&&`, `(`), once per tool call; a
mention in a prompt, a reply, an `echo`, a `grep` or a heredoc does not, nor
do `--help` and the settings (`--set`, `--tune`, `--get-model`). Only
transcripts written in the window are opened, only their lines that name
envai are parsed, and only numbers are printed:

```
recall lookups since 2026-12-08 11:19 UTC, every folder:
  main: 60 in 15 of 139 sessions, 5 of 157 subagents (search 39, show 20, commit 1, handoff 0)
```

`envai recall --set on` (or `--set off`, with optional `--profile NAME`) sets up
a Claude profile so that after a compaction the session is told how to look up
earlier entries, and every prompt after the compaction gets back the
pre-compaction entries of that session its words match (masked, and kept
owner-only). Only envai's own entries in `settings.json` are changed;
everything else stays as written.

How a prompt after a compaction is answered (#2):

- The first prompt after a compaction the session's own transcript confirms
  reads the transcript once and keeps a pool of its entries. Every entry
  weighs its words in the search, but only the person's turns and assistant
  text can come back, never a tool call or its output. An assistant text
  written after a tool brought something from outside in the same turn (a
  web fetch or search, an MCP tool other than the desktop app's own,
  codeglance and the widget drawer, a shell command running `curl`, `wget`,
  `gh`, `glab` and the like) never comes back, until the person writes
  again; an asked `envai recall` still finds it.
  Blockquotes and fenced blocks longer than 8 lines are taken out of each
  text before it is matched or shown. That prompt gets the entries closest
  to the compaction summary's last sections and to its own words. The
  summary is kept until the pool is written: a transcript that cannot be
  read or a pool folder that cannot be made leaves it for the next prompt.
- Every later prompt is searched in that pool, by BM25 only, and gets
  nothing when it holds fewer than 3 content words (stop words and
  confirmations such as "ok", "go ahead", "давай" do not count). A prompt
  that refers to the past outright ("as we decided", "go back to that",
  "как решили") is searched by the names and files of the last assistant
  turn beside its own words, however short it is.
- An entry is put back only when it holds at least half of the prompt
  terms' weight, at least 70% of the best match's share, and a prompt term
  the entries above it do not already hold; at most 3 a prompt, and never
  one already put back since the compaction. Recency orders the matches
  (an entry from the session's start weighs 0.85 of one from its end) and
  never cuts one.
- Each entry is shown under its `--show` address with how many entries
  before the compaction it was written, and "possibly outdated: <file>
  changed since" when a file it names (relative to the session's folder)
  was modified after it. Only files inside the session's folder or your
  home, named without `..`, are looked at, so a path on a network or a
  gone mount never holds the reply up. The whole block is at most 2 KB, inside a
  `<recalled-before-compaction>` wrapper no excerpt can close or reopen; an
  entry with no room left is its address line alone.
- A session that never compacted costs one missing file a prompt; a later
  prompt whose search takes longer than 80 ms gets nothing, and nothing
  is marked put back for it. The pool and
  what was put back live in the recall cache's `after-compaction/<session>/`
  (owner-only, emptied on the next compaction, deleted a week after the
  session's last use and whenever the mask changes).
- Each judged entry is one line of `after-compaction.log` in the recall
  cache (owner-only, turned over to `.log.1` at 256 KB): the time, the
  entry's address, its cover, its share of the best match's cover, whether
  it was shown and why not; a prompt not searched is one `skip:` line. No
  word of a prompt or an entry is written. It is there to find later where
  the floor and the margin belong.

It also adds a `SubagentStart` hook: a subagent starts with up to five entries
of this folder's past sessions closest to its task, each under its address for
`--show` (at most about 25 lines). The hook event does not carry the task, so
envai reads it from the parent's waiting Agent call in the parent's
transcript; when it cannot tell which call started the subagent (none yet, or
two of the same agent type at once, or a subagent started by a subagent), it
adds nothing. The search covers the same profile and folder as a plain
`envai recall`, masked the same way, and leaves out the parent's own
transcript and entries younger than five minutes. Only entries holding enough
of the task's rarer words are given, so an unrelated task gets nothing rather
than noise. It never holds a start: a search that takes longer than 2.5 s
gives nothing, and the hook always exits 0. To add it by hand, put this under
`"hooks"` in the profile's `settings.json`:

```json
"SubagentStart": [
  { "hooks": [{ "type": "command", "command": "command -v envai >/dev/null 2>&1 || exit 0; exec envai recall --event", "timeout": 10 }] }
]
```

What an agent is told, then, comes at four moments. A session that starts
or resumes gets one constant line (about 50 tokens, no model call, nothing
read): earlier sessions are searchable with `envai recall --compact "<words>"`
(`--everywhere` for every folder) and `envai recall --show <address>`, and
transcripts are not to be grepped. After a compaction the same
`SessionStart` entry instead names the session's own transcript and how to
look things up in it, with the same two commands, so the two never come
together. Every prompt
after a compaction gets the earlier entries its words match back, and a subagent
starts with the entries closest to its task. Any failure says nothing and
exits 0. A hook reads only the transcripts of the profile it runs under (the
one `CLAUDE_CONFIG_DIR` names, else `~/.claude`), compared by their real
paths: an event naming another profile's transcript gets nothing.

### Handing a session on

`envai handoff` prints one markdown packet for an agent that goes on with
someone else's session: by default the newest session of this folder other
than the one asking, under the same profile and account rules as `envai
recall`, or the one you name by its id or at least six characters of it.
The one asking is the session whose id the innermost agent gives it
(`CODEX_THREAD_ID` for a Codex, else `CLAUDE_CODE_SESSION_ID`), compared
whole, with its subagents; a Claude session a Codex was started inside of
can still be picked. Antigravity gives its sessions no id, so run from
Antigravity the newest may be its own: name the session there. A folder
whose only session is the one asking says so.

```sh
envai handoff > handoff.md      # then give the new agent handoff.md
envai handoff 4a0d0ff0 --max-bytes 30000
envai handoff 4a0d0ff0 --everywhere    # a session of another folder
```

It holds what the person asked last (their own prompts, never tool output),
why the session stopped where its transcript says (a usage limit and when it
resets, an API error, a compaction, or Esc), what a compaction left waiting
for the next prompt, the files its edit calls named (its subagents' too;
whether each edit took is not checked, so the section says to check the git
state where it is shown),
`git status --short --branch` and `git diff --stat HEAD` of the folder now,
its last ten commands with their exit status or first line of output, each
under its `--show` address, and the repository's `codeglance board` where
codeglance is installed (said to be for orientation only). git and
codeglance are asked with a five-second limit; whichever is missing, or
fails, leaves its section out. The whole packet goes through recall's
masker and is cut at 12 KB (`--max-bytes`), with a line saying so; every
byte printed, that line and the last newline among them, fits the limit,
and a limit too small for that line cuts without it.

The folder is the one the session ran in, as its transcript records it (an
Antigravity conversation's database), not merely the one you run `envai
handoff` in. When the two are in one checkout (the same repository root, or
the very same folder outside any) the packet shows this folder, files by
their paths from here. A session named by its id with `--everywhere` may have
run in another folder of the account: then the heading names both, and the git state,
board and file paths are of the session's folder. Another worktree of the
repository is another folder. When the transcript names no folder, or the
folder is gone, the heading says so and the packet leaves git and the board
out rather than show this folder's as the session's; files are then shown
from `~`.

### Working in a copy

`envai copy` starts an agent in a copy of the project, and only what you
looked at and took gets into the project itself.

```sh
envai copy start --agent codex   # copies the project, starts the agent there
envai copy start --sealed        # only if it cannot open the project's own files
envai copy diff                  # what it changed
envai copy take                  # into the project; asks at the terminal
envai copy drop                  # the copy goes to the Trash
```

What is copied, what can be taken and what keeps each agent in are in
[copy.md](copy.md).

### Discussion rooms

`envai room` lets Claude, Codex and Antigravity discuss one topic in turns,
through a small MCP server of envai's own. Discussion ends on agreement,
when the rounds run out or when fewer than two members remain. The first
remaining member writes the summary. You can add a word of your own at
any time with `envai room say`. Press **R** in the dashboard to read a room
or run `envai room list` for one line per room.

```sh
envai room open naming --topic "Pick a name for the new command" --turn-limit 3
envai room start naming       # uses the room's 3 minutes per turn
envai room list               # status, members, limit, activity and topic
envai room say naming "Keep it under five letters"
```

Choose 1 to 20 minutes per turn when opening the room. If you omit
`--turn-limit`, the room gets 5 minutes per turn. A limit passed to
`room start` applies to that run only and accepts the same range.

A member whose usage limit is spent is left out, and `start` says until when.
When too few are left to go on, nobody is started and nobody is dropped.

```sh
envai room decision naming    # what was decided, and how
envai room reopen naming --fact "The name is taken"
envai room start naming.2     # the review
```

A review is a new room for the same members that restates the whole decision.
`decision` always prints the newest one. In the dashboard's rooms **d** shows
it and **o** reopens the room. An agent that reopens a room for you
has to pass your request with `--asked TEXT`.

The rules, the one-time setup Antigravity needs, the limits and what keeps
the agents from changing anything are in [room.md](room.md).

### Claude limits

`envai ls`, `envai status`, `envai limits` and the dashboard say, for each
Claude profile, how much of the account's five-hour and weekly windows is
used and when each resets:

```text
5 h 35%, resets in 2 h 25 min · week 50%, resets in 5 d 18 h (as Anthropic counts it)
```

The shares are the account's own, the ones Claude Code's `/usage` shows, and
Claude Code itself is asked for them: envai starts
`claude -p /usage --output-format json` in the profile and reads what it
prints. Claude Code asks its server with its own login; envai never reads that
login, neither from the Keychain nor from `.credentials.json`, and sends
nothing itself. No model is called, so it costs the account nothing.

That Claude is the profile's own: the one envai installed for it, while it is
still the one that was installed, else the `claude` on your `PATH`. It is
started

- with `--safe-mode`, so none of your hooks (envai's included), MCP servers,
  plugins and skills run, and with no tool. A Claude too old to know the flag
  refuses to start, and the limits are estimated;
- with `--no-session-persistence`, so it leaves no conversation behind;
- in an empty folder made for it in the system's temporary one, so no project's
  settings are read and it is not counted among the sessions at work;
- with little of the terminal's environment: `HOME`, the system's `PATH`, the
  language, proxies and certificates, and what you switched off for Claude Code
  (`DISABLE_TELEMETRY` and the like). No key or token of the shell is passed on.

It takes two to ten seconds, most of them spent on what it also says of your
habits, which envai passes over. It is stopped after thirty, with all it
started, and also where envai is closed or killed meanwhile. At most three profiles are asked at once.

An answer is kept, and asked for again

| Where | once it is |
| --- | --- |
| `envai limits`, `envai status`, a room's start, the dashboard | 5 minutes old |
| `envai ls`, where the limits are one line among many | 30 minutes old |

or as soon as a reset it told has passed, once for that reset. One older than
a minute is shown with its age, `(as Anthropic counts it, 12 min ago)`. The
dashboard asks away from the screen, shows what was told last until the answer
comes, and never asks while an answer is still to come. Where Claude Code did
not answer, the last answer stands until a window of it resets, for five hours
at most, and it is not asked again for ten minutes: a locked Keychain may ask
you first, each time.

With no network, or with `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` set in the
terminal or in the profile's settings, Claude Code does not reach its server. It
tells what it knew before, which envai shows with its age, or nothing.

`/usage` prints text for people, so envai takes only what is written exactly as
it knows it. A line it does not know leaves the limits to the estimate, and a
reset it cannot read is not shown. The week of a single model, which `/usage`
prints too for some plans, is not shown.

Where Claude Code cannot tell (nobody is signed in, a login by an API key, no
`claude` or one too old), the windows are estimated from the
profile's transcripts, and said to be:

```text
estimate · 5 h 2.5M tokens, resets in 3 h 7 min · week reached, resets in 13 h 55 min (tokens counted from its transcripts)
```

When Claude answers with a limit it writes into the transcript which window
was met and when it resets: that is the account's own word, and while it
holds the window reads `reached`. Otherwise the numbers are an estimate.
After a reset Claude named, the next five hours begin with the first message
from it; with none named, they are the block that began with the first
message after the last block ended. The week is the last seven days, and its
reset is known only once Claude named it. Tokens are input, output and cache
writes of each message, counted once, and cache reads are left out. A share
is given only where the account was refused before: it is the tokens of now
against those it held then, and Anthropic does not weigh every token alike,
so it can be far from the account's own.

What was told and read is kept owner-only in envai's cache (`limits/`): the
shares and resets, the paths of transcripts, how far each was read, tokens per
minute and the limits recorded, but no login and no text of any message. Only transcripts written in the last
eight days are read, each from where the last read stopped. The first look
reads the week once (about two seconds for 1.4 GB of transcripts), after that it takes
a tenth of a second, and an estimate is reused for a minute. The dashboard
works it out away from the screen. envai never switches accounts for you.

### Antigravity limits

`envai limits` and the dashboard show what `agy usage` tells: for each group
of models (Gemini; Claude and GPT) the share used of its five hours and its
week, and when each resets. `agy` says what is left, envai what is used, as
for the other agents. A share reads 100% only when nothing is left.

envai starts `agy usage --json`, which asks Google with its own login; envai
never reads that login. It is started in `/`, so no project's rules or
servers are loaded, without a log file, and is killed after ten seconds. That
start takes two or three seconds, so an answer is kept for five minutes, or
until a window it told of resets, in a file only you can read in envai's cache
(`quota/`): shares, resets and names of windows. While `agy` does not answer,
its last answer stands for up to a week, with its age.

`agy` is asked only where it keeps its login in a file, as it does since 1.5,
so it never opens a sign-in by itself. Elsewhere only recent session files are
counted.

In the dashboard's list the share beside a name is that of the fullest window,
whichever agent it is, with the window's name: `35% 5 h`, `82% week`. Of two
as full, the longer one counts. A window that has reset is not counted, and
the name goes where there is no room for it. The profile's details say which
group of models it is. **L** shows every profile's windows with the same
gauges, when each resets and how long ago the agent told it.

### The scan and the watch

Before an agent starts through envai, what it will read as instructions is
read for what could make it harm you: a danger stops the start, a caution is
said in one line. `envai scan` shows the same for the folder you are in.

```
envai scan                         what Claude reads here
envai scan codex --profile team    another agent, another profile
envai scan --trust a.md b.md       trust files as they are now (or --trust a.md --trust b.md)
envai scan --trust <folder>        what stops a start in it, such as a plugin's, shown and asked once
envai scan --judge                 a second opinion on every file not judged yet
envai scan --trusted               the trusted files, when, and whether each still matches
envai scan --judge-preview a.md    what a judge would be sent of a.md, secrets masked; asks none
envai config scan-judge off        turn the second opinion off (it is on by default)
envai config judge local           only a model on this computer may be sent this folder's files
```

`--trust` asks at the terminal and refuses an agent; `--trusted` and
`--judge-preview` only read, and need no terminal. A trusted file is trusted
for its exact bytes: change it and it is read again.

```
envai watch                        on or off, its last run, the quarantine
envai watch --json                 the same for another program; reads only
envai watch on                     what a first run would move, then on after a yes
                                   (envai init turns it on by itself)
envai watch off                    off, and init leaves it off from then on
envai watch restore <id>           put one back and trust it, after a yes
envai watch forget <id>            delete one for good, after a yes
envai asker                        which program may ask you on the screen
envai asker on <program>           let one, after a yes; envai keeps its own copy of it
envai asker off                    let none
```

`on`, `off`, `restore` and `forget` need a person at the terminal; `init`
turning it on needs none. In the dashboard `!` opens the quarantine, with the
last two on `r` and `x`, and `o` to show it in the Finder; the watch is turned
on and off in the [settings](settings.md#in-the-dashboard). `envai upgrade`
keeps the watch pointed at the new envai. All of it is in [The scan and the
watch](scan.md).

