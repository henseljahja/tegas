#!/usr/bin/env python3
"""Runs the commands of docs/guides, so that a guide cannot go stale.

    scripts/check-guides.py target/debug/tegas

Each guide runs in one shell, in an empty folder that holds
`conformance/samples` as a clone does. A `text` block that is the next block
after a `sh` block is its expected output. Without one, the block must end
with status 0. A fence `sh skip` is not run: it needs a login, the network or
a person. The word `skip` does not show on a page.
"""
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
FENCE = re.compile(r"^```([^\n]*)\n(.*?)^```$", re.M | re.S)
END = "\x1e"


def steps(markdown):
    """The `sh` blocks to run, each with its line and its expected output."""
    blocks = list(FENCE.finditer(markdown))
    for block, after in zip(blocks, blocks[1:] + [None]):
        if block[1] == "sh":
            line = markdown.count("\n", 0, block.start()) + 1
            yield line, block[2], after[2] if after and after[1] == "text" else None


def tidy(text):
    return "\n".join(line.rstrip() for line in text.strip("\n").split("\n"))


def check(path, program):
    """The number of blocks run in one guide, and what went wrong."""
    found = list(steps(path.read_text(encoding="utf-8")))
    script = "".join(f"{{\n{code}}} 2>&1\nprintf '\\036%s\\036' \"$?\"\n" for _, code, _ in found)
    with tempfile.TemporaryDirectory() as folder:
        shutil.copytree(ROOT / "conformance/samples", pathlib.Path(folder, "conformance/samples"))
        env = dict(os.environ, TEGAS_HOME=str(pathlib.Path(folder, ".tegas")),
                   PATH=str(pathlib.Path(program).resolve().parent) + os.pathsep + os.environ["PATH"],
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                   GIT_AUTHOR_NAME="Guide", GIT_AUTHOR_EMAIL="guide@client.example",
                   GIT_COMMITTER_NAME="Guide", GIT_COMMITTER_EMAIL="guide@client.example")
        done = subprocess.run(["sh", "-c", script], cwd=folder, env=env, capture_output=True,
                              encoding="utf-8", errors="replace", timeout=600)
    parts = done.stdout.split(END)
    problems = []
    for number, (line, _, expected) in enumerate(found):
        where = f"{path.name}:{line}"
        if 2 * number + 1 >= len(parts):
            problems.append(f"{where}: the shell stopped here\n{done.stderr}")
            break
        output, status = parts[2 * number], parts[2 * number + 1]
        if expected is None and status != "0":
            problems.append(f"{where}: ended with status {status}\n{output}")
        elif expected is not None and tidy(output) != tidy(expected):
            problems.append(f"{where}: other output\n--- the guide\n{tidy(expected)}\n--- now\n{tidy(output)}")
    return len(found), problems


def main():
    if len(sys.argv) != 2 or not shutil.which(sys.argv[1]):
        sys.exit("usage: scripts/check-guides.py PATH/TO/tegas")
    total, problems = 0, []
    for path in sorted((ROOT / "docs/guides").glob("*.md")):
        count, wrong = check(path, shutil.which(sys.argv[1]))
        total += count
        problems += wrong
    print("\n\n".join(problems + [f"guides: {total} blocks run, {len(problems)} wrong"]))
    sys.exit(1 if problems or not total else 0)


if __name__ == "__main__":
    main()
