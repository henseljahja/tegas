#!/usr/bin/env python3
"""Runs the commands of docs/guides and compares their output, to find a guide
that went stale. It finds that only when it is run, and not in `sh skip` blocks.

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
    # A guide says `python3`, a name that Windows may lack: use this Python.
    script = 'python3() { "$GUIDE_PYTHON" "$@"; }\n'
    script += "".join(f"{{\n{code}}} 2>&1\nprintf '\\036%s\\036' \"$?\"\n" for _, code, _ in found)
    with tempfile.TemporaryDirectory() as folder:
        shutil.copytree(ROOT / "conformance/samples", pathlib.Path(folder, "conformance/samples"))
        # From a file: Windows can change the quotes of a long argument.
        pathlib.Path(folder, "guide.sh").write_bytes(script.encode())
        env = dict(os.environ, GUIDE_PYTHON=sys.executable, TEGAS_HOME=str(pathlib.Path(folder, ".tegas")),
                   PATH=str(pathlib.Path(program).resolve().parent) + os.pathsep + os.environ["PATH"],
                   GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                   GIT_AUTHOR_NAME="Guide", GIT_AUTHOR_EMAIL="guide@client.example",
                   GIT_COMMITTER_NAME="Guide", GIT_COMMITTER_EMAIL="guide@client.example")
        done = subprocess.run([shutil.which("sh") or "sh", "guide.sh"], cwd=folder, env=env, capture_output=True,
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
    sys.stdout.reconfigure(errors="replace")  # A Windows console lacks letters.
    # Before Python 3.12, `which` does not add `.exe` to a path on Windows.
    program = len(sys.argv) == 2 and (shutil.which(sys.argv[1]) or shutil.which(sys.argv[1] + ".exe"))
    if not program:
        sys.exit("usage: scripts/check-guides.py PATH/TO/tegas")
    total, problems = 0, []
    for path in sorted((ROOT / "docs/guides").glob("*.md")):
        count, wrong = check(path, program)
        total += count
        problems += wrong
    print("\n\n".join(problems + [f"guides: {total} blocks run, {len(problems)} wrong"]))
    sys.exit(1 if problems or not total else 0)


if __name__ == "__main__":
    main()
