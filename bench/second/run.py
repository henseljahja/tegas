#!/usr/bin/env python3
"""The second test: make one folder for each document, and score the documents. See README.md.

    python3 bench/second/run.py folders ROOT TEGAS MODEL MODEL    ROOT is outside the repository
    python3 bench/second/run.py score ROOT [--details FILE]

The documents are read and scored by ../score.py, unchanged, with the briefs and keys of this folder.
"""
import json
import pathlib
import shutil
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
import score  # noqa: E402

score.HERE = HERE  # score_text reads tasks/ and keys/ from here
TASKS = [f"{n:02}" for n in range(1, 9)]
RUNS, MODELS = 3, 2
GUIDES = {"A": HERE.parent / "guides" / "A.md", "C1": HERE.parent / "guides" / "C.md",
          "C2": HERE.parents[1] / "skills" / "tegas" / "SKILL.md"}
SUFFIX = {"A": ".md", "C1": ".tegas", "C2": ".tegas"}


def folders(root, program, models):
    for run in range(1, RUNS + 1):
        for model in models:
            for arm, guide in GUIDES.items():
                for task in TASKS:
                    folder = root / str(run) / model / arm / task
                    folder.mkdir(parents=True)  # never writes over an earlier run
                    shutil.copy(guide, folder / "guide.md")
                    shutil.copy(HERE / "extra.md", folder / "extra.md")
                    shutil.copy(HERE / "tasks" / task / "brief.txt", folder / "brief.txt")
                    files = HERE / "tasks" / task / "attachments"
                    if files.is_dir():
                        shutil.copytree(files, folder / "attachments")
                    if arm != "A":
                        shutil.copy(program, folder / "tegas")
    print(f"{RUNS * len(models) * len(GUIDES) * len(TASKS)} folders in {root}")


def verdict(results):
    """The two rules, from rows of (arm, task, errors)."""
    arms = dict.fromkeys(GUIDES, 0)
    tasks = {}
    for arm, task, number in results:
        arms[arm] += number
        tasks[arm, task] = tasks.get((arm, task), 0) + number
    fewer = sum(tasks["C2", task] < tasks["C1", task] for task in TASKS)
    more = sum(tasks["C2", task] > tasks["C1", task] for task in TASKS)
    helps = arms["C1"] > 0 and 4 * arms["C2"] <= 3 * arms["C1"] and fewer > more
    return arms, fewer, more, helps, arms["C2"] <= arms["A"]


def score_runs(root, details=None):
    models = sorted({path.name for run in range(1, RUNS + 1) for path in (root / str(run)).glob("*") if path.is_dir()})
    every = []
    for run in range(1, RUNS + 1):
        for model in models:
            for arm, suffix in SUFFIX.items():
                for task in TASKS:
                    path = root / str(run) / model / arm / task / f"document{suffix}"
                    text = path.read_text(encoding="utf-8", errors="replace") if path.is_file() else ""  # missing is empty
                    every.append({"run": run, "model": model, "arm": arm, "missing": not path.is_file(),
                                  **score.score_text(task, text, suffix)})
    if details:
        details.write_text(json.dumps(every, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    for group in ("model", "run", "task"):
        print(f"\n{group:24} " + " ".join(f"{arm:>5}" for arm in GUIDES))
        for value in sorted({one[group] for one in every}):
            sums = [sum(one["total"] for one in every if one[group] == value and one["arm"] == arm) for arm in GUIDES]
            print(f"{value!s:24} " + " ".join(f"{number:5}" for number in sums))
    print("\nkind of error            " + " ".join(f"{arm:>5}" for arm in GUIDES))
    for kind in score.KINDS_OF_ERROR:
        print(f"{kind:24} " + " ".join(f"{sum(o['counts'][kind] for o in every if o['arm'] == arm):5}" for arm in GUIDES))
    print(f"\nmissing documents: {sum(one['missing'] for one in every)}")
    if len(models) != MODELS:
        print(f"NO RESULT: {MODELS} models are needed. There are {len(models)}.")
        return 2
    arms, fewer, more, helps, level = verdict([(one["arm"], one["task"], one["total"]) for one in every])
    print(f"A {arms['A']}, C1 {arms['C1']}, C2 {arms['C2']}. Tasks where C2 has fewer errors than C1: {fewer}, more: {more}.")
    print(f"Rule 1, the new guide lowers the errors of Tegas: {'YES' if helps else 'NO'}")
    print(f"Rule 2, Tegas with the new guide has no more errors than Markdown: {'YES' if level else 'NO'}")
    return 0


def main(arguments):
    if len(arguments) == 3 + MODELS and arguments[0] == "folders":
        folders(pathlib.Path(arguments[1]), pathlib.Path(arguments[2]), arguments[3:])
        return 0
    if len(arguments) in (2, 4) and arguments[0] == "score":
        return score_runs(pathlib.Path(arguments[1]), pathlib.Path(arguments[3]) if len(arguments) == 4 else None)
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
