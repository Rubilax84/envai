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
| `allow-read` | none | extra folders readable while confined |
| `allow-edit` | none | extra folders readable and writable while confined |
| `allow-net` | any | sites its commands may reach while confined: `any`, `none`, or a list |
| `allow-mcp` | any | MCP servers it takes while confined: `any`, `none`, or a list |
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

`allow-edit` and `allow-read` are for every session of the profile. A group is
for the sessions in it:

```
envai group backend ~/work/api ~/work/web ~/work/proto --read ~/work/docs
```

A confined session that starts in one of the three may change them all and read
the docs; one that starts elsewhere gets nothing of it. The same command with
other folders replaces them, `--remove` forgets the group.
