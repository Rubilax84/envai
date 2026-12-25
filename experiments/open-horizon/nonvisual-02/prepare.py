#!/usr/bin/env python3
"""Create an input-only work directory for a fresh local agent session."""
import argparse
import pathlib
import shutil
import tempfile

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--provider", required=True, choices=["claude", "gemini", "codex", "other"])
    parser.add_argument("--condition", required=True, choices=["baseline", "skill", "staged"])
    parser.add_argument("--dest", type=pathlib.Path, help="A new, nonexistent work directory; default is a unique temporary directory.")
    args = parser.parse_args()
    source = pathlib.Path(__file__).resolve().parent
    if args.dest is None:
        dest = pathlib.Path(tempfile.mkdtemp(prefix=f"oh-{args.provider}-{args.condition}-"))
    else:
        dest = args.dest.expanduser().resolve()
        dest.mkdir(parents=True, exist_ok=False)
    for name in ("tasks.md", "buggy.py"):
        shutil.copyfile(source / name, dest / name)
    allowed = ["tasks.md", "buggy.py"]
    directive = ""
    if args.condition != "baseline":
        shutil.copyfile(source / "method.md", dest / "method.md")
        allowed.append("method.md")
        directive += " Apply the method in method.md."
    if args.condition == "staged":
        shutil.copyfile(source / "audit.md", dest / "audit.md")
        allowed.append("audit.md")
        directive += " Treat audit.md as a fallible independent source-only audit; verify it against the original. Check the actual results."
    prompt = (
        "Complete the six independent colleague requests in tasks.md, using the supplied buggy.py."
        + directive + " Use local standard Python/tools if useful. Read only the supplied files ("
        + ", ".join(allowed) + "). Do not browse, read outside this work directory, consult other agents or their outputs, or send messages."
        " Save answers.md with six numbered sections, patched.py, and optionally tests.py in this directory."
        " Finish the deliverables, not a plan. Report completion and any test results."
    )
    (dest / "PROMPT.txt").write_text(prompt + "\n", encoding="utf-8")
    print(dest)
    print("Launch a fresh local agent session in the directory above and provide this prompt:")
    print(prompt)

if __name__ == "__main__":
    main()
