"""Runs verify.py over every case in conformance/seal.

verify.py has no document engine, so for each case the expected codes are
adjusted by the fixed rules below, and nothing else. Every case is run.
"""

import json
import pathlib
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
SEAL = HERE.parent / "seal"

# Codes that need the engine or the list of released engines. Never given here.
ENGINE = {"S3001", "S3006", "S3008", "S3009", "S7005"}
# Only the signature page differs from what the engine makes, so S7002 needs it.
REBUILT = {"final-of-another-file", "final-signature-page-changed"}
# Fields whose expected value needs the engine.
NEEDS_ENGINE = {"pdf-matches-source", "final-pdf", "unused-attachments"}


def expected_here(name, case, expected):
    codes = [c for c in expected["codes"] if c not in ENGINE]
    if name in REBUILT:
        codes.remove("S7002")
    # No statement was read after S1001 to S1009 and S2001 to S2004.
    stopped = any(c[:3] == "S10" and c < "S1010" or c[:3] == "S20" and c < "S2005" for c in codes)
    if not stopped:
        if "S3007" not in codes:
            codes.append("S3007")
        if case["final"] and not {"S7002", "S7003", "S7004"} & set(codes):
            codes.append("S7004")
    return sorted(codes)


def differs(name, case, expected, got):
    codes = sorted(p["code"] for p in got["problems"])
    want = expected_here(name, case, expected)
    if codes != want:
        yield f"codes {codes}, expected {want}"
    for field, value in expected["fields"].items():
        if field in NEEDS_ENGINE:
            continue
        have = got[field]
        if field == "profile":
            have, value = (({k: v for k, v in x.items() if k != "rules"}) for x in (have, value))
        elif field == "certified" and value == "not-checked" and name in REBUILT:
            continue
        elif isinstance(value, dict):
            have = {k: have[k] for k in value}
        elif field in ("author", "signers", "unconfirmed") and value:
            have = [{k: item[k] for k in wanted} for item, wanted in zip(have, value, strict=True)]
        if have != value:
            yield f"{field} is {have!r}, expected {value!r}"


def run(case):
    args = [sys.executable, HERE / "verify.py", "--now", case["now"]]
    args += ["--trusted", SEAL / case["trusted"], "--keys", SEAL / case["keys"]]
    if case["final"]:
        args += ["--final", SEAL / case["final"]]
    for other in case["others"]:
        args += ["--newer", SEAL / other]
    for name in ("expect-author", "require-profile"):
        if case[name]:
            args += [f"--{name}", case[name]]
    for kind, paths in case["roots"].items():
        for path in paths:
            args += [f"--root-{kind.replace('-', '')}", SEAL / path]
    done = subprocess.run([*args, SEAL / case["sealed"]], capture_output=True, text=True, timeout=120)
    return done.returncode, json.loads(done.stdout)


def main():
    folders = sorted((SEAL / "cases").iterdir())
    faults = adjusted = 0
    for folder in folders:
        case = json.loads((folder / "case.json").read_text(encoding="utf-8"))
        expected = json.loads((folder / "expected.json").read_text(encoding="utf-8"))
        status, got = run(case)
        adjusted += expected_here(folder.name, case, expected) != sorted(expected["codes"])
        found = list(differs(folder.name, case, expected, got))
        # 1 if something failed, else 3. A full pass (0) is never right here.
        failed = any(p["result"] == "failed" for p in got["problems"])
        if status != (1 if failed else 3) or (expected["exit-code"] == 1 and not failed
                                              and folder.name not in REBUILT
                                              and not set(expected["codes"]) & ENGINE):
            found.append(f"exit code {status}, the case expects {expected['exit-code']}")
        for text in found:
            print(f"{folder.name}: {text}")
        faults += bool(found)
    print(f"{len(folders)} cases, {faults} differ, {adjusted} with other codes for lack of a document engine.")
    return 1 if faults or not folders else 0


if __name__ == "__main__":
    sys.exit(main())
