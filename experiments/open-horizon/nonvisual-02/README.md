# Open Horizon nonvisual pilot — local-agent input handoff

For independent runs of the same six fictional requests on local Claude, Gemini, Codex or other coding agents. This branch is an isolated experiment handoff, not a proposed change to envai's runtime. It contains no evaluator rubric, gold result, or participant output. The method and source-only audit are included as optional treatments. No keys or private data are required.

Prepare a fresh folder for each condition:

```sh
python3 prepare.py --provider claude --condition baseline --dest ~/oh-pilot/claude-baseline
python3 prepare.py --provider gemini --condition baseline --dest ~/oh-pilot/gemini-baseline
python3 prepare.py --provider claude --condition skill --dest ~/oh-pilot/claude-skill
python3 prepare.py --provider gemini --condition skill --dest ~/oh-pilot/gemini-skill
# Optional extra audit treatment:
python3 prepare.py --provider claude --condition staged --dest ~/oh-pilot/claude-staged
python3 prepare.py --provider gemini --condition staged --dest ~/oh-pilot/gemini-staged
```

Open an independent fresh session of the indicated agent from the generated work directory. Paste the contents of PROMPT.txt. Do not copy the repository, give results of earlier sessions, or use a shared conversation for independent runs. The baseline folder has only the input data and this prompt, the skill folder adds method.md, and the staged folder adds the source-only audit. The script does not invoke any paid API, change agent settings or perform network requests. Separate folders and the prompt are procedural separation, not a security sandbox; use your agent's normal confinement. If a global method skill or memory is loaded, record that and use a clean context where practical.

Return each run's answers.md, patched.py and optional tests.py; identify provider, model/version (if known), condition, and whether a fresh session was used. Keep submissions separate until all independent runs finish. Do not publish model outputs without participant/owner authorization.

## Discussion after the benchmark

envai's existing `room` functionality can then compare findings in a separate clean folder with only the intended shared materials. See [room documentation](../../../docs/room.md); the main-branch implementation supports Claude, Codex and Antigravity (command `agy`). Google Gemini CLI is distinct from Antigravity and is not assumed to be a registered agent kind. Use only synthetic inputs/results in shared rooms. Room members see preceding members' contributions, so a room is collaboration, not independent evaluation.
