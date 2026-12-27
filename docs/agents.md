# envai: Codex, Antigravity and the skill for agents

[Back to the README](../README.md)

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
its folder and how long it has run. envai asks `ps` and `lsof` which processes
hold a profile's files open. A window that holds one thread open is shown by
its title. Where Codex's background server holds the threads instead, as from
Codex 0.179 on, a window is shown by the thread begun in its folder, when it is
the only window and the only thread there and something was said in each thread
the server holds. Otherwise the dashboard shows the folder. `ps` and `lsof`
are given five seconds each; without an answer nobody is shown at work. The
dashboard asks every three seconds beside the screen, so keys are answered
while a slow `lsof` is waited for, and an answer asked for before an action
(a profile removed, a thing put back) is dropped and asked for again.

The list shows the five-hour share when Codex reports it. The card shows
each current window and how old the local report is. A dash means the share
is unknown. No request goes to Codex for these numbers.

Press `h` for up to 50 recent conversations and Enter to run `codex resume` in
the original folder under that profile; `/` finds one by its title or folder.
Titles come from the profile's session index, then the first user message near
the start of the rollout, then the folder and a short session ID. Until they
are found the dashboard says that it still looks for them.

envai starts the Codex you installed, and gives it codeglance (see
[Commands](commands.md#commands)); no more for now: versions,
`confine`, the base, `doctor`, the editors and groups are for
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

An agent does not know envai is there. [`skills/envai/SKILL.md`](../skills/envai/SKILL.md)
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
[`skills/README.md`](../skills/README.md) says where each agent keeps its skills.
