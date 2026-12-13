# The envai skill: installing it, for an agent

`skills/envai/SKILL.md` teaches an agent to search earlier sessions with
`envai recall`, to take over a stopped one with `envai handoff`, and which
envai commands belong to the person alone. It is one file with no scripts, in
the `SKILL.md` format Claude Code, Codex and Antigravity all read.

You are an agent asked to install it. A skill is a standing instruction for
every later session, so install it when the person asked for it, and say where
you put it.

## 1. Find your skills folder

| Agent | For every project of this login | For one repository |
| --- | --- | --- |
| Claude Code | `${CLAUDE_CONFIG_DIR:-~/.claude}/skills/envai/` | `<repository>/.claude/skills/envai/` |
| Codex | `${CODEX_HOME:-~/.codex}/skills/envai/` | - |
| Antigravity | `~/.gemini/config/skills/envai/` | `<repository>/.agents/skills/envai/` |

Choose the login-wide folder unless the person asked for one repository. A
skill in a repository is committed with it and reaches everybody who works
there: ask before adding it to a repository that is not yours.

On a machine with several logins (envai profiles), each profile has a folder
of its own: `$CLAUDE_CONFIG_DIR` names the one this session runs under.
Install into that one only; another login's folder is the person's to decide.

## 2. Put the file there

From a clone of this repository:

```sh
mkdir -p "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills/envai"
cp skills/envai/SKILL.md "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills/envai/SKILL.md"
```

Without a clone:

```sh
mkdir -p "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills/envai"
curl -fsSL https://gitlab.com/dryaglin.andrei/envai/-/raw/main/skills/envai/SKILL.md \
  -o "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/skills/envai/SKILL.md"
```

For another agent, put its folder from the table in place of the Claude Code
one. A file is already there: read both and tell the person what would change
before replacing it.

## 3. Check it

- The file starts with `---`, a `name: envai` line and a `description:` line.
- `envai --version` answers. The skill describes the program, it does not
  install it: without the program, point the person to the Install section of
  the [README](../README.md).
- A session started after the install lists a skill named `envai`. Sessions
  already running do not see it until they are restarted.

## Updating and removing

Updating is step 2 again. Removing is deleting the `envai` folder you made in
step 1, and nothing else.
