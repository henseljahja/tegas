"""Writes SHA-256 sums of a folder, or compares the sum files of several systems.

write FOLDER FILE      sums of every file in FOLDER, and check that no sample is missing
compare FILE FILE...   fail unless all the files are the same
"""
import hashlib
import json
import pathlib
import sys


def write(folder, out):
    files = sorted(pathlib.Path(folder).iterdir())
    samples = json.loads(pathlib.Path("conformance/samples/samples.json").read_bytes())
    wanted = {s["file"].removesuffix(".tegas") + ".pdf" for s in samples}
    missing = wanted - {f.name for f in files}
    if missing or "signature-page.pdf" not in {f.name for f in files}:
        sys.exit(f"missing outputs: {sorted(missing)}. Add new samples to "
                 "crates/tegas-render/tests/common/cases.rs")
    lines = [f"{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}\n" for f in files]
    pathlib.Path(out).write_bytes("".join(lines).encode())
    print("".join(lines), end="")


def compare(paths):
    if len(paths) < 2:
        sys.exit("nothing to compare")
    sums = {}
    for path in paths:
        for line in pathlib.Path(path).read_text().splitlines():
            digest, name = line.split("  ", 1)
            sums.setdefault(name, {})[path] = digest
    bad = [n for n, by in sums.items() if len(by) != len(paths) or len(set(by.values())) != 1]
    for name in bad:
        print(f"DIFFERS: {name}: {sums[name]}")
    if bad or not sums:
        sys.exit(1)
    print(f"{len(sums)} outputs are the same on {len(paths)} systems")


if sys.argv[1] == "write":
    write(sys.argv[2], sys.argv[3])
else:
    compare(sys.argv[2:])
