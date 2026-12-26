#!/usr/bin/env python3
"""Makes the source package of the Python binding in OUTDIR.

maturin takes the crates that the binding uses, but no file that they read from
another folder of the repository, so those are added here.

Usage: scripts/python-sdist.py OUTDIR    (maturin must be in PATH)
"""
import gzip
import io
import pathlib
import subprocess
import sys
import tarfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
# Every file outside the crates that the build reads.
NEEDED = [
    "crates/tegas-cli/src/engine.rs",
    "profiles/*",
    "spec/data/*.json",
    "themes/*.json",
    "themes/SHA256SUMS",
    "themes/fonts/*",
]


def main(out):
    out = pathlib.Path(out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    subprocess.run(["maturin", "sdist", "--out", str(out)], cwd=ROOT / "bindings" / "python", check=True)
    (made,) = out.glob("*.tar.gz")
    top = made.name.removesuffix(".tar.gz")
    with tarfile.open(made) as old:
        members = [(m, old.extractfile(m).read() if m.isfile() else None) for m in old]
    with open(made, "wb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", mtime=0) as packed:
        with tarfile.open(fileobj=packed, mode="w") as new:
            for member, data in members:
                new.addfile(member, None if data is None else io.BytesIO(data))
            for pattern in NEEDED:
                files = sorted(f for f in ROOT.glob(pattern) if f.is_file())
                if not files:
                    sys.exit(f"no file matches {pattern}")
                for file in files:
                    new.add(file, f"{top}/{file.relative_to(ROOT).as_posix()}")


if __name__ == "__main__":
    main(*sys.argv[1:])
