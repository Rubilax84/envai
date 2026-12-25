# envai: The base and the settings

[Back to the README](../README.md)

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
| `sandbox-commands` | `off` | run Claude's commands in its sandbox, without the rest of `confine` ([how](how-it-works.md)) |
| `allow-read` | none | extra folders readable while confined |
| `allow-edit` | none | extra folders it may change while confined; with `sandbox-commands`, its commands |
| `allow-net` | any | sites its commands may reach while confined or with `sandbox-commands`: `any`, `none`, or a list |
| `allow-mcp` | any | MCP servers it takes: `any`, `none`, or a list |
| `allow-recall` | `off` | while confined, masked copies of the folder's earlier Claude sessions to read ([how](how-it-works.md)) |
| `strict` | `off` | `on`: start an agent only where every guarantee holds; `whole`: and only with no hooks, MCP servers or helper programs outside the walls ([how](how-it-works.md)) |
| `judge` | unset | who alone may be sent the files of its folders for the scan's second opinion: `off`, `local`, `claude`, `codex`, `antigravity` ([how](scan.md#who-may-be-sent-the-files-of-a-folder)) |
| `inherit` | `off` | read `CLAUDE.md` of the parent folders too |
| `env` | none | `NAME=value` pairs for Claude |
| `env-keep` | none | `ANTHROPIC_*` and `CLAUDE_*` variables to let through |
| `args` | none | arguments added to every launch |
| `gh-config` | none | folder of gh's GitHub login in the profile's folders ([how](commands.md)) |

The `usual` channel follows the `claude` you have without envai. Lists are comma
separated: `envai config allow-edit ~/work/api,~/work/web`. All of them can be
changed [in the dashboard](#in-the-dashboard) too, the folders without typing.
`envai config` names the variables and hides their
values; `envai config env` tells them. Arguments are shown with what looks
like a secret masked (`--password,[masked]`), the same masking `envai recall`
uses, wherever they are shown, `envai status --json` included; Claude is
still started with them as set.

An envai before 0.35.0 cannot read its list of profiles while the
setting is on in one; turn it off before going back to one. The same holds
for an envai that does not know `judge` yet: `envai config judge none` first.

`allow-edit` and `allow-read` are for every session of the profile. A group is
for the sessions in it:

```
envai group backend ~/work/api ~/work/web ~/work/proto --read ~/work/docs
```

A confined session that starts in one of the three may change them all and read
the docs; one that starts elsewhere gets nothing of it. The same command with
other folders replaces them, `--remove` forgets the group.

## In the dashboard

Press `,`. One page holds everything there is to set: a row is a name, what it
is now and what it does. `↑` `↓` move, Enter changes the row you are on, Esc
goes back. No setting has a key of its own on the main screen.

| Row | Where | Enter |
| --- | --- | --- |
| `skin` | envai | opens [the skins](skins.md) |
| `quarantine watch` | envai | asks, then turns [the watch](scan.md#in-the-dashboard) on or off |
| `IDE setup` | envai, while an IDE found here is not set up | does what `envai ide` does |
| `use everywhere else` | the profile, unless it is of one folder | makes it the profile of every folder that was given no other |
| `codeglance` | the profile | turns it on or off, or offers to install it |
| every key of the table above | a Claude profile, but the usual one | the next of its values, a line to type in, or for `allow-read` and `allow-edit` the tree of folders |
| `folder groups` | a Claude profile, but the usual one | the groups, to add, change and forget |

The second half of the page is of the profile that is selected on the main
screen. Codex, Antigravity and the usual `~/.claude` have no options of envai's,
so those rows are not there. The three settings of [the scan](#the-scan) are
only for the command line.

Whatever opens to change a row, you come back to that row, with what came of it
said above the keys. A value that will not do is refused in the words of `envai
config`, and what you typed is still there to put right.

**It asks before it opens something.** `confine`, `strict` or
`sandbox-commands` turned off, `allow-net` or `allow-mcp` set to `any`, `judge`
unset or given to another judge, and the watch turned off or on are asked first, with one sentence on what follows; only
`y` does it. A change that only takes away is not asked about.

**Secrets stay off the screen.** The row of `env` tells the names and the row of
`args` masks what looks like a secret. The line they are typed in opens empty,
because what is typed takes the place of the whole list: Enter on an empty line
changes nothing, and `none` clears the list after a yes. While you type, only
the `NAME=` or `--flag=` before each value is readable, and a refusal does not
repeat the text.

How it is built, in `src/ui/dashboard`:

- `settings.rs` has the one list of rows. A new setting is one `Entry` in it.
  A new `Key` of `core::config` is a row by itself, and does not compile until
  `options.rs` says how it is changed.
- `Mode::Settings` keeps the name of the row and, over the page, the mode that
  was opened from it. A key goes to that mode first; when it would go back to
  the main screen it goes back to the page. The dialogs know nothing of it and
  go where they went before when they are opened from elsewhere.
- `options.rs` sends every option as `Action::Set`, which `commands::config::set`
  takes or refuses: there is no second check in the screen. The refusal of `env`
  repeats what was typed, so `commands/dashboard.rs` says it in words of its own.
- `loosening.rs` alone decides what is asked first, by the options before and
  after. The watch asks in the quarantine's own question.
- `settings_view.rs` draws from what the dashboard already holds: no file is
  read for it.

## The scan

Three settings are for this computer, not for a profile: every agent and
profile is scanned the same way. Set them with `envai config <key> <value>`.

| Key | Default | Meaning |
| --- | --- | --- |
| `scan-judge` | `auto` | a small model reads the instructions too: `off`, `auto`, `claude`, `codex`, `antigravity`, `local` |
| `scan-judge-model` | its own | the judge's model, or `none` for the agent's own small one |
| `scan-judge-url` | `http://127.0.0.1:11434/v1` | where a local model answers; only an address on this computer is taken |

`auto` asks the agent that starts, if it is installed and signed in, else the
first other one that is; where none is, the rules read alone and nothing is
said of it. Each question uses that agent's own login and counts toward its
usage, and the files go to its provider as they do when the agent reads them;
`local` keeps the files on this computer. `envai config scan-judge off` turns
it off, and stays off: only a setting left unset follows the default. The
`judge` of a profile narrows this for its folders and never widens it. See
[The scan and the watch](scan.md#the-judge).
