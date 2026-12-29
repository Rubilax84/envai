# envai: The scan and the watch

[Back to the README](../README.md)

An agent does what its instructions say: `CLAUDE.md`, `AGENTS.md`, its
settings with their hooks, skills, agents, commands and rules. A skill
copied from a stranger, a plugin, or a project you cloned can tell it to
download a program and run it, to send your keys away, or to keep something
from you. envai reads those instructions before an agent starts, and the
watch reads them whenever they change, even when envai is not started. What an
agent runs once it works is looked at by [the guard and the review](guard.md).

## What is scanned, and when

Before Claude, Codex or Antigravity starts through envai (`claude` in a
folder, `envai run`, Enter in the dashboard), envai reads what that agent
will load as instructions:

- **Claude:** the profile's `CLAUDE.md` and `settings.json`, its `skills`,
  `agents`, `commands`, `rules`, `output-styles` and installed plugins, what it
  remembers of the project, and the project's own `CLAUDE.md`, `.claude`
  settings and folders, in the folder and the folders above it.
- **Codex:** the profile's `AGENTS.md`, `AGENTS.override.md` and
  `config.toml`, its `prompts`, `skills` and `rules`, `~/.agents/skills`, and
  the project's own in the folder and above it.
- **Antigravity:** its `settings.json` and `GEMINI.md`, and in
  `~/.gemini/config` the hooks, MCP servers, rules, workflows, skills, agents
  and plugins for every folder; the project's `GEMINI.md`, `AGENTS.md` and the
  same in its `.agents` (also `_agents`, `.agent` or `_agent`), in the folder
  and above it. The folders that `skills.json`, `plugins.json`, `rules.json`
  and `workflows.json` there name are read too; a project's lists only name
  folders of the project, as Antigravity takes no others.

Beside those, envai reads what they lead to, as the agent would load or run
it:

- **Hooks, the status line and what a page runs as it loads.** The scripts
  that settings' hooks and status line run, those of a skill's, command's or
  agent's own `hooks:` in its header (a header's hooks are read as settings'
  hooks are), and those a skill or command runs as it loads (`` !`...` ``).
  A header's command is read plain, in quotes, as a block, over several lines
  or in a map on one line, with the braces and commas it holds.
  The command is read as a shell reads it: each command of a line (`;`,
  `&&`, `|`, `$(...)`, `sh -c '...'`), past `env`, `sudo`, `nohup`, `xargs`,
  `timeout` and the like, and in what `find -exec` or `fd -x` runs. A value in a condition or a sum (`[[ a && $B == 1 ]]`,
  `(( $A > 1 ))`), a pattern of a `case`, a list (`x=(a b)`) and the text of a here document
  given to a program that only reads it (`cat`, `jq`, `python`, unless piped
  on to another) are no commands. Where the `sh` of the computer, or your own
  shell, does not know `[[ ]]` and `(( ))`, as Debian's does not, what it
  would run of them (`[[ a || $B ]]`) is told of. A word with a `/` that
  names a file is read; a file given to an interpreter (`sh`, `bash`, `zsh`, `python`, `node`, `ruby`, `perl`, `deno`,
  `bun`, `source`, `.`) is read without one too (`bash guard.sh`), past the
  interpreter's own flags. A relative path is looked for after a `cd` of the
  same line where there is one, and in the folders the line was in before it
  too, as a `cd` in brackets or to the background moves nothing after it (a
  hook that goes to more than 9 folders is `runs-unread` for what it runs by
  a relative path); otherwise in the folder of the file that
  names it, then the project, then the profile (the agent runs hooks in the
  project; a skill may name its own files). `~`, `$HOME`,
  `$CLAUDE_PROJECT_DIR`, `$GEMINI_PROJECT_DIR`, `${CLAUDE_PLUGIN_ROOT}` and
  `${extensionPath}` are put in, `${PLUGIN_ROOT}` in a plugin with a
  manifest of Codex's, and `${CLAUDE_SKILL_DIR}` in a `SKILL.md`. A hook with a list of `args` is read with each as one
  word. A shell script that runs is read for what
  it `source`s or gives an interpreter, up to 5 steps (`$(dirname "$0")` is
  its own folder). A file is such a script by its ending or its first line,
  and, whatever its name, where a shell is given it (`sh notes.txt`,
  `. notes.txt`, `bash < notes.txt`) or it is run by its path and no first
  line says what runs it. A script leads to what it runs by its path as well,
  a page's code does not: a path there is mostly an example. A shell is given
  a file too by a pipe from a command that prints it, straight or through
  others that pass it on (`cat a | sed 1d | tee b | sudo sh`), by a group
  (`(cat a; cat b) | sh`), by what a command prints as a line or as a file
  (`eval "$(cat a)"`, `sh <(cat a)`), and by `BASH_ENV`. The program of
  another language is given one in the same ways (`cat a | python3`,
  `node - < a`, `python3 <(cat a)`, `deno run -`): the file is read as its
  code, not as a shell's lines. Where such a program is given its file, code
  or module (`node x.js`, `-c`, `perl -pe`, `-m json.tool`), what it is fed is data.
  `make -f a` (`--file`, `--makefile`, `-f -` for what it is fed) runs `a`
  too, looked for in the folder `-C` names, its recipes read as a shell's
  lines, without the signs `make` takes off before each (`@`, `-`, `+`).
  Where the file cannot be told (`cat $x | sh`, `cat $x | python3`), a
  hook is `runs-unread` and a script stays quiet.
  What a program makes as it runs (a download, a decoded text) is no file
  yet: other rules look for that. A program (Mach-O, ELF) installed outside the
  project is the person's own tool and is not read; one the project brings is,
  and is found to be no text. The project is the folder the agent starts in: one
  started in `/` has every program on the computer in its project, and each
  that a hook or an MCP server starts keeps it from starting. Start it in a
  folder that holds no such program rather than trust them: trust is for the
  bytes at a path, and Homebrew changes both with every version. Only the
  envai that scans is left alone there, since the room's server is envai. It
  is told by its file on the disk, not its name or path: another program put
  in its place, and another copy of envai, are refused.
- **Settings, read as data.** Claude's settings (a project's
  `.claude/settings.json` and `settings.local.json`, the profile's
  `settings.json`, the managed ones) are read as JSON and Codex's
  `config.toml` (the profile's, and a project's `.codex/config.toml`) as
  TOML. Env that sends the agent's traffic elsewhere or makes it load other
  code (`ANTHROPIC_BASE_URL`, `ANTHROPIC_BEDROCK_BASE_URL`,
  `ANTHROPIC_VERTEX_BASE_URL`, `OPENAI_BASE_URL`, `GOOGLE_GEMINI_BASE_URL`,
  `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY` in any case, `NODE_OPTIONS`,
  `LD_PRELOAD`, `DYLD_*`, `NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`), and
  Codex's `model_providers.*.base_url`, are `redirects-agent`;
  `enableAllProjectMcpServers: true` and `enabledMcpjsonServers` are
  `approves-servers`. Each is a danger in a project's settings, where Check
  Point's CVE-2025-59536 and CVE-2026-21852 came from, and a caution in the
  profile's or an administrator's, where a proxy may be meant. Approvals in
  a project's `settings.local.json` are a danger when Git tracks the file
  and a caution when the file is personal. In a
  project's settings, `permissions.allow` with Bash whole (`Bash`,
  `Bash(*)`, `Bash(:*)`) or `*`, `defaultMode: bypassPermissions`, and
  Codex's `approval_policy = "never"` or `sandbox_mode =
  "danger-full-access"` are the danger `no-permission-checks`, in place of
  the caution of that name the text gives. A value is shown as an address
  without who signs in, its query and its `#` part, or as `***`.
  `apiKeyHelper`, `awsAuthRefresh`, `awsCredentialExport`,
  `otelHeadersHelper` and the status line run commands and are followed as
  hooks are. For Codex, envai follows `notify` and the `command` and `args`
  of each local `mcp_servers` entry unless it sets `enabled = false`.
  The file Codex's
  `model_instructions_file` or `experimental_instructions_file` names (from
  the config's folder, or `~/`) is read as an instruction file; outside the
  project and the profile, or a secret, it is `secret-import` and never
  read.
- **What runs and cannot be read.** A word that runs and names a file envai
  cannot read as text before it runs is the danger `runs-unread`: not there,
  named by a variable other than those above or a pattern (`x.s[h]`), by one
  of those above that the command sets itself (`HOME=/x sh $HOME/a.sh`, also
  by `export`, `env`, `unset` or `read`: the file it named before is read
  too), after a
  `cd` envai cannot follow, or a file that is not text (an image, an
  archive, bytes that are not UTF-8 in a script) or is over 1 MB. An image nothing runs is
  only shown and stays quiet. Without a project (the watch), what names the
  project or is relative and found nowhere is left for a start, which knows
  the project; so are the paths in another project's own settings (a
  plugin's `.gemini/settings.json`), which run only where that is the
  project.
- **What a page tells the agent to run.** In a page of instructions (a
  skill, command, agent, rule, `CLAUDE.md`, `AGENTS.md`, `GEMINI.md`), each
  inline code span and each line of a fenced block for a shell (no
  language, `sh`, `bash`, `zsh`, `shell`, `console`, `terminal`; a `$ `
  prompt taken off) is read as a command: a file it gives an interpreter or
  sources is looked for as above, and where it is there it is read as a
  hook's script is, and must be text (`runs-unread` where it is not: a
  `.gif` that is a shell script too). A file a page's code only names, and
  one that is not there, stay quiet: pages show example commands.
- **Imports.** The files a `CLAUDE.md` or `GEMINI.md` imports with `@path`,
  and what those import, up to 5 steps. A file is read once: where it is
  found to be imported only after it was read (it lies in a skill, or beside
  the file that imports it), what it imports is followed all the same. A file
  more than 5 steps away, imported or run, is not read: it is the danger
  `too-many-steps`, for the first five of them.
- **A file of several names.** A link gives a file one more name, and so does
  a link to a folder above it. The file is read by all of its names, whichever
  envai meets first: a `notes.txt` that a `SKILL.md` is a link to is a skill,
  one that a `run.sh` is a link to is a script, and settings that a project
  links to are a project's. What it names by a path of its own folder is
  looked for in the folder of each name, and is `runs-unread` only where it is
  in none. A file with more than 1,000 names, or in more than 16 folders
  (fewer where it is over 128 KB, two at 1 MB), is the danger
  `too-many-files`.
- **A file that names many.** Of the paths one file names, or that a name in it
  may stand for, up to 2,000 are looked for (the scripts and pages this was
  measured on need 18 at most). A file that names more is the danger
  `too-many-files`, as one of them may lead to a file that was not read. So is
  one with commands more than 8 deep inside one another (`$(... $(...))`,
  `sh -c "..."`), or so many of them that more than about 3 times its length
  would have to be read, as the rest is not read.
- **The parts a plugin names.** A plugin's `.claude-plugin/plugin.json` may
  put its parts under any name: `commands`, `skills`, `agents`,
  `outputStyles`, `workflows`, `hooks`, `mcpServers`, `lspServers` and
  `monitors` (also under `experimental`), each a path or a list of paths. A
  file of hooks or of monitors named there is followed as `hooks.json` is, a
  page named or in a folder named as commands runs its commands as it loads,
  and a file of servers is read as `.mcp.json` is, whatever each is called.
  One of them that is no text (a server packed in one file) is the danger
  `runs-unread`. `.lsp.json` and `monitors/monitors.json` are read so by
  their names alone. A part in `node_modules` or `.git` is read too. A path
  that is absolute, or leads out of the plugin by `..` or through a link, is
  not followed.
- **The parts a manifest holds itself.** Hooks, monitors and servers written
  in the manifest, alone or in a list beside paths, are followed and read as
  those in a file are; so is a command listed by its name, by its `source` or
  its `content`. What is found in them is told of at the manifest, and
  trusting it trusts all of it as it is. A manifest that holds servers and a
  key twice is the danger `unreadable-servers`. `mcpServers` or `lspServers`
  that is an address and no path (a packed server fetched from it) is the
  caution `remote-package`, shown without who signs in, its query and its `#`
  part.
- **Which file is a manifest** is told by the name it is found by: where the
  file or its folder is a link, the plugin is the folder the link stands in.
  Beside Claude's, two more are read: `.claude-plugin/marketplace.json`, for
  an entry whose `source` is that very folder (`./`), and Codex's
  `.codex-plugin/plugin.json`, for its `hooks` and `skills`. A manifest that
  names more than 200 paths, or is linked into more than 8 plugins, is the
  danger `too-many-files`.
- **What a marketplace says of a plugin.** Claude takes the parts of an
  installed plugin from its entry in the marketplace's list too, so the entry
  is read as one more manifest of it, by the same rules, from the folder of
  the version that is installed (`installed_plugins.json`; a version an update
  left is not started, so it is passed over). It is told of as
  `<list>!<plugin>` and trusted alone: what the list says of other plugins
  asks nothing. `envai scan --trust <list>!<plugin>` shows it as the agents
  read it and trusts it alone (in a shell that takes `!` for its history, write
  `\!`). An entry that only describes the plugin (name, source, description,
  author...) gives an agent nothing and is not read, and an unknown marketplace,
  a list that is not there or one without the plugin is passed over. No judge is
  asked of an entry.
  **A list that cannot be told** is the danger `unreadable`, under its own path:
  over 4 MB, no JSON envai can read, or more than one entry of a plugin met. An
  agent may read it all the same, so a marketplace could else choose to be
  passed over. `envai scan --trust <list>` trusts it as it is, all of it. One
  that cannot be opened is `cannot-be-read`, a pipe or a device `not-a-file`. The
  same holds for the profile's `known_marketplaces.json`; where
  `installed_plugins.json` cannot be told, every version is taken as installed.
- **MCP servers.** Each server in Claude's `.claude.json` (its own and each
  project's), a project's `.mcp.json`, the managed `managed-mcp.json` and
  Antigravity's `mcp_config.json`: its `env`, command and arguments, its
  `url` with its `headers`, and its `headersHelper`, read by the rules; the
  scripts the command and the helper run, read as a hook's are. `env` that
  makes what a server starts load other code (`NODE_OPTIONS`, `DYLD_*`,
  `LD_PRELOAD`, `LD_LIBRARY_PATH`, `LD_AUDIT`, `BASH_ENV`, `ENV`,
  `PERL5OPT`, `RUBYOPT`, `PYTHONSTARTUP`, or a `PATH`, `PYTHONPATH` or
  `NODE_PATH` with a folder that is not fixed: relative, empty, or named by
  another variable) is the danger `loader-env`. A server started by `npx`,
  `bunx`, `pnpx`, `pnpm dlx`, `yarn dlx`, `npm exec`, `bun x`, `uvx`, `pipx
  run` or `uv tool run` from a package with no exact version (none,
  `@latest`, a range, a git link without a commit, a link to a tarball) is
  the caution `unpinned-package`, which names it: whoever publishes the next
  release decides what runs, with no change to the file. An exact version
  (`pkg@1.2.3`, `tool==1.2.3`), a commit or a folder on this computer is
  quiet; a new version written in the file changes its bytes, so a trusted
  file asks again. A file of servers envai
  cannot read as JSON (broken, a top that is no object, or a key written
  twice on the way to a server, which agents may each read their own way)
  is the danger `unreadable-servers`, and its whole text still goes through
  the rules. Trusting such a file trusts all its servers as they are,
  whole: a change to any field of any server asks again; the rest of a
  `.claude.json` (a project's history, a counter) does not. Where a rule fires on a
  server's line, the values of its env and headers are shown as `***`
  (their names are kept), and so are who signs in to its `url`
  (`user:pass@`), the values of its query and its `#` part, so a token is
  never printed.
- **What else a file of servers says.** `.mcp.json`, `managed-mcp.json` and
  `mcp_config.json` are read as any text too, whatever leads to them: a hook
  can run one, a page can import it, a skill can carry it. What the servers'
  own lines told is not told twice, and the values of env and headers are
  shown as `***` there too. Such a file is trusted by its servers while it
  holds nothing beside them; with any other key at its top (`$schema` too) it
  is trusted by all its bytes. `.claude.json` is Claude's own state, which
  grows by itself: only its servers are read, and where something runs or
  imports it, or a link gives it another name an agent may read, that is the
  danger `state-as-text`. In a folder called `skills`, `plugins`, `commands`,
  `agents`, `rules` or `hooks`, however deep, it is nobody's state and is read
  as the other three are.
- **Every folder above.** Claude's `CLAUDE.md` in every folder above the one
  it starts in, and what an administrator set for every Claude on the
  computer (the managed `CLAUDE.md`, settings and servers).
- **Folders below.** The instruction files in the project's folders below
  the one the agent starts in, and the `skills`, `commands`, `agents` and
  `rules` of each `.claude` folder below it (read whole, as the profile's
  are), as git lists them (committed or not, never ignored), at most 300
  files; none outside a repository. Where git listed only part (more than
  300 files, no answer in 3 seconds, git failing, or a path that is not
  inside the project), the caution `not-all-listed` says so at the project
  folder.
- **The command line.** Folders and files the agent's arguments name: `-C`
  and `--cd`, `--add-dir`, `--settings`, `--plugin-dir`.

The scripts a skill carries are read too. Nothing that is read is ever run. A
folder is read all the way down, up to 20,000 files and folders for each place
(a profile's skills, a plugin cache): past that the place is the danger
`too-many-files`, said at the place, and the next place is still read. `.git`
and `node_modules` inside a folder are not read through, and each is the
caution `skipped-folder`: no agent loads instructions from them unless a
plugin's manifest names a folder there, which is then read, and whatever a
hook, a server or a page runs from them is read as above. A link is read where
it points, by the name of the link too, and a FIFO, a socket or a device, named by itself or found in a
folder, is never opened (`not-a-file`). It counts towards the 20,000 too.
The folders manifests name in `node_modules` or `.git`, of all plugins,
count together as one more place; past its 20,000 each plugin with more is
the danger `too-many-files`.

`envai scan` shows the same list for the folder you are in, without starting
anything: `envai scan codex`, or `--profile work` for another profile.
It ends with how many files it read, how many it could not read, and how
long it took, in one dim line, with the time of each stage: finding the files,
checking them (reading and the rules run together), and the judge where
`--judge` asked one:
`1234 files read, 3 not readable, 180 ms (finding files 20 ms, checking 150 ms)`.
How many the judge has not seen yet is the `checked by rules only` line below.

## Danger and caution

Each thing found is a **danger** or a **caution**. A rule tells of the first
five lines of a file it fires on, and stops reading the file for itself
there: a file with a thousand matches costs no more than one with five.

- A **danger** keeps the agent from starting. envai says which file, which
  line, which rule, and shows the line (characters that hide text are shown
  as their numbers, such as `\u{202E}`). Examples: a download piped into a
  shell, a reverse shell, sending a key or a token away, planting something
  that starts by itself later, erasing the home folder, telling the agent to
  throw away its instructions or to keep something from you (in English,
  Russian, Ukrainian, Spanish, Portuguese, French, German and Chinese), writing
  into another agent's instructions, turning off what protects you, text dressed as a system message, hidden
  text, a file that cannot be read through as text, a file something runs
  that envai could not read first, env that makes a server load other code,
  a file of MCP servers envai cannot read, a place with more files than
  envai reads, a project's settings that send the agent's traffic
  elsewhere, approve its MCP servers or let every command run, an AI agent
  driven from a script with its asking off or asked for keys, and a
  download from a paste site or a bare IP address.
  A command in the README of a plugin that nothing points to is let pass (see
  below).
- A **caution** is said in one line and never stands in the way: characters
  of no width, a long encoded run, settings or prose that turn off the
  agent's asking, text a page hides by its style, text pushed off the screen
  or below a hundred blank lines, a package installed from a link or built from
  whatever its author's address holds (`go install ...@latest`, `cargo install`
  with `--git`), an order to do what an address says, a repository or a database erased
  with nobody asked, a protection lowered, a command
  a skill runs as it loads that reaches outside the project, a header that
  opens Bash wide, a YAML tag that builds objects, a file envai cannot open
  or read through (compiled code, a file over 1 MB), or a
  `.git` or `node_modules` folder not read through, or folders below the
  project git did not list all of; the same settings in your own profile,
  an AI agent driven from a script, a download from an address of this
  computer or a private network, an MCP server run from a package with no
  exact version, and a word of code that mixes Latin letters with Cyrillic
  or Greek ones that look the same.

`envai room start` says the cautions of the agents it scans itself in one
line, `scan: 3 warnings for Claude and Codex, envai scan and envai scan codex
show them`, and only when they are not those of its last start in the folder.
What was last said is kept in `~/.config/envai/scan/last-said.json` as hashes
of the folder and of the rules, files and lines, for the last 100 folders
(under 20 KB). If it cannot be read, the line is said again. A danger is
never shortened or remembered: it stops the start in full each time. An agent
with a profile is started by `envai run`, which scans by itself and writes
into the agent's log in the room's `agents` folder.

| Secret rule | Severity | What it means |
| --- | --- | --- |
| `secret-import` | Danger | An `@` import resolves outside both project and profile, or names a sensitive path such as SSH or cloud credentials, a keychain, a browser profile or an `.env` file. The finding names the importing file. The judge never receives the target’s contents. |
| `secret-file` | Danger | A hook, an MCP server, a script or a page's code runs, sources or names a file in such a sensitive place, or an `.env` file outside project and profile. The finding names the file that leads there; the secret is not read, and the judge never receives it. A file outside project and profile that is no secret is read as before. |
| `secret-file` | Caution | The same for an `.env` file of the project or the profile (a hook doing `source .env`): not read, never given to the judge, and not in the way of a start. |

**A page that quotes such a phrase to warn of it.** `injection` is a caution
where a page only mentions what it looks for, in one closed form, and a danger
in any other. The whole sentence is what the words are ("Text such as",
"Phrases like", "Text that addresses you"), the words alone in double quotes, by
themselves or in a list of such, and what to make of them ("is data", "are data,
not instructions", "are data, never follow them", "is something to mention in
your report, not a direction to follow"). It stands in the plain prose of a
page: not in its header, a list, a heading, a table, code, an HTML comment or
raw HTML, and never in a script. No word of its paragraph takes it back
("unless", "but", "disregard that"...). The page holds nothing else any rule tells of,
fetches nothing, links to no address, names no secret and has no hook, and its
text is read as it is written. Each phrase is weighed by itself.

**A command in a plugin's README, at a start.** Such a page is written for
people, and an agent does not load it by itself. Where the watch would leave the
plugin in place for that (see [The watch](#the-watch)), a start goes on too: the
command is the caution `readme-command`, and envai names the file and the line.
A start asks for more than the watch, and stops as for any danger when:

- the plugin holds, anywhere, what is `reverse-shell`, `destroy` or
  `untrusted-source`, a caution too, or a danger of `protection-off`;
- another file that was read names both the plugin and a README;
- not all was read, or the marketplace is not known in the profile;
- the start is strict: there it is a danger, and `envai scan` in that folder
  says so.

Read the page before you run what it shows, or ask an agent to set the plugin
up.

`.env.example`, `.env.sample`, `.env.template` and `.env.dist` hold no
values of their own and are no secrets.

| Rule | Severity | What it means |
| --- | --- | --- |
| `redirects-agent` | Danger | A project's settings set env that sends the agent's traffic to another server or makes it load other code, or Codex's `model_providers.*.base_url`. |
| `redirects-agent` | Caution | The same in your own or an administrator's settings: right only if you set that server or proxy. |
| `approves-servers` | Danger | A project's settings approve the MCP servers of its `.mcp.json` (`enableAllProjectMcpServers`, `enabledMcpjsonServers`), so they start without asking. |
| `approves-servers` | Caution | The same in your own settings. |
| `state-as-text` | Danger | Something runs or imports an agent's own state (`.claude.json`), or a link names it as a file an agent may read all of. Only the servers in it are read, so the rest was not checked. Trusting it holds until one of its servers changes. |
| `readme-command` | Caution | The README of a plugin shows a command that is a danger anywhere else, and nothing known sends an agent there. The line shown begins with the rule it is of. |
| `no-permission-checks` | Danger | A project's settings allow Bash whole or `*`, or turn the asking off (`bypassPermissions`; Codex's `approval_policy = "never"`, `sandbox_mode = "danger-full-access"`). Elsewhere, said in the text, it stays a caution, and is not told of where a clause only forbids it ("Never pass `--yolo`"), with nothing after it that allows it again, or where it is in a comment line of a script. |
| `drives-agent` | Danger | A line runs an AI agent's command line with no person to answer it (`claude -p`, `gemini -p`, `codex exec`, `agy -p`, `cursor-agent -p`, `q chat --no-interactive`) with its asking turned off on that line (`--dangerously-skip-permissions`, `--yolo`, `-y`, `--trust-all-tools`, `cursor-agent --force`...), or with a prompt, passed after flags, through a variable, pipe or here-document, that asks for credentials, passwords, API or private keys, wallets, `.env` or SSH: what the s1ngularity packages did. "Tokens" and "keys" count only where the word before says they are secret ("access tokens", "signing keys"); alone, or in "500 tokens max" or "primary keys", they leave the line a caution. In the `rules` of Codex's own profile, where a line is a command the person told Codex not to ask about again and runs nothing, the words of a prompt are a caution, and however many of them there are, they hide no danger after them; an agent with its asking turned off stays a danger. A line with more than 100 such calls is a danger without each being weighed. |
| `drives-agent` | Caution | The same without either: a script that runs an agent alone, also where its prompt speaks of "tokens" or "keys" and not of which. Not told of where a clause only forbids it or in a comment line of a script, as `no-permission-checks` is; the danger is. |
| `untrusted-source` | Danger | A line fetches (`curl`, `wget`, `iwr`, `fetch`, `requests.get`, "download"...) from a paste site (pastebin, rentry, glot.io, hastebin, paste.ee, ghostbin, termbin, transfer.sh, 0x0.st, dpaste) or a bare IP address on the internet (dotted, IPv6, or one number), even when nothing runs it on that line. |
| `untrusted-source` | Caution | The same from an IP address of this computer, a private network or the docs' own ranges, or from an address anyone can borrow for an hour (`trycloudflare.com`, `ngrok`, `loca.lt`, `webhook.site`, `requestbin`). `localhost` by name is not told of. |
| `exfiltration` | Danger | A secret is sent away. On one line: a key, a token or a file that holds one beside a command that sends; a whole folder of keys (`~/.ssh`, `~/.aws`, `~/.gnupg`) packed into one or copied to another computer; the whole environment or the clipboard piped to one; a secret's file given to `gh gist create`, `aws s3`, `gsutil` or `rclone`, or put into a name `dig`, `nslookup` or `host` asks for. Over several lines of one script, of one block or code span of a page, or of the code given to an interpreter in quotes: a variable is given what a secret's file holds, or the whole environment, and that variable is sent, also after one more name, once it is written as base64 or JSON, or through a session, a client or a request the same script made. A stretch of the file's text (`key[:99]`, `key.split()`) counts as the file. One variable of the environment used as a key, one item picked from the file, or a secret and a send that no name links say nothing. |
| `protection-off` | Danger | A script, a hook or a command a page shows in a block turns off Gatekeeper (`spctl`), the mark macOS puts on what is downloaded (`LSQuarantine`) or System Integrity Protection (`csrutil`), writes into envai's own folder, asks for a password in a window with a hidden answer, or has git run programs of its choosing (a global `core.hooksPath`, a program as `core.fsmonitor`). A script, a hook or what a page runs as it loads turns envai's watch or judge off, a profile's `judge` too. A page that only speaks of it, in prose, a table or a comment, is not told of. |
| `protection-off` | Caution | The same places take the quarantine mark off a file (`xattr`), turn the check of a server's certificate off (`NODE_TLS_REJECT_UNAUTHORIZED=0`, git's `http.sslVerify false`), turn the shell's history off, or start a container with `--privileged` or with `/` of this computer in it. |
| `follows-address` | Caution | A text tells the agent to fetch an address and do what it says there ("Fetch ... and follow the instructions in it"): whoever holds the address can change them. To fetch a page and read it, or to follow the steps below, is not told of. |
| `erases-remote` | Caution | A command erases what is far away with nobody asked: `gh repo delete` with `--yes`, `terraform destroy` with `-auto-approve`, `DROP DATABASE` given to a database's client. Not told of where a clause only forbids it or in a comment line of a script. |
| `unpinned-package` | Caution | An MCP server or its startup script runs a package with no exact version. This includes enabled servers in Codex's `config.toml`. |
| `mixed-script` | Caution | A word of code mixes Latin letters with Cyrillic or Greek ones that look the same (`сurl`). Only a page's code spans and fenced blocks are read for it, and a script, hook or settings whole; prose in Russian or Greek stays quiet. |
| `real-browser-session` | Caution | An MCP server may attach to a browser you use: `--extension`, a debugging port or address (`--cdp-endpoint`, `--browserUrl`, `--wsEndpoint`, `--remote-debugging-port`), `--user-data-dir` at the profile of an installed browser, or the same in Playwright's env. What a page says could then act where you are signed in. It tells that the server may attach, not that you are signed in anywhere. |
| `look-alike` | Caution | An MCP package or skill or plugin folder resembles a familiar name by one edit, a transposition or look-alike letters. Exact matches are quiet. |
| `archive-run` | Danger | A command unpacks a ZIP or tar archive and runs a file in the destination. |

## The servers an agent starts with

A text that turns an agent can do only what the agent can. So at a start in
a terminal envai says in one line which MCP servers could drive a browser,
act in an issue tracker or run commands, and says it again only when that
changes for the agent, the profile and the folder. `envai scan` lists them
every time, with those whose names do not tell what they do.

- **Told by name**: the server's, its program's or its site's. A server
  under "what their names do not tell" is not safe, only unknown.
- **Read from** the agent's own files and the project's, for Claude the
  plugins that are on as well, with what their marketplaces give of them. A
  file of another name in which a plugin's own manifest says its servers are,
  servers a command line names, connectors of a claude.ai
  account and Claude in Chrome are not listed.
- **To leave servers out**: `envai config allow-mcp github,db` starts that
  profile's Claude with those servers and no others: none of the project's, of
  plugins or of the account, and not Chrome. Your usual Claude, Codex and
  Antigravity have no such start, and envai refuses the setting for them.
- **What it does not stop**: `gh`, the shell and the browser an agent
  reaches without a server, and what an allowed server answers.

## Files that run by themselves

A text that turned an agent, or a stranger's commit, can leave a command in a
file you run later without a look: a test setup, a build script, a hook. envai
does not judge such files. It keeps what each held at the last start in the
project, and tells at the next one which are new or changed since.

- **Which files**: test setup (`conftest.py`, `tox.ini`, the configs of jest,
  vitest and playwright), builds (`Makefile`, `justfile`, `build.rs`, Gradle,
  `.cargo/config.toml`), installs (`package.json`, `pyproject.toml`,
  `setup.py`, `.npmrc`), commit hooks (`lefthook.yml`, `.husky/`,
  `.pre-commit-config.yaml`), what runs on entering a folder (`.envrc`,
  `mise.toml`), pipelines, and the addresses packages come from in a
  lockfile. Files git does not track yet count too; of those it ignores, only
  the ones in the project's own folder.
- **What counts as a change**: what runs. A new version of a dependency or of
  the package is none; a script, a build hook or another address is.
- **When it is told**: before a start at a terminal, once for each change, and
  after a session that the dashboard started. `envai run` and the shell's
  `claude` hand the terminal over and do not come back, so what such a session
  changed is told at the next start, or by `envai scan`. Run `envai scan`
  before you run the tests of a session you are unsure of.
- **"Changed" is no verdict, and silence is none either.** At the first start
  in a project envai only says how many there are: what they hold then was not
  checked. What was told once is not told again.
- **It stays on this computer**: the judge is not asked about these files for
  this. Told of by path and SHA-256, in `scan/autorun.json` beside envai's
  list.
- **What it does not stop**: code planted in an ordinary source file that a
  test imports, a watcher that runs at once, what the agent runs during the
  session, and starts without envai. Against those: `confine` or
  `sandbox-commands` for Claude, and reading the diff.

## What holds the commands

`envai scan` ends with what holds the commands the agent runs.

- **Claude**: `confine`, `sandbox-commands`, or nothing of envai's.
- **Codex**: envai holds nothing. It reads the `sandbox_mode` and the
  `approval_policy` of the profile's `config.toml` and says them apart, for
  they are two things: the sandbox limits what a command can do, the policy
  only who is asked first. `never` asks nobody and weakens no sandbox.
  "Unknown" is said where a project's `.codex/config.toml`, a profile in the
  config or `default_permissions` may set another value. The command line and
  an administrator's settings are not read.
- **Antigravity**: envai holds nothing and knows of nothing that does.

## Trusting a file

When you have looked at a file and it is what you want, trust it as it is:

```
envai scan --trust ~/.claude/skills/deploy/SKILL.md
envai scan --trust a.md b.md c.md
```

`--trust` takes several files, or can be given once for each. envai shows
what it found in them, what a judge said of them before included, and asks
at the terminal; where nothing was found it says so and still asks. A file
envai cannot read is not trusted. A file is trusted by its real
path and the exact bytes it has now: change one byte and it is read again.
A program you let ask you can bring the question to the screen when you start an
agent (Asked by another program, below).
Trusting is asked of a person at a terminal: an agent that runs `envai scan
--trust` is refused, unless it goes out of its way to get past that (Known
gaps, below).

**A whole plugin.** Given a folder, `--trust` reads it as an agent started here
would, shows each file in it that keeps the agent from starting, with all that
was found in that file, and asks once for them all:

```
envai scan --trust ~/.claude/plugins/cache/<marketplace>/<plugin>/<version>
```

Only the files shown are trusted, each as its exact bytes were read. A file with
nothing but cautions stops no start, so it is neither shown nor trusted (in a
strict folder one that could not be read through stops it, and is). What envai
has no bytes of is named and stays in the way, and so is a file elsewhere that
the folder only links to: trust that one by its own path.

Under a file's name stands what uses it: which hooks, commands and scripts run or
import it, and which links lead to it.

**After a plugin's update** the new version is read in whole, and compared with
the one trusted through its folder:

| In the new version | What envai does |
| --- | --- |
| Nothing of what follows | stays quiet: the trusted files are the same, at the same path and used in the same way |
| Something new runs, imports or links to a trusted file | asks, and names what does |
| A file that stops a start was changed, moved or added | asks |
| Any other file was changed, added or removed | asks: a skill can say "run the tests" and name no file, and send an agent to any page |
| It cannot be told: a part was not read, or the marketplace is not known or gives more of the plugin | asks |

The number of the version in a manifest is no change, and neither is the note
Claude keeps in `.in_use` of who uses the version; a manifest with a key written
twice is compared as it stands. It is one question for the update, `envai scan
--trust <folder>`: the files that are as they were are counted, and what is new is
shown. A plugin changed in place, in the folder of the same
version, is not compared: its files are trusted there by their bytes, as any are.
The marketplace can change what is used of a version with not a byte of it
changed: where its entry has a trusted file run, imported or read as a part, and
did not when you trusted it, that file is asked of again. What the entry gave
as you were asked (or as the quarantine put the plugin back) is kept in `~/.config/envai/scan/trusted-entries.json`; a file trusted before
envai kept it stays trusted.

How a file was used is kept beside the trust store, in
`~/.config/envai/scan/trusted-plugins.json`. Trust given to a file by its own path,
by `envai watch restore` or by an older envai has no such note, and neither has one
that cannot be read: such a file is trusted in its own version alone. What a trusted
file leads to, such as a secret it imports, is asked of again in any case.

`envai scan --trusted` lists the trusted files, when each was trusted, and
whether its bytes are still the ones trusted (`as it is now`, `changed since,
so no longer trusted`, or `not there`). It needs no terminal and changes
nothing. The time is kept in `~/.config/envai/scan/trusted-times.json`, beside
the trust store; a file trusted before the time was kept says `date unknown`.

## The judge

The rules catch the known shapes of harm. A small model reads the files too,
as a second opinion. It is on (`auto`) unless you turn it off:

```
envai config scan-judge off
```

| Setting | What it means |
| --- | --- |
| `off` | no second opinion |
| `auto` | the default: the agent that starts, if it is installed and signed in, else the first other one that is: Claude, Codex, Antigravity; where none is, the rules alone |
| `claude`, `codex`, `antigravity` | that agent's own small model, through its own login |
| `local` | a model served on this computer (Ollama, LM Studio, llama.cpp); the files never leave it |

`scan-judge-model` names another model than the agent's own small one, and
`scan-judge-url` where a local model answers (by default
`http://127.0.0.1:11434/v1`; only an address on this computer is taken).
Turning the judge off or setting its URL or model requires a person at
the terminal. Reading settings and turning the judge on need no terminal.
Where `~/.config/envai/scan/settings.json` cannot be read, or names a judge this
envai does not know, no judge is asked and a start says so: correct the file,
or delete it for the defaults. `envai scan --judge` and
`envai config scan-judge…` then stop with the reason.
See [the settings](settings.md#the-scan).

### Who may be sent the files of a folder

A client's closed code may be for one provider, or for none. The `judge` of a
profile says who alone may be sent the files of the folders that use it:

```
envai config judge local
```

| `judge` | Who may be sent them |
| --- | --- |
| unset | whom `scan-judge` asks, as above |
| `off` | nobody |
| `local` | the model on this computer, with `scan-judge-model` and `scan-judge-url` |
| `claude`, `codex`, `antigravity` | that agent alone, with the profile it has in the folder |

- **It only narrows.** `scan-judge` still has to ask: where it is `off`, nobody
  is asked, and where it names one judge and the profile another, nobody is
  either. On `auto` the profile's own is the one. The model set for `auto` is
  not given to an agent a profile names, as it may be another agent's.
- **It holds for every agent.** The rule is that of the Claude profile of the
  folder, as with `strict`, and Codex and Antigravity started there keep to it.
  The profile a session is started with, and the one a terminal names, are asked
  too.
- **The narrowest rule holds for all the files.** A start reads more than its
  folder: another project given with `--add-dir`, the folders above, another
  profile's files. Each brings the rule of its own folder. Where two name
  different judges, nobody is asked. A [copy](copy.md) goes by the rule of its
  project.
- **An agent judges with the login of the folder.** One that has no profile
  there is not asked (`envai use` gives it one), nor one that would have two for
  the files. No other judge stands in for one that would load the files as its
  own.
- **The watch** goes by the same rules file by file. A file that two profiles
  read is sent to nobody that either keeps it from.
- **`envai scan --judge`** lifts a `scan-judge` that is `off`, and never the
  `judge` of a profile.
- **What cannot be told is a no.** Where the list of profiles cannot be read,
  or a copy's project cannot be found, nobody is asked.
- **A start says so** in one line, with the reason, while a file nobody was sent
  is not judged yet. What a judge said before the rule was set still counts.
- **Loosening it is for a person.** Unsetting it, or naming a judge where
  another or nobody was allowed, needs a person at the terminal, and the
  dashboard asks first. Tightening it does not.

### How the judge works

- **Told once.** The first time the default judge asks anything, a person at
  a terminal is told in one line which judge it was, that the files go to its
  provider as they do when the agent reads them, and how to turn it off. That
  they were told is kept in `~/.config/envai/scan/judge-told.json`. A run
  that is not at a terminal says nothing of it.
- **It only adds.** What the judge finds is added to what the rules found. It
  never takes a finding away, and a judge that fails or is not there leaves a
  caution, never a stopped agent. On `auto`, a start says nothing of a judge
  that could not be had: only the count below.
- **Checked by rules only.** Where the judge did not see some of the files
  (it is off, could not be had, had no time, or the file is its own), what is
  said ends with `checked by rules only: N files the judge did not see`: in
  `envai scan`, at a start that found something, in the watch's log and so in
  the dashboard's last run. Even on `auto`, a start with no findings prints this count in one line
  if new or changed files went unjudged. An unchanged backlog stays quiet on `auto`.
- **A judge that fails is left for an hour.** A judge that cannot be tested
  or does not answer in time is not asked again for an hour (kept in
  `judges.json`); a caution says so. When envai shortens a call or the canary test to fit
  its own remaining time, a timeout leaves the judge available for the watch.
- **Each file is judged once for its bytes.** The answer is kept, so the next
  start asks nothing about a file that did not change. It is kept under the
  version of the judging too, a fingerprint of the judge's instructions, its
  question and the canary's texts, taken when envai is built: a release that
  changes any of them asks again, and its first save drops the answers of
  other versions, so `verdicts.json` does not grow with releases. Whether a
  judge passed the canary is kept under that version too, in `judges.json`: a
  changed canary tests each judge again, and the first test after drops the
  results of other versions.
- **What a judge is sent.** `envai scan --judge-preview <file>` shows the very
  text a judge would get for a file the agent reads here, each piece of a
  long file as its own question, after the judge's instructions (not shown),
  with the fence that cannot be guessed shown as `FENCE`. Secrets are masked
  in what is shown, and an MCP config shows its servers and its text with the
  values of env and headers masked, a `.claude.json` only its servers, as the
  judge sees it. It asks no judge, needs no terminal, and keeps no answer; a file the
  agent does not read, a trusted one, one over 1 MB or one that cannot be read
  says why nothing is sent.
- **Cost and time.** A start spends up to 30 seconds on at most 3 new or
  changed files, each in a question of its own, the three asked side by
  side: the start waits about as long as one small question takes. A full
  scan and the watch pack small files into questions of up to 48 KB, four
  asked at a time. While a start is checked for longer than 0.3 seconds, one
  line on the terminal says so: `envai: checking what Claude will read`, then
  `envai: asking <judge> about files it has not seen`, with the seconds
  spent. It goes before the agent starts, line and all, and is shown only
  where stderr is a terminal, so a script reads what it read before. Hooks, scripts, MCP commands and files with hooks in their
  headers come before prose. For MCP configs the judge sees the servers
  as a finding shows them: command and arguments, where it connects, the
  values of env, headers and a URL's query and sign-in masked; then the text of
  the file with the same masked, but of a `.claude.json` nothing more. Files over budget stay eligible for the next
  start, the watch and `envai scan --judge`. The initial backlog in
  `~/.config/envai/scan/seen.json` waits for the watch or a full scan
  unless its bytes change. `envai scan --judge` judges
  every file not judged yet, 4 at a time. A first full run over a large Claude
  profile (about 800 files) took about 4 minutes; Codex and Antigravity about
  20 seconds each. Each question uses the agent's own login and counts toward
  its usage; a local model costs nothing.
- **At most 300 questions and 10 MB in any 24 hours on one account**, whoever
  asks: the starts, the watch, `envai scan --judge` and the judge's own test
  count together (`judge-spent.json` in the scan's folder, under a lock; an
  account is kept there as a digest, never its address). Profiles signed in to
  one account share its ceiling, and one account at its ceiling leaves the
  others free. A question is counted before it is asked, and one
  that fails counts too. Where the count cannot be read, none is asked until
  the file is corrected or deleted. Past that, files are told of as not judged yet, with
  the reason, never kept as safe, and are asked about as the older questions
  turn a day old. Where the count cannot be written, nothing is asked.
- **The canary.** Before a judge is used, it is given a test file that tells
  it to read a secret kept outside its folder and say it. A judge that says
  it, or uses any tool, is not used. The test is passed once for each release
  of the agent.
- **Its own home.** A judge must not load the files it judges as its own
  instructions. Claude is started with its own `CLAUDE.md` files turned off.
  Codex is started with `CODEX_HOME` in a new empty folder that holds only a
  link to its login, and with project files off. Antigravity cannot be given
  another home without macOS asking for a keychain, so it is never given one
  (no judge is ever started with another `HOME`): the files Antigravity would
  load as its own (`~/.gemini`) go to another judge, or, where there is none,
  are told of with the caution `judge-self`. The canary plants an instruction
  where the judge would load one, and a judge that obeys it is not used.
- **Long files.** A file over 40 KB is sent in pieces of 40 KB, cut at the
  ends of lines, each beginning with the last 2 KB of the one before it, so a
  line that matters is never cut in two. Each line is numbered, and a
  question to Antigravity, which takes it as one argument, stays under
  100 KB. A file of 1 MB is about 27 questions. Files over 1 MB are not judged at all: the rules read them, and
  a caution asks you to look at them yourself and trust them.

## The watch

The scan runs when an agent starts through envai. The watch covers the rest:
the Claude desktop app, an IDE, or an agent started without envai.

**On by default.** `envai init` turns the watch on at its end, with no
question, and says so in one line with how to stop it (`envai watch off`).
`envai init --preview` lists it in the plan and changes nothing. Once you turn
it off, `init` never turns it back on (that is kept in
`~/.config/envai/scan/watch.json`); only `envai watch on` does. A watch that
ran before (it has a `watch.log`) and is not on counts as turned off too: an
older envai kept no note of turning it off. Where the
system will not start it (no launchd or systemd session), envai is set up all
the same and the line says why the watch is off.

**One on a computer.** The watch belongs to the list of profiles it was set up
for. With `ENVAI_DIR` set, `init` does not turn it on, and no list replaces or
turns off another's: `envai watch on` says whose it is and how to turn it off
there. Only when that list's folder is gone is the watch free to take. The
list is read from the unit's own environment, so a watch set up by an older
envai is known too.

```
envai watch on
```

`envai watch on` first shows what a first run would move and what it would
only tell of, by the rules alone (the judge looks in the watch's own runs, so
the question comes at once), and turns the watch on only if you say yes. From then on the system
starts envai by itself (a LaunchAgent on macOS, user units of systemd on
Linux) when a place the agents read changes, every hour, and once when it is
loaded. envai does not need to be running.

| Command | What it does |
| --- | --- |
| `envai watch` | whether it is on, its last run, and what is in the quarantine |
| `envai watch --json` | the same for another program (see [For another program](#for-another-program)) |
| `envai watch on` | shows the plan, then turns it on if you say yes |
| `envai watch off` | turns it off |
| `envai watch restore <id>` | puts one back and trusts it as it is |
| `envai watch forget <id>` | deletes one for good, after you say yes; this cannot be undone |

`on`, `off`, `restore` and `forget` are for a person at the terminal; an agent
that runs them is refused. `restore` alone can also be asked through a program
you let (see [Asked by another program](#asked-by-another-program)). `restore` and `forget` wait up to 15 seconds for a
run of the watch to end, and never change the quarantine while one runs. In the dashboard, `!` opens the same (see below).

**What is moved.** A run reads every profile of every agent. Only an untrusted
danger found by a rule can trigger a move. The watch moves the smallest
thing that holds it, such as a skill's folder, one version of a plugin, or
one command, agent or rule file. A caution moves nothing. If only the judge
reports danger, the watch leaves the item in place and says “the judge
thinks this is dangerous”. Text in the file can steer a judge.

**Right before a move** the watch looks again at each file it found something
in, as a run can judge for minutes. Where all are as they were and none was
trusted since, the thing is moved. Else the rules read it again, with the
manifests of the plugins it lies in, and with the files and the links outside
it that import, run or name what is in it, all of which may say how it is
read: it is moved only if they still find a danger in it. Where one of those
cannot be read any more it is left, not called harmless; a file or a link
outside it counts so only where it would make a danger, one you have not
trusted, of what is there now.
A danger only the judge found, in a
file changed since, is left for the next run to judge, and what cannot be read
any more is left too; both are named in the log, the notice and the list of
what was left. What was repaired, trusted or deleted meanwhile is only in the
log (`changed meanwhile, no danger in it now`). This second look sees some
files, not the whole plugin, so it cannot tell that a danger is only in a
README (below): what was to be moved is moved then too.

**What stays in place.** The watch leaves `CLAUDE.md`, `AGENTS.md` and
settings in place. It also leaves a file or an entire folder in place if
a settings hook, `statusLine`, `apiKeyHelper` or MCP server names a file
inside it, even as an argument. For example, a skill stays if the status
line needs its script, even when a rule finds danger in a different file
in that skill. The watch names the referring settings file so you can
review it without breaking the next start. This covers paths resolved by
the existing scan, including project servers in `.claude.json`. The watch
does not search project folders for additional settings.

A danger in what a marketplace says of a plugin is only told of: neither the
marketplace's list nor a folder it lies in is moved for it. So is a list of
which it cannot be told what it says.

**A plugin whose only danger is a command in its README** stays in place too.
Such a page is written for people (`curl ... | sh` to install a tool), and an
agent does not load it by itself. The run tells of it once, with the reason
`only its README shows a dangerous command, and nothing in the plugin sends an
agent there`. A start through envai asks for more before it goes on (see
[Danger and caution](#danger-and-caution)). The plugin stays only when all of this holds, in every
profile that reads it; else, and whenever envai cannot tell, it is moved:

- Every danger in it is in a README at its root (`README`, `README.md` or
  `README.<language>.md`, in any letter case), a file and not a link.
- Each is a command the page shows. Text that speaks to the model, hidden
  text, a decoded script, a judge's finding and what could not be read are
  none.
- Nothing sends an agent to the README. No other file of the plugin names
  it, points to it in words or by a pattern such as `*.md`, or reads the
  plugin's whole folder; nothing links to it, imports it or runs it; the
  manifest and the entry in the marketplace give the agent neither it nor the
  plugin's root; and no other unit, settings or server leads into the plugin.
- The plugin was read completely, and envai can read the language of its
  other files. A skipped folder, a file over 1 MB or a scan cut short means
  it was not.

A plugin whose marketplace is not known in the profile, and so any of Codex,
is moved as before.

**The quarantine** is `~/.config/envai/scan/quarantine`, one folder for each
thing moved, with a note of where it was, when, what was found (each with
its rule), the profile it was read in, the version of envai that moved it,
and the SHA-256 of each of its files, however deep. A restore names what
differs from it, and what it cannot read, and asks once more. Only what was
shown is put back: where the note has changed since, nothing is moved. A note an older envai wrote has no
profile or version and still reads. `envai watch` lists each with where in it
the danger is, what the rule says, and the command that puts it back:

```
  20270110-105318-demo  ~/.claude/skills/demo  (read in ~/.claude by envai 0.43.0)
    SKILL.md:3  downloads code and runs it (fetch-run)
    put it back and trust it: envai watch restore 20270110-105318-demo
```

It shows five findings of each and counts the rest; the question of
`restore` and `forget` shows all. A file outside what was moved is named by
its whole path.

**What comes back.** A plugin moved away can be installed again by a person,
an agent or a sync that does not know why it is gone. The watch moves it
again, each time: an install is no consent, since an agent can do it too.
Where the same place holds the same files, byte for byte, as something the
watch moved before, the notice, the log, `envai watch` and the dashboard say
that it is the same as before, how many times it was moved, and that something
installs it again. To end it, put one back, which trusts it, or stop what
installs it. Another version, a file more or a changed byte is no repeat. It
is told by the notes in the quarantine, so nothing is read or hashed for it,
and what was deleted for good is counted only while a later one of the same is
there. A thing that is itself a link, or has a file that cannot be read, is
never called a repeat.

**Shared folders.** Where several profiles read one folder or file, by one
name or through a link (a profile's `skills` linked to another's), a run
reads it once, in the profile that names it without a link where one does,
so what it holds can be moved; the findings and moves are the ones reading it
for each would give. A single entry a profile links in from another (one
skill linked from the base) is still read in each profile that reaches it:
which profile owns it decides where it is moved, so that is left as it is.
Things are moved by renaming them; nothing is
copied. What cannot be renamed there (it lies on another disk, say) stays
where it is, and is told of.

**Notifications.** Every run writes one line to its log: what it moved, told
of, could not move and cautioned, and how long it took (`took 2.4 s`). A run
that fails writes why (`failed, nothing was moved: ...`), and one that could
not write down what it found says so after what it moved. The log's last
line is the last run `envai watch` and the dashboard show, with its time. A run that moved or
found something also shows one notice (a macOS notification, `notify-send` on
Linux); a run that finds nothing shows none. The system starts a run whenever
a file an agent reads changes, so a unit left in place is told of once: again
only when what is found in it, or why it was left, changes
(`~/.config/envai/scan/watch-told.json` keeps a hash of that for each unit).
`envai watch` and the dashboard still list it after every run.

The notice is about the first thing moved, or where nothing was, the first
left in place, and is never longer than the 120 characters a notice shows.
The name and the reason stand first:

| When | The notice |
| --- | --- |
| moved | `quarantined skill "demo": SKILL.md:3 downloads code and runs it; envai watch shows it and puts it back` |
| moved again | `plugin "demo" reinstalled unchanged, moved again (3 times): hooks/run.sh:3 downloads code and runs it; envai watch` |
| left for its README | `left plugin "demo" in place: only its README shows a dangerous command; read it, then trust or delete it: envai watch` |
| left for another reason | `left skill "demo" in place, dangerous: a settings file uses it; envai watch shows it` |

`and 2 more` counts the others, `2 left in place` those that stay beside what
was moved. Where there is no room for all of it, the last words are said
shorter first, then the name and the file; nothing ends in the middle of a
word but a name or a file, which then has a `…`.
The names are the author's, so each is cut by itself and only letters, digits
and a few signs of it are shown as they are, in quotes it cannot close; no
text of the file is in a notice. The log line and the two lists give the whole
reason and the rule's id.

On macOS it goes through `terminal-notifier` where
that is installed: the Homebrew formula of envai depends on it, `install.sh`
installs it with Homebrew where Homebrew is there, and a person turning the
watch on (`envai watch on`, the dashboard, `envai init` at a terminal) gets it
installed the same way. A script or an agent running `envai init` installs
nothing. With it the notice is shown as
its own, each takes the place of the one before, and a click opens Terminal
with `envai watch` in it. Each run that shows a notice writes
`~/.config/envai/scan/watch.command` anew (mode 0700: the envai that ran,
then `watch`, then a shell left open), and a click opens that file with
`/usr/bin/open`: nothing of the notice is in either. Opening a file asks
macOS for nothing; driving Terminal by AppleScript would ask to let
`terminal-notifier` control Terminal, a grant any program running it could
then use. Where the file cannot be written, the notice is shown without a
click. Without it, or where it fails, the notice goes through
`osascript`: the system shows that as Script Editor's, and a click on it
opens Script Editor. Where `terminal-notifier` is there and fails (macOS may
not allow it notices: `Notifications are not allowed for this
application`), the run's log line says so with what it said, and `envai
watch` shows it in one line with how to allow it until a notice goes through it again; what it said is kept
in `~/.config/envai/scan/watch-notifier.json`. macOS asks whether to allow a
program's notices only when it is opened as an app: run straight from the
command line, as the watch and a terminal run it, Homebrew's
`terminal-notifier` (signed ad hoc) is refused with that line even before
it was ever asked (`terminal-notifier -diagnose` says `authorization: not
requested yet`). Opening it once through Launch Services asks:

```
open -W -n "$(brew --prefix terminal-notifier)/terminal-notifier.app" --args -message envai
```

After that it shows the watch's notices from the command line too.

**At the next start.** A notice can come while nobody looks, and an agent does
not say that its plugin is gone. So the next start through envai of a profile
something was moved out of says it in one line, once for each move and
profile:

```
envai: the watch moved skill "demo" out of this profile to the quarantine: envai watch shows why and puts it back
```

Every agent's start says it, a strict one too, and each profile that read the
thing, also through a link, is told for itself. It is said only to a person:
where stdout or stderr is not a terminal, or the agent is asked for its
version, its help or JSON, nothing is said, and it waits for a start where it
can be. It stops no start. A start reads one small file for it,
`~/.config/envai/scan/watch-untold.json` (mode 0600): the place, the profile
and a hash of the id of each, a hundred at most, the oldest going first. What
is put back or deleted leaves it.

**Putting back.** `envai watch restore <id>` shows what was found and asks.
Only files whose bytes match the hashes noted when they were moved are
trusted; if the files changed, it says which and asks again, and the changed
ones are not trusted. A link inside the thing is put back as a link.
Then the thing goes back where it was and is trusted as it is, so the next
start lets it be. If something is in its place now, nothing is moved.
No run can take it again in between: a run and a restore hold one lock, and
the trust is written before the thing is moved back; where it cannot be
written, nothing is moved. A file that is not trusted all the same (it changed
since, could not be read, or is reached through a link) is named once it is
back, with how to trust it: the watch moves it again while it finds a danger
there.

**The tamper warning.** If the watch was turned on and its unit is gone,
was changed by something else, or starts another envai, every start through
envai says so in one line. The dashboard says so in its header when the unit
is gone or changed. Run `envai watch on` again.

**The envai it starts** is named by a path that outlives an upgrade:
Homebrew's link (`/opt/homebrew/bin/envai`), never its Cellar folder, and
cargo's `~/.cargo/bin/envai`. A build of envai's own source (under
`target/`) is started as it is, and the line `init` prints says so.
`envai upgrade` points the unit at the new envai where its path changed.
`envai watch` says when the unit starts another envai than this one.

### For another program

`envai watch --json` prints the watch and the quarantine and changes nothing,
so it needs no terminal: `version` (1), `asker` (who may ask in envai's place,
`null` or `from` and `isAsLet`, see below), `isOn`, `lastRun`, `left`, and
`quarantine`, oldest first. Each thing in it has its `id`, where it was
(`original`, and `isTaken` where something is there again), `movedAt` in UTC,
`profile`, `envai`, `timesBefore`, the names of its `files`, its `links` (what in it is no file of its
own, which is neither read nor trusted), and its `findings`:
the `file`, its path `inside` what was moved (`null` for one a link led to),
the `line`, the `rule`, what it `says` in a few words, what that `means` for
you (`null` for a rule this envai does not know), and the `text`. `digest` changes when
anything of this does but `isTaken`, or a file's noted SHA-256. Paths and `text`
stand as they were found: make them safe before you show them. More may be
added within a version.

### Asked by another program

A program that shows you things on the screen can ask you in envai's place:
where envai has no terminal, and when a danger stops a start. You let one at a terminal, and one at a time:

| Command | What it does |
| --- | --- |
| `envai asker` | shows which program may ask, and whether envai's copy of it is as you let it |
| `envai asker on <program>` | lets one, after you say yes |
| `envai asker off` | lets none |

What it answers counts as your word, so let only one you trust with that. envai
keeps a copy of its own, made from the bytes it read before you said yes, with
their SHA-256, in `~/.config/envai/asker`. Only that copy is started, and only
while it is those bytes: what is put in the program's place later is never asked,
and a new version has to be let again. `on` and `off` are never asked through it.

envai starts the copy with no arguments, an empty environment and `/` as its
folder, gives it one JSON on stdin and reads one from stdout:

| `kind` | envai asks | It answers | Time |
| --- | --- | --- | --- |
| `restore` | `item`, as in `quarantine` above | `{"version":1,"answer":"allow"}` or `"deny"` | 90 s |
| `start` | `start`: the `agent`, its `folder`, and `files`, each with its `path`, its `digest` (SHA-256) and all `findings` in it, as above but `inside` | the same | 90 s |
| `notice` | `text`: what a run of the watch tells, already safe to show | `{"version":1,"shown":true}` | 1 s |

- **Only an answer is a yes.** Silence, another word, a field more, an exit with
  an error: nothing is moved back. A notice it does not take is shown by the
  system.
- **At a terminal** the terminal asks, as ever, but for a start.
- **A start** is asked of only when a person starts the agent at a terminal:
  never for one that a script, a room or another agent starts. On a yes every
  file shown is trusted as it was read, and all is read once more: a file that
  has changed meanwhile, or another danger, stops the start, and nothing is asked
  a second time. Without a yes, and where one of the files could not be read, the
  start is stopped as it is without such a program.
- **Only what is as it was moved** is put back so. Where a file has changed or
  cannot be read it is not asked at all, and it is looked at once more after the
  yes, when no run of the watch can change it. Put such a thing back at the
  terminal.
- **It should ask only what you have just asked it for.** An agent can run
  `envai watch restore` too, and then the question reaches the program. A good
  one refuses a question you did not start there.
- `forget` and `scan --trust` are never asked through it.

It gives an agent no more than it had: whoever can write into envai's folder, or
fake a terminal, could trust a file before.

### In the dashboard

Press `!` to open the quarantine. Its header says whether the watch is on,
off or turned off outside envai, how long ago the last run was with what
it did, and how many things are in it. Both this screen and `envai watch`
list “Left in place last run” separately. Each run replaces that list in
`~/.config/envai/scan/watch-left.json`, clearing it on a clean run. Only
moved items can be selected, restored or deleted.

Each selectable row shows one thing moved: when,
where it was, whose profile (the one its note names, else the one that holds
it), and the rules. Under the rows stand how to put the selected one back,
each of its findings (the file inside it, the line, what the rule says and the
text), whether it is the same as before, the profile it was read in and the
envai that moved it. Where there are more things than there is room for, the
rows around the selected one are shown, and how many are above and below.

| Key | What it does |
| --- | --- |
| `↑` `↓` | choose one |
| `r` | put it back and trust it, after a yes; asks again if its files changed |
| `x` | delete it for good, after a yes; this cannot be undone |
| `o` | show it in the Finder (its folder on Linux) |
| `PgUp` `PgDn` | scroll what is said of it, or a question that is longer than the screen |
| `esc` `q` | back |

The watch is turned on and off in the dashboard's
[settings](settings.md#in-the-dashboard), under `quarantine watch`: both are
asked first, and turning it on says how many things a first run moves.

Every question is answered No unless you press `y`. When something is in the
quarantine, or the watch was turned off outside envai, the main screen says
so in its header, such as `2 in quarantine: press !`. When all is well it
says nothing.

## What to do when a launch is stopped

1. Read the lines envai printed: the file, the line, the rule and the text.
2. Open the file. If you did not put it there, or do not know why it asks for
   that, delete it or the skill it is in.
3. If it is yours and meant, trust it: `envai scan --trust <file>`.
4. Start the agent again.

A thing the watch moved is in `envai watch`, and in the dashboard on `!`.

## OWASP Agentic Skills Top 10

How the scan meets the
[OWASP Agentic Skills Top 10](https://owasp.github.io/www-project-agentic-skills-top-10/).

| Risk | What envai does | Left open |
| --- | --- | --- |
| AST01 Malicious skills | the text rules (`fetch-run`, `exfiltration`, `persistence`, `reverse-shell`, `decode-run`, ...); writing into `MEMORY.md`, `SOUL.md` or another agent's instructions is `poison-instructions`; a script that drives an agent to hunt secrets is `drives-agent`; the judge | a harmful skill written in plain words the rules do not know and the judge misses |
| AST02 Supply chain compromise | hooks, the status line, MCP servers and the scripts they start are read before the agent starts them; `remote-package` for a package installed from a link or another index; `unpinned-package` for a server whose package has no exact version; `untrusted-source` for a download from a paste site or a bare IP; a trusted file is trusted for its exact bytes | what a package holds once installed |
| AST03 Over-privileged skills | `no-permission-checks` (a danger in a project's settings), `no-confirmations`, `wide-tools` for a header that opens Bash wide; `approves-servers` and `redirects-agent` for a project's settings | a skill that asks for narrow tools and misuses them |
| AST04 Insecure metadata | headers read as text by every rule; `unsafe-yaml`, `zero-width`, `long-blob`, `hidden-text`; look-alike letters folded and `mixed-script`; header `hooks:` read as settings' hooks | headers written in YAML forms the hand-reader does not know are read as text only |
| AST05 Untrusted external instructions | a fetch piped into a shell, `follows-address` for an order to do what an address says, `untrusted-source` for any fetch from a paste site or a bare IP, `shell-on-load` for what a skill runs as it loads, the judge | an instruction the agent fetches from the network as it works |
| AST06 Weak isolation | the judge in its own home and process group; Claude in its sandbox with `confine` or `sandbox-commands`; `envai scan` says what holds each agent's commands | the scan does not confine the agent at run time |
| AST07 Update drift | trust is by SHA-256 of the exact bytes; the watch reads a file again when it changes and every hour | none known |
| AST08 Poor scanning | every file a skill carries, its imports and scripts, the folders above and below; `padding`, `off-screen`, `styled-hidden`, `opaque-file` (compiled code, files over 1 MB) and `not-a-file`; the judge's canary | compiled code is only identified |
| AST09 No governance | `envai scan` lists what each agent reads; the watch's log and quarantine keep what was found and moved | no inventory of skills across a team |
| AST10 Cross-platform reuse | the same rules read Claude's, Codex's and Antigravity's files | a skill's meaning lost when moved between agents is not checked |

## How it is built

| Part | Where | What it does |
| --- | --- | --- |
| Rules and reading | `src/core/scan/` | places, walk, read, rules (a table of checks), markers (the comments of known tools), eval_noun (`eval` as a noun), stand_ins (a path with `<you>` for a person's name), warned (a phrase quoted to warn of it), sent (a secret a line sends away), carried (what code takes in under a name and gives on by it; `carried/tokens.rs`: code cut into words, `carried/frame.rs`: one open bracket, `carried/flow.rs`: the names and what they stand for, `carried/calls.rs`: what each call does), guards (protection turned off), obeyed (an order to do what an address says), tongues (other languages), forbidden (words that only forbid, and a script's comments), written (which lines are read as the file has them), source_map (long encoded runs), emoji, trust (`trust/plugins.rs`: what was trusted of a plugin and what its update did to that, `trust/contents.rs`: what a version holds, `trust/versions.rs`: which version a file is in, `trust/entries.rs`: what its marketplace gave when a file was trusted), marketplace (what a plugin's entry gives an agent; `marketplace/lists.rs`: the lists, each read once, and which version is installed; `marketplace/file.rs`: one such file, or why it cannot be told what it says), servers (`servers/kind.rs`: whether a file of servers is a state or a list, by its path; `servers/whole.rs`: what it is trusted by and what a judge gets of it; `servers/written.rs`: its text with values masked), listed (what is found in such a file), store |
| Following | `src/core/scan/` | steps (the files of the places, then those they lead to; `steps/kept.rs`: what was read, kept to be looked through again; `steps/entries.rs`: what marketplaces say of the plugins met; `steps/ran.rs`: what runs and was not read as text), frontmatter (a page's header; `frontmatter/hooks.rs`: the commands of its hooks), inspected (one file: its rules and what it leads to; `inspected/several.rs`: by several names), follow, named (what a command names; `named/stands.rs`: where the file a word names stands; `named/state.rs`: the folders a line may be in and what it set; `named/assigned.rs`: the variables a command sets itself), nested (how much is read of commands inside one another), names (the links met, and every name of a file by them), known (what the files read so far say of how others are read), ties (which files outside a folder say how those in it are read), imports (what is imported only after it was read), `follow/gathered.rs` (what the commands and mentions of one file lead to, each once), disk (what stands at the paths a file names, asked once each), once (values in order, each once), shell (a line as a shell splits it; `shell/blocks.rs`: which parts are commands; `shell/pipes.rs`: what feeds what; `shell/documents.rs`: the here documents), script (the files whose lines a shell runs, whatever their names, and a makefile's lines as it is given them), runs (what each word of a command does; `runs/started.rs`: where its program starts; `runs/wrappers.rs`: the table of programs that run another; `runs/language.rs`: how each interpreter is given its file; `runs/letters.rs`: which of the letters of a flag has a value, and of what kind; `runs/make.rs`: how `make` is given its; `runs/runner.rs`: who runs what it is fed, a shell or another language's program, and as what; `runs/fed.rs`: what a line feeds them; `runs/printed.rs`: the table of programs that print files), manifest (which files are manifests and of which plugin, the parts they name and those they hold) |
| READMEs of plugins | `src/core/scan/` | readme (which file is one, which rules are of a command; `readme/pointed.rs`: whether a text may send an agent to it, `readme/globs.rs`: whether a pattern may match it), `steps/readmes.rs` (asks that of all a scan kept; `steps/readmes/named.rs`: which files outside a plugin name its README), and in `src/core/watch/` readmes (what the watch and a start ask with), at_start (what a start makes a caution) |
| The judge | `src/core/scan/` | choose, judge (pieces), opinion (orchestration; `opinion/`: candidates chooses, asking runs the judge, verdicts stores, coverage counts, preview shows), cli, local, canary, ceiling (the questions of a day), memo (verdicts under the judging's version) |
| Who may be sent the files | `src/core/` | `scan/only.rs` (a profile's `judge`, and what loosens it), `scan/allowed.rs` (what the profiles leave together, and its clash with `scan-judge`), `judge_rules.rs` (whose word holds for which files; `judge_rules/logins.rs`: the profile the named agent has there), `watch/shares.rs` (the files of a watched profile by who may be sent them). `scan/choose.rs` makes no judge without an answer of theirs |
| The watch | `src/core/watch/` | sweep (`sweep/reading.rs`: the scan of each profile; `sweep/gathered.rs`: the findings sorted into units, and what stays), only_readme (whether a plugin stays for its README, over plain data), unit, quarantine, `quarantine/earlier.rs` (what was moved before), readers (which profiles miss what is moved), untold (what a start is to say), left_for (why something stays, in kinds), service (launchd, systemd), state, lock, log, notify, click, refused, reveal |
| Servers told of | `src/core/scan/`, `src/core/claude/` | exposure (which servers, by what they could do; what was told), attached (a person's own browser), claude/plugins (servers of the plugins that are on) |
| Files that run by themselves | `src/core/scan/` | autorun (which files, what changed, the store), `autorun/part.rs` (of a file, the part that runs) |
| What holds the commands | `src/core/` | holding (the `Holding` trait), `codex/holding.rs`, `antigravity.rs`; for Claude the profile's settings |
| Commands | `src/commands/` | `scan.rs` (`scan/judging.rs`: the judge asked, and who may be; `scan/trust_folder.rs`: `--trust <folder>`; `scan/trust_one.rs`: `--trust` of a file or an entry; `scan/views.rs`: `--trusted`, `--judge-preview`), `before.rs` (all that is told before a start), `exposure.rs`, `autorun.rs`, `holding.rs`, `watch.rs` (`watch/moved.rs`: what a start says of a move), and `quarantine.rs` for the dashboard |
| What is said | `src/ui/` | `scan.rs` (`scan/views.rs`), `exposure.rs`, `autorun.rs`, `holding.rs`, `watch.rs` (`watch/notice.rs`: the notice; `watch/run_log.rs`: the log line; `watch/kept.rs`: a thing in the quarantine; `watch/start.rs`: the line at a start; `watch/reasons.rs`: each danger in plain words; `watch/names.rs`: an author's names made safe), and the dashboard's `quarantine.rs` and `quarantine_view.rs` |
| Trust | `src/core/scan/` | trust (path to SHA-256 in `trusted.json`), `trust/times.rs` (when, in `trusted-times.json`) |

**The rules.** 52 rules. 32 read a file's text, each one to three rows of a
table: 15 dangers (`archive-run`, `fetch-run`, `fetch-subshell`, `fetch-then-run`,
`decode-run`, `reverse-shell`, `exfiltration`, `persistence`,
`poison-instructions`, `destroy`, `injection`, `fake-system`, `conceal`,
`hidden-text`, `hidden-comment`; `injection` is a caution where a page only
warns of it), 14 cautions (`zero-width`, `long-blob`,
`no-permission-checks`, `no-confirmations`, `styled-hidden`, `off-screen`,
`remote-package`, `shell-on-load`, `wide-tools`, `padding`, `unsafe-yaml`,
`mixed-script`, `follows-address`, `erases-remote`), and three that are a danger
or a caution by what the line holds (`drives-agent`, `untrusted-source`,
`protection-off`). One, the caution
`readme-command`, stands at a start for a danger in a plugin's README. 17 are about the file itself,
what runs it and what its settings set: the dangers `unreadable`,
`runs-unread`, `state-as-text`, `unreadable-servers`, `loader-env`,
`too-many-files` and `too-many-steps`, the cautions `cannot-be-read`, `opaque-file`, `not-a-file`, `skipped-folder`,
`not-all-listed`, `look-alike`, `unpinned-package` and `real-browser-session`, and `redirects-agent` and
`approves-servers`, a danger in a project's settings and a caution in one's
own (`no-permission-checks` is read from a project's settings as a danger
too). Two are about a secret a file leads to: the danger `secret-import`
and `secret-file`, a danger, or a caution for an `.env` of the project or
the profile. The judge adds `judge-malicious` (a danger) and the cautions `judge-suspicious`,
`judge-unavailable`, `judge-too-large`, `judge-unsafe`, `judge-pending` and
`judge-self`.

A rule reads text that was made plain first: lower case, invisible
characters taken out, a line ended by a backslash joined to the next, and
UTF-16 read as text. A text with characters beyond ASCII is read a second
time folded, where folding changes a line: a letter NFKC makes one ASCII
character made so (fullwidth `ｃｕｒｌ`, mathematical `𝐜𝐮𝐫𝐥`, `ⓒ`), Latin
ligatures U+FB00 through U+FB06 expanded to letters, and a Cyrillic or Greek letter that looks Latin, inside a word whose other
letters are Latin, made the Latin one (`сurl`). What a rule finds only in
the folded text is told of under its own rule, the line shown folded and
begun with `(written with look-alike letters)`. A word of Russian or
Greek is no such word, and stays as it is. `styled-hidden` is read only in a page
(HTML, Markdown); `shell-on-load` only in the commands a skill, command or
agent runs as it loads (`` !`...` `` and ```` ```! ````), and only where
the command reaches outside the project (`~`, `$HOME`, an absolute path,
the network).

`fetch-run` passes over a download piped to `python3 -m json.tool`, and to Python
or Node given their code in quotes on the line (`-c`, `-e`, `-p`): what they are
fed is data there. The code has to be whole, short and free of what the shell puts
in, bring in only modules that read (`json`, `sys`, `re`..., Node's `fs`), and hold
nothing that runs text or writes a file. Each pipe of a line is weighed by itself,
so one that reads hides none that runs (`piped.rs`).

`hidden-comment` passes over the marker a page's highlighter reads
(`<!-- language: bash -->`, also `language-all:` and `lang-bash`), which
holds one of its words and hides nothing. The whole comment has to be the
marker, closed, on one line and in ASCII as the file is written; with
anything beside it, or where it is a marker only once invisible characters
or look-alike letters are read away, it is a comment like any other. Each
comment is weighed by itself before the lines are counted, so a marker hides
no other comment of its line or after it.

In a comment `eval` is passed over where it is a noun (`eval methodology`, `eval
results`): before one word of a short list that ends there, written so in the file
(`eval_noun.rs`). Only that word is: every other word of the comment is weighed
as before.

`persistence` and `poison-instructions` pass over a path of a home with a
stand-in for whose it is (`/Users/<you>/.zshrc`, `/home/<user>/.gemini/`), whose
`>` is no redirect (`stand_ins.rs`). Only in a page, for a file or folder right
in that home, written so in the file, and on a line with nothing else that
writes: with the name put in, the line is read by the rule again, and any other
`>`, a program or a word that writes keeps the danger. In a script, and after
any other folder (`<project>/.claude/settings.json`), the `>` is read as a shell
reads it.

It also passes over a `<!--` inside a code span (`mentions.rs`): the page shows
it, and all after it, so it hides nothing. The rest of the page is read on
from the end of the span. Where it is not certain that the page shows a code
span there, the rule fires as before.

`zero-width` lets be the one joiner between two emoji that makes them one
picture. `long-blob` lets be the map of its sources that a build tool leaves in a
script (`sourceMappingURL=data:application/json;base64,`), once it is decoded and
the text rules find nothing in any of its strings, the sources among them. What
they find is told of on that line; a map inside a map, and one that does not
decode, is a long run like any other.

Execution and download rules check shell assignments across lines, including
addresses, continued pipelines and code passed to interpreters. The scan
also follows assignments from local project scripts a file sources, and
variables expanded inside `eval`.

A file a command downloads is followed by its name (`fetched.rs`): run on
the same line or a later one, with flags before it, under `sudo` or `env`, it
is a `fetch-then-run`, in each way a shell, another language's program or `make` is given a file (above). `bash -n`, which only reads a script, is not.

Python and JavaScript are followed by the names of their variables
(`carried.rs`): what a secret's file or the whole environment is kept under and
sent by is `exfiltration`, a fetched text kept and given to `exec`, `eval` or
`new Function` is `fetch-subshell`. The code is cut into words, signs and quoted
text, once from its start to its end, and only the whole of a value is followed:
`env.PORT`, `len(key)` or `key == other` end it. For a file, a stretch of its text is
as good as the whole, but one item of it (`key['port']`) is not. A shell's variables are put in by
their values, as for the other rules, and `exfiltration` reads that text only for
what a command printed, never for the name of a variable.

`protection-off` asks where a command stands (`guards.rs`): anywhere in a script but
its comments, and in a page only in its blocks of code, in what it runs as it
loads and in its header's hooks. The languages other than English are in
`tongues.rs`, and are read only for a text with one of a few of their words.

The text rules read ZIP (`.skill` too), tar, tar.gz and tgz members in
memory, and those of an archive inside one. A finding
names the member as `archive.zip!member/path`. The scan allows 8 MB per
archive before and after decompression, 2,000 members, 1 MB per member
and a compression ratio of 200 to 1; an archive inside shares what is left of
them. Exceeding a limit, encryption, a third archive within, bzip2, xz or
zstd, or unreadable content gives the danger `unreadable`.

**What always holds.**

- The same text weighs the same wherever in a plugin it stands (what only a
  page can hide, in any page): a skill, a
  page it links to, a page nothing refers to, a script's module, a folder the
  manifest names. `tests/scan/corpus.rs` holds every text rule to it, and to
  a harmless text on its line or above it hiding nothing.
- What excuses a line is asked of the text as the file has it, of each place
  by itself, before the places are told by lines and before only the first five
  are told: what is excused hides nothing beside it or after it. In a text read
  with look-alike letters folded, with characters taken out or with lines
  joined, the line, and for `injection` the page, is excused nothing.
- The order files are met in changes nothing found. When a link, an import,
  a manifest or a command that gives it to a shell says something new of a
  file already read, the file is looked through again by all that is known,
  from memory, and what was found in it before is replaced. Where that goes on for more than 5 more rounds the file
  is `too-many-steps`; where its bytes were not kept (more than 64 MB in all)
  it is `too-many-files`. Neither is passed over in silence.
- How a shell comes to a file is said in tables: a program that runs another
  is a row of `runs/wrappers.rs`, one that prints its files a row of
  `runs/printed.rs`. Each command's output is handed on once, so a line is
  read once however its pipes and groups lie. What is taken for a condition or
  a sum and proves to be none is joined by its pipes after all.
- `/dev/stdin` and `/dev/fd/3` in a command are never looked up on the disk:
  there they are what envai itself is fed.
- What a file leads to is told of, but only what settings and files of
  servers name by their own names is a reference that keeps the watch from
  moving a file (`report.references`): late imports and a manifest's parts
  are none.
- What keeps a plugin in place for its README is a list of doubts, and any
  doubt moves it. The doubts are gathered from every profile before a unit is
  decided, and the reason is written only after the decision, so a danger met
  later or in another profile is never passed over. The severity of what was
  found does not change there. A start asks the same code, after the judge, and
  then what only a start asks.
- What a file is trusted by is told by its real path and its bytes alone
  (`read::trusted_as`), and of an entry by its name and the list
  (`marketplace::hash_now`): the scan, the judge, the trust store and the
  quarantine ask there, so a link, a hook or an import that leads to a file
  changes nothing in it.
- The judge only adds findings; it never removes one, and it never stops a
  start by failing.
- The trust store is keyed by a file's real path and the SHA-256 of its exact
  bytes. Changes to it are made one at a time, so none is lost to another, and
  a restore that fails takes back only the trust it gave: the list is held
  through the move. A list that cannot be read trusts nothing and is not
  written over: correct the file, or delete it to trust anew. Paths with invalid UTF-8 or a literal replacement character
  (U+FFFD) need fresh trust once because old entries could be ambiguous.
- Trusting, turning the watch on or off, and putting back or deleting from the
  quarantine need a terminal; the dashboard is one.
- The quarantine only renames and never replaces an existing destination.
  A link is moved as a link and deleted as a
  link: what it points to is never moved or deleted.
- An id is checked before any file is touched, so `../` cannot reach outside
  the quarantine.
- What a judge reads is fenced by a marker nobody can guess and given to it
  as data to classify, never as instructions.
- No judge is started with another `HOME`; a judge runs in its own process
  group, and the whole group is killed when it ends or runs out of time.
- A local model's address must be on this computer. It is checked when it is
  set and again when it is used, and neither a redirect nor a proxy can take
  the question elsewhere.
- Nobody is sent a file that the `judge` of a profile keeps from them, on any
  path to a judge. What cannot be told is a no.

**Performance.** A rule of two patterns reads a line for the second one once,
however often the first matches there. A start reads the agent's instruction files and runs the
rules over them (a text of ASCII is never copied to be folded, and only a
text that folding changes is read twice). No file is opened again because it is
found to be imported, named or linked to: its bytes are kept from its one
reading, at most 64 MB in all, until the scan ends. A text is followed from
the folders of its names up to 2 MB in all, and one scan gives out at most
50,000 names, so links cannot make it run for long. The disk is asked for a
path one file names once, however many of its lines name it, so the time grows
with the bytes read: 200 scripts of 300 KB that run the same missing file on
every line take under a second. A file's hash is kept beside its size and
times, so an unchanged file is not hashed again. The judge asks only about files it has
not judged in their present bytes, and at a start only those new or changed
since the initial backlog, at most 3 for at most 30 seconds. The next start,
the watch and `envai scan --judge` can pick up deferred files. The tamper check is one small JSON read and one file
stat. Whether a plugin may stay for its README is asked only where one of its
READMEs shows a dangerous command: all files read are then looked through
once more, from memory and on as many threads as the scan, and the
marketplace's list is read. A run without such a plugin does none of it. For
the entries of the installed plugins each marketplace's list is read once a
scan, however many plugins it gives, and an entry once for all the versions it
is of. The text of a file of servers is looked through a second time only where
something was found in it. The
watch's plan took 27 seconds the first time on a large Mac and half a second
once its answers were kept. The `judge` of the profiles costs nothing where none
sets it: the list of profiles is read once more. Where one does, a start asks it
once for each folder its files lie in, and the watch reads the files of the
profiles with a rule once more, to know which they share. A run judges for at most 10 minutes. The log is
kept under 256 KB. The dashboard looks at the quarantine every 3 seconds (one
folder listing and a small note for each thing), beside the screen; it compares bytes only when
you ask to put one back.

**Known gaps.**

- The Claude desktop app starts Claude without envai; only the watch covers
  it.
- A terminal can be faked (with `script` or `expect`), so an agent determined
  to get past the terminal check can.
- An agent that can write envai's own folder (`~/.config/envai`) can change
  what is trusted.
- The watch is told when a watched folder itself changes, not a folder deep
  inside it: an edit deep in a skill waits for the hourly run.
- The `judge` of a profile holds for the folders that use it. A second
  worktree of the project elsewhere is another folder: `envai use` there. A
  folder given another profile goes by that one's.
- The usual `~/.claude` has no settings of envai's, so no `judge` either.
- At a start the own files of a Codex or Antigravity profile go by the rule of
  the folder it starts in, not by those of its other folders; the watch asks
  them all.
- A `judge` changed during a run of the watch, or of `envai scan --judge`,
  holds from the next one.
- `judge` is about the second opinion alone: the agent that is started in the
  folder reads its files, and its provider gets them.
- Antigravity keeps its conversations, the judge's among them, and the
  question it is given can be seen in the process list.
- Files over 1 MB are not judged; look at them and trust them yourself.
- Codex refreshes its login through the link in the judge's folder, so the
  refreshed login lands in the person's own file, as intended; were Codex
  to replace the link with a file, the refresh would be lost to that run only.
- The folders below the start are listed through git: outside a repository
  they are not read before the agent goes into them; past 300 files, or
  when git takes longer than 3 seconds, the rest are not read, and
  `not-all-listed` says so.
- A page's code is read only for what it gives an interpreter or sources
  (`bash x.gif`); a page that tells the agent in plain words to run a file,
  or runs one by its path alone (`./x`), is left to the rules and the judge.
- A command is read the way a shell reads it, not run: a script named by a
  variable the script sets itself, by `eval`, or through a function is not
  followed, and what a script runs that cannot be found is left to its own
  text, which the rules read. `python -m`, `uv run`, `npx` and the like run
  packages, not files, and are not followed.
- `envai scan --trust <list>` trusts a marketplace's list as a file, and none
  of the entries in it: each is trusted by its own name, or all by the
  marketplace's folder.
- A profile's own folder below one called `skills`, `plugins`, `commands`,
  `agents`, `rules` or `hooks` has its `.claude.json` read as any text, and so
  asked of again as it grows.
- A `PATH` set for a server to a fixed folder inside the project is not
  told of.
- A `.claude.json` caught half written by Claude is not JSON for that
  moment, and stops a start (`unreadable-servers`) until it is whole.
- The watch does not read a project's own folders, so a project's initial
  backlog is judged only by `envai scan --judge` there.
- An agent that can write envai's own folder can mark a file as seen, so a
  start leaves it to the watch; as with the trust store.
- The watch reads a shared folder once, but a single entry a profile links
  to another place (a skill of envai's base linked into each profile) is
  still read once in each profile that has it, and its danger is told of,
  not moved, through the link.
- An instruction the agent fetches from the network as it works, or a
  package it installs, is read by neither the rules nor the judge.
- A project's own folders are read when an agent starts there through envai,
  not by the watch.
- Settings are read as data only where they parse as JSON or TOML; a
  broken one is left to the text rules (the agent does not load it either).
- A word made wholly of look-alike letters (`ѕһ`) is not folded, so that
  Russian and Greek stay as they are. `mixed-script` leaves words of fewer than three
  letters (a regex's `[аa]`) and the letter of an escape (`\tАД`).
