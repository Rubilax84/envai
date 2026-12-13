# envai

Which Claude, Codex or Antigravity works in which folder. Every login on your Mac or
Linux computer, kept apart and seen at once, the way nvm does it for node.

```
$ envai ls

╰●●●╯ envai  3 profiles

● main      Claude Max 5x   me@example.com
  ╰ everywhere else

● work      Claude Team     me@company.com  Company  Claude 2.1.330
  ├ ~/work/shop      ◀ you are here
  ╰ ~/work/billing

● client    Claude Pro      me@client.com  Claude 2.1.330
  ╰ ~/work/client    own login
```

You have a personal Claude and a work one. Tell a folder which one it uses,
once, and type `claude` there as always:

```
cd ~/work/shop
envai use work
claude
```

In `~/work/shop` and everything under it, `claude` is now the work Claude. One
folder up it is yours again. A login is used by as many folders as you like,
and you sign in to it once.

![The dashboard: three profiles with their logins and plans, who is at work and
in which folders, the conversations of one profile, and a group of its
folders](docs/dashboard.gif)

## Install

```
curl -fsSL https://gitlab.com/dryaglin.andrei/envai/-/raw/main/install.sh | sh
```

It puts one program for Apple silicon and Intel Macs, or a static one for Linux
on x86-64 or ARM64, into `~/.local/bin`, after checking its SHA-256. It needs no sudo. Run it again to update. To choose the
folder or the version:

```
curl -fsSL https://gitlab.com/dryaglin.andrei/envai/-/raw/main/install.sh |
  ENVAI_INSTALL_DIR=~/bin ENVAI_VERSION=0.19.0 sh
```

With Homebrew on a Mac, `brew upgrade envai` then updates it:

```
brew install rubilax84/tap/envai
```

The program is not notarized by Apple: installed this way it runs, but macOS
stops a copy downloaded in a browser. The Intel half is built and not yet
tried on an Intel Mac.

To build it yourself from crates.io you need [Rust](https://rustup.rs) 1.89 or newer:

```
cargo install --locked envai
```

## Profiles

A profile is one login with its history, skills and settings. There are four
kinds, and the first two are there before you do anything:

- **main** is your usual Claude, `~/.claude`. envai leaves it as it is.
- **Yours from before**: each `~/.claude-something`, and any profile that a
  folder's `.envrc` names. They keep their logins; `envai rm` asks before
  moving one to the Trash.
- **Made by envai**: `envai add client` makes one and signs you in.
- **A folder's own**: `envai init` puts Claude and its login inside the
  folder, where no other folder can use it.

What starts in a folder is decided in this order: the folder itself or the
nearest one above it that was told, or that has a login of its own; then
`CLAUDE_CONFIG_DIR` of the terminal, as direnv sets it; then the default.
`envai current` names the answer and the reason.

### Which account a terminal is in

Every agent envai starts is told its profile's name in `ENVAI_PROFILE`, so a
status line can show it beside the model. In Claude Code's
`statusLine` script, for example:

```sh
printf '%s · ' "${ENVAI_PROFILE:-main}"
```

## Codex

OpenAI's Codex CLI has profiles the same way. `~/.codex` is your usual Codex,
called `codex`, and each `~/.codex-something` is found as `codex-something`.
`envai add team --agent codex` makes one. After `envai use codex-work` in a
folder, typing `codex` there starts it with `CODEX_HOME` on that profile, and
without the terminal's `CODEX_API_KEY` and `OPENAI_API_KEY`: a key exported for
everything would sign the profile in as somebody else. A folder can use a
Claude profile and a Codex one at once, and `envai unuse` frees it of both.
`default --agent codex` shows Codex's default.

`login`, `logout`, `status` and `rm` work as they do for Claude. envai sees a
login by its `auth.json` or its Keychain entry without opening either, and
`status` asks Codex whether it is ChatGPT or an API key.

`envai list` and the dashboard show each Codex at work under its profile, with
its folder and how long it has run. Codex writes nothing of a running session,
so envai asks `ps` and `lsof` which of your `codex` processes hold a profile's
files open, and reads none of them. Its background `app-server` is nobody at
work and is left out.

envai starts the Codex you installed, and gives it codeglance (see
[Commands](#commands)); no more for now: versions,
`confine`, the base, `doctor`, the editors, groups and the history are for
Claude profiles.

## Antigravity

Google's Antigravity CLI, `agy`, keeps everything in
`~/.gemini/antigravity-cli`, which nothing moves, and its Google login once
for the whole Mac: in a file of that folder since 1.5, in one Keychain entry
before. So it has its usual profile alone, called
`antigravity`: a second one would share the first one's login, and
`envai add --agent agy` says so. Typing `agy` starts it as it is; `envai run
--agent agy --profile antigravity` does the same from a script. You sign in
and out in `agy` itself (`/login`, `/logout`); `status`, `list` and the
dashboard tell whether there is a login, which envai never reads.
Its MCP servers are those of every folder, in `~/.gemini/config/mcp_config.json`.
`envai list` and the dashboard show each `agy` at work, with its folder and
how long it has run, told the way a Codex is; its servers and the commands
that only answer (`agy mcp`, `agy acp`, `agy update` and the like) are nobody
at work.

Gemini CLI was here before: Google no longer signs in individuals to it and
sends them to Antigravity. envai lets its profiles go: a list that names them
is read without them, and their folders stay where they are.

## A skill for the agent

An agent does not know envai is there. [`skills/envai/SKILL.md`](skills/envai/SKILL.md)
tells it how to search earlier sessions with `envai recall`, how to take over
a stopped one with `envai handoff`, and which commands (logins, profiles,
installs) are yours alone. It is one file in the format Claude Code, Codex and
Antigravity read. `envai codeglance on <profile>` installs it into that
profile's skills folder, together with codeglance's own skill (the text
`codeglance skill` prints; an older codeglance has none, and the profile gets
envai's alone), and `off` takes both out again. envai replaces or removes
only a copy it wrote itself and nobody has edited since, and it keeps a
record of what it wrote beside each; a skill you wrote or changed, and a
skills folder or file that is a link, are left as they are and said so.
Where two profiles read one skills folder, `off` leaves the skills while the
other still has codeglance. Or ask the agent to install it, or do it by hand:
[`skills/README.md`](skills/README.md) says where each agent keeps its skills.

## Commands

`envai` alone opens the dashboard, where all of this is one key away. It shows
which Claudes are at work, where and for how long, and `h` lists the
conversations of a profile: Enter goes on with one in its folder. Esc closes
what is open in it, and only `q` leaves it. Opened in your home folder, it
offers the profile's own folders to start Claude in: Claude asks to trust the
home folder at every start, and any other folder once. A confined profile does
not start in the home folder, which holds everything else, nor where it could
let itself out: among envai's own files or in a profile.

An agent with no profile yet, Codex or Antigravity, has a row of its own under
the profiles: Enter offers to install one this Mac lacks, and starts one
installed and never run in the folder you are in, after which its usual
profile takes the row's place.

An agent this Mac lacks is offered, not failed on: Enter, `l` or `a` on a
profile whose Claude, Codex or Antigravity is not installed says so and offers
to install it its own way: Claude and Codex with npm (`npm install -g
@anthropic-ai/claude-code`, `@openai/codex`), Antigravity with Google's
installer (`curl -fsSL https://antigravity.google/cli/install.sh | bash`,
shown whole before it runs; the script is fetched to the end, and given to
bash only if it all came). The commands say the same where they would start
it, and an agent installed into `~/.local/bin` starts before a new terminal
has it on `PATH`. envai brings the Claude of its own profiles itself; only
the usual one is the `claude` you install.

| Command | What it does |
| --- | --- |
| `ls` | every profile, its account, its folders, who works on it now and its Claude limits; `--json` for scripts |
| `current` | what `claude` starts in this folder, and why |
| `use [profile] [folder]` | this folder uses the profile; without a name it offers a list |
| `unuse [folder]` | the folder goes back to what starts without it |
| `add <name>` | a new profile, signed in |
| `alias <old> <new>` | another name for a profile; folders stay on it |
| `default [profile]` | what starts everywhere else |
| `init [folder]` | a login of the folder's own |
| `login [profile]` | sign in |
| `logout [profile]` | sign out |
| `status [profile]` | one profile closely |
| `config [key] [value]` | show or change settings; `--profile` for another one |
| `group [name] [folders]` | folders that belong together, for the sessions in one of them |
| `update [profile]` | its newest Claude, or the same one repaired; `--to 2.1.330` for that one |
| `why <path>` | whether a confined Claude may read and change it, and what decides that |
| `ide` | VS Code and the like start the Claude of the folder they have open; `--undo` |
| `github` | a GitHub login only the profile's Claude uses; `--logout` |
| `handoff [session]` | one masked packet to go on with a session: the last asks, why it stopped, its files and commands, the folder's git state, the codeglance board; `--max-bytes` |
| `recall [query]` | search earlier Claude, Codex and Antigravity sessions of this account; `--everywhere`, `--since`, `--agent`, `--per-session`, `--limit`, `--show`, `--session`, `--commit`, `--tune` |
| `codeglance [on\|off] [profile]` | give the profile's agent codeglance, or take it away; alone, which have it |
| `upgrade` | the newest envai itself, brought the way this one came |
| `versions` | the versions of Claude on this Mac and who uses them |
| `install <program>` | `claude@2.1.337`, `claude@stable` or `claude@latest` into envai's store; `codex`, `agy` or `codeglance` by its own installer |
| `uninstall <program>` | a Claude version out of envai's store, or `codex`, `agy`, `codeglance` by whatever put it here; asks first, `--yes` does not |
| `ls-remote [program]` | the newest of each, and which this Mac has and who uses it |
| `doctor [profile]` | check that it works and nothing else can use it |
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
commands, the profiles, the groups, the programs and the folders you type to envai.

An IDE gets the Claude of the folder it has open. The JetBrains plugin types
`claude` into the terminal, so there is nothing to do. For VS Code, VSCodium,
Cursor and Windsurf run `envai ide` once, or press `i` in the dashboard: it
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

Any profile's agent, Claude, Codex or Antigravity, can have
[codeglance](https://gitlab.com/dryaglin.andrei/codeglance): a map of the code,
so the agent reads the lines it needs instead of whole files, and a board the
agents working in one folder share: who is there, which files each is
changing, and notes for each other. Press `a` on a profile in the dashboard, or
run `envai codeglance on work`. Where codeglance is not installed, envai says
what it is and offers to install it: with Homebrew where `brew` is, `brew
install rubilax84/tap/codeglance`, a ready binary in seconds; elsewhere
`cargo install --locked codeglance` builds it.
envai adds it with the agent's own command (`claude mcp add`, `codex mcp add`,
`agy mcp add`), so it is there from the profile's next session. A Claude
profile also gets codeglance's entries in its `settings.json`, which bring the
board's news into the conversation and give each subagent a seat of its own
at the board, and a confined Claude that takes only the MCP servers it names
gets codeglance among them. A Codex profile gets the same entries in its
`hooks.json`, beside its `config.toml`: the board's news, and word when Codex
changes a file another agent claimed. Codex runs them only once you trust
them, with `/hooks` in Codex; until then the dashboard's details and
`envai codeglance` say that Codex waits for your OK. Each agent also gets a
few lines in its global instructions, between `envai:begin`/`envai:end`
markers: Claude's `CLAUDE.md` in its profile, Codex's `AGENTS.md` in its
`CODEX_HOME`, Antigravity's `~/.gemini/GEMINI.md`. They say what `envai recall`
and codeglance's board, claims and code tools are for; the rest of the file
stays as written, and `off` takes them out. Each agent also gets two skills
in its skills folder, envai's own and codeglance's, as described under
[A skill for the agent](#a-skill-for-the-agent). Marker lines count only as lines
of their own outside a code fence; a file whose markers do not make one
block, a link to a missing file, or a file envai cannot read is left alone
and said so. The file may be one other agents share, such as a `CLAUDE.md`
linked from another profile, or `~/.gemini/GEMINI.md`, which Gemini CLI
reads too. Entries an older envai wrote are brought up to
date when the profile's Claude next starts. A `settings.json` envai cannot
read, or one that changed while envai was writing it, is left as it is; its
permissions and a link to it stay. `off` takes all of it out and leaves the
rest as it was. `t` in the dashboard shows the board of the folder
you are in.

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
parse. It searches only Claude profiles
signed in to the calling profile's account, the same email in the same
organization (work sessions never appear in personal ones, even under one
email; a profile whose email or organization is unknown is searched only as
the calling profile), in this folder, the folders under it and the git worktrees
its repository lists (by the folder each session recorded it ran in, so a
sibling such as `app-other` or `app.x` next to `app-x` is not this folder; a
transcript that records no folder is found only with `--everywhere`), or
everywhere with `--everywhere`. The calling profile is the one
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
conversation with no database, or a Mac with no `/usr/bin/sqlite3`, is in no
folder and found only with `--everywhere`. Only the newest 500 conversations
are searched, addressed by the first eight characters of their id
(`0a1b2c3d antigravity #3`).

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
model, or on Linux, recall stays keyword-only.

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
by file name in the same profiles as a search, and only that session's
transcripts are opened; one from another account reads `no session <id> in
this account's transcripts`, the same as one that never was. A Codex session
is named by the UUID its rollout file ends in, and found by its start or by
the last eight characters recall shows as its address; only the newest 500
Codex sessions are searched.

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
the account's folders with `--everywhere`, and automatically, with a one-line note, when this folder's sessions name nothing, and takes no words, `--session` or
`--show`. Only transcripts whose bytes hold the first seven digits are opened as
entries. Secrets are masked as everywhere else.

`envai recall --set on` (or `--set off`, with optional `--profile NAME`) sets up
a Claude profile so that after a compaction the session is told how to look up
earlier entries, and the first prompt after the compaction gets back the closest
pre-compaction entries from that session automatically (masked, and kept
owner-only while waiting). Only envai's own entries in `settings.json` are
changed; everything else stays as written.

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
or resumes gets one constant line (about 40 tokens, no model call, nothing
read): earlier sessions are searchable with `envai recall "<words>"`
(`--everywhere` for every folder) and `envai recall --show <address>`, and
transcripts are not to be grepped. After a compaction the same
`SessionStart` entry instead names the session's own transcript and how to
look things up in it, so the two never come together. The first prompt
after a compaction gets the closest earlier entries back, and a subagent
starts with the entries closest to its task. Any failure says nothing and
exits 0. A hook reads only the transcripts of the profile it runs under (the
one `CLAUDE_CONFIG_DIR` names, else `~/.claude`), compared by their real
paths: an event naming another profile's transcript gets nothing.

### Handing a session on

`envai handoff` prints one markdown packet for an agent that goes on with
someone else's session: by default the newest session of this folder, under
the same profile and account rules as `envai recall`, or the one you name by
its id or at least six characters of it.

```sh
envai handoff > handoff.md      # then give the new agent handoff.md
envai handoff 4a0d0ff0 --max-bytes 30000
```

It holds what the person asked last (their own prompts, never tool output),
why the session stopped where its transcript says (a usage limit and when it
resets, an API error, a compaction, or Esc), what a compaction left waiting
for the next prompt, the files its edits touched (its subagents' too),
`git status --short --branch` and `git diff --stat HEAD` of the folder now,
its last ten commands with their exit status or first line of output, each
under its `--show` address, and the repository's `codeglance board` where
codeglance is installed (said to be for orientation only). git and
codeglance are asked with a five-second limit; whichever is missing, or
fails, leaves its section out. The whole packet goes through recall's
masker and is cut at 12 KB (`--max-bytes`), with a line saying so.

### Claude limits

`envai ls`, `envai status` and the dashboard say, for each Claude profile,
how much of the account's five-hour and weekly windows it used and when each
resets:

```text
5 h 2.5M tokens, resets in 3 h 7 min · week reached, resets in 13 h 55 min (tokens counted from its transcripts)
```

The source is the profile's own transcripts, because it is the one local and
reliable one. Claude Code's `/usage` asks an undocumented endpoint with the
login's OAuth token, and envai never reads a token. When Claude answers with
a limit it writes into the transcript which window was met and when it
resets: that is the account's own word, and while it holds the window reads
`reached`. Otherwise the numbers are an estimate. The five hours are the
block that began with the first message after the last block ended. The week
is the last seven days, and its reset is known only once Claude named it.
Tokens are input, output and cache writes of each message, counted once,
and cache reads are left out. Claude does not publish what a plan holds, so
there are no percentages.

What was read is kept owner-only in envai's cache (`limits/`): the paths of
transcripts, how far each was read, tokens per minute and the limits
recorded, but no text of any message. Only transcripts written in the last
eight days are read, each from where the last read stopped. The first look
reads the week once (about two seconds for 1.4 GB of transcripts), after that it takes
a tenth of a second, and an answer is reused for a minute. The dashboard
works it out away from the screen. envai never switches accounts for you.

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

| Key&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;&nbsp; | Default | Meaning |
| --- | --- | --- |
| `base` | none | folder with shared skills, rules and settings |
| `channel` | `usual` | `usual`, `stable`, `latest`, or a version such as `2.1.330` |
| `confine` | `off` | keep Claude's file access inside the folder |
| `allow-read` | none | extra folders readable while confined |
| `allow-edit` | none | extra folders readable and writable while confined |
| `allow-net` | any | sites its commands may reach while confined: `any`, `none`, or a list |
| `allow-mcp` | any | MCP servers it takes while confined: `any`, `none`, or a list |
| `inherit` | `off` | read `CLAUDE.md` of the parent folders too |
| `env` | none | `NAME=value` pairs for Claude |
| `env-keep` | none | `ANTHROPIC_*` and `CLAUDE_*` variables to let through |
| `args` | none | arguments added to every launch |

The `usual` channel follows the `claude` you have without envai. Lists are comma
separated: `envai config allow-edit ~/work/api,~/work/web`. In the dashboard `f`
gives folders without typing, `g` makes groups of them, `w` names the sites and
`m` the MCP servers. `envai config` names the variables and hides their
values; `envai config env` tells them. Arguments are shown with what looks
like a secret masked (`--password,[masked]`), the same masking `envai recall`
uses, wherever they are shown, `envai status --json` included; Claude is
still started with them as set.

`allow-edit` and `allow-read` are for every session of the profile. A group is
for the sessions in it:

```
envai group backend ~/work/api ~/work/web ~/work/proto --read ~/work/docs
```

A confined session that starts in one of the three may change them all and read
the docs; one that starts elsewhere gets nothing of it. The same command with
other folders replaces them, `--remove` forgets the group.

## How it works

```
~/.config/envai/nests.json           which folder uses what, and what it is called
~/.config/envai/profiles/client/     a profile envai made
    bin/claude     Claude Code, an APFS clone that takes no extra disk
    home/          login, history, skills of its own
    settings/      what each launch is given

~/work/shop/.envai/                  the same, for a folder with its own login
```

What envai needs for a profile that was there before is under `profiles/` too,
so nothing is added to yours, unless you give it a base. A folder told to use a
profile gets no files.

- **The login stays where it is.** Claude runs with `CLAUDE_CONFIG_DIR` set to
  the profile. macOS Keychain keys the login by that path, so a copied or moved
  one is signed out; on Linux Claude keeps it in the profile's
  `.credentials.json`. envai asks the Keychain, or on Linux the Secret Service
  through `secret-tool`, whether a login exists and never reads it. When the login ends is what the profile's own Claude says to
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
  checksum (and, from the first signed release on, the maintainer's signature over it) and starts; Homebrew's own is left to `brew upgrade`. A list that a
  newer envai wrote is refused, never read in part.
- **A repository cannot plant one.** The list is kept outside the folders. A
  cloned project that ships its own `.envai` is not in it, so none of it runs.
  An `.envrc` is only read, and only one you allowed in direnv and did not
  change since, as direnv itself would load it. Where it names
  a profile, `claude` goes past envai, unless the profile is confined. `init`
  refuses to adopt it too. A binary that was replaced, or a `.envai` that
  was committed, in capitals or not, stops the launch. git is asked only in a
  repository, and runs none of its programs; a git that cannot answer there
  stops the launch too, rather than being taken for a no.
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
  those in the profile's own settings do. With `allow-mcp`, Claude is handed the
  servers it names, as you added them to the profile, and looks for no others:
  not those of the project, of plugins or agents, whatever they are called, nor
  your connectors and Chrome. An `--mcp-config` you pass counts too. Memory and
  plans of a profile inside the folder are kept in `.envai/memory` and
  `.claude/plans`.

## What it is not

envai separates accounts and instructions. It is not a wall against you
or against other programs: anyone who runs as your user can set
`CLAUDE_CONFIG_DIR` or `CODEX_HOME` by hand and use the login elsewhere. `confine` leans on
Claude Code's own limits and its sandbox, and is as strong as they are.
MCP servers run outside it, so do the programs that plugins, or a project you
trusted, name as hooks: `allow-mcp` chooses the servers, the hooks are chosen by
whom you trust. Commands can read what lies outside
your home, such as `/etc` and `/Applications`. Unless `allow-net` names the sites,
which ones Claude reaches is up to its own questions, and in `bypassPermissions`
it asks none.

Skills of a parent folder cannot be shut out when the project is not a git
repository. `envai doctor` says when that is the case.

`git clean -fdx` deletes `.envai` with everything else that is ignored.
Run `envai update` afterwards and sign in again; the history is gone.

## Try it without touching your setup

`ENVAI_DIR=/tmp/try envai init ~/some/folder` keeps the list and
the download cache in `/tmp/try`.

## Develop

```
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```

GitLab runs the same on every push. A tag `v<version>` is built there for both
kinds of Mac and for Linux on x86-64 and ARM64 with `scripts/build-release.sh` and published as a release; the
tag's text is its note. `scripts/formula.sh` then prints `Formula/envai.rb` for
Homebrew, with the checksum published beside the program.

`src/core` knows nothing of the terminal, `src/ui` draws and decides nothing,
`src/commands` joins them. What is particular to Claude Code is in
`src/core/claude.rs`, to Codex in `src/core/codex.rs`, to Antigravity in
`src/core/antigravity.rs`; the agents envai only starts are told at work by
`src/core/outside_live.rs`, from what each says of itself in `Outside::watched`; another
assistant is another such file behind the traits of `src/core/agent.rs`. What
envai does with one it only starts, it asks of the `Outside` trait, and of
`SignsIn` where envai may sign its profiles in and out. Where
Claude comes from, whether a binary is genuine and whether a login exists are
traits (`ReleaseSource`, `SignatureCheck`, `Logins`, `Processes`), so the tests
download nothing and ask no Keychain. A new `doctor` check is one function in the list.
On a Mac, `tests/dashboard_actions.rs` drives the dashboard itself in a terminal
of its own through `/usr/bin/expect`, with fake installers and agents in a home
of its own; elsewhere those tests are left out.

## License

MIT. An independent project, not affiliated with or endorsed by Anthropic.
Claude and Claude Code are Anthropic's; using them is subject to Anthropic's
terms.
