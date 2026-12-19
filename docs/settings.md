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
| `strict` | `off` | start an agent only where every guarantee holds ([how](how-it-works.md)) |
| `inherit` | `off` | read `CLAUDE.md` of the parent folders too |
| `env` | none | `NAME=value` pairs for Claude |
| `env-keep` | none | `ANTHROPIC_*` and `CLAUDE_*` variables to let through |
| `args` | none | arguments added to every launch |
| `gh-config` | none | folder of gh's GitHub login in the profile's folders ([how](commands.md)) |

The `usual` channel follows the `claude` you have without envai. Lists are comma
separated: `envai config allow-edit ~/work/api,~/work/web`. In the dashboard `f`
gives folders without typing, `g` makes groups of them, `w` names the sites and
`m` the MCP servers. `envai config` names the variables and hides their
values; `envai config env` tells them. Arguments are shown with what looks
like a secret masked (`--password,[masked]`), the same masking `envai recall`
uses, wherever they are shown, `envai status --json` included; Claude is
still started with them as set.

An envai older than `allow-recall` cannot read its list of profiles while the
setting is on in one; turn it off before going back to such a version.

`allow-edit` and `allow-read` are for every session of the profile. A group is
for the sessions in it:

```
envai group backend ~/work/api ~/work/web ~/work/proto --read ~/work/docs
```

A confined session that starts in one of the three may change them all and read
the docs; one that starts elsewhere gets nothing of it. The same command with
other folders replaces them, `--remove` forgets the group.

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
it off, and stays off: only a setting left unset follows the default. See
[The scan and the watch](scan.md#the-judge).
