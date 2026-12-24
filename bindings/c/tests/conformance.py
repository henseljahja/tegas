#!/usr/bin/env python3
"""Conformance cases for check and fmt through the C ABI, loaded with ctypes,
compared with the `tegas` command.

    python3 conformance.py path/to/libtegas_c.dylib path/to/tegas
"""

import base64
import ctypes
import json
import subprocess
import sys
import tempfile
from pathlib import Path

CONFORMANCE = Path(__file__).resolve().parents[3] / "conformance"

library = ctypes.CDLL(sys.argv[1])
library.tegas_call.argtypes = [ctypes.c_char_p, ctypes.c_size_t]
library.tegas_call.restype = ctypes.c_uint64
library.tegas_answer.argtypes = [ctypes.c_uint64, ctypes.POINTER(ctypes.c_size_t)]
library.tegas_answer.restype = ctypes.c_void_p
library.tegas_free.argtypes = [ctypes.c_uint64]
library.tegas_free.restype = ctypes.c_int32


def call(**request):
    text = json.dumps(request).encode()
    number = library.tegas_call(text, len(text))
    length = ctypes.c_size_t()
    pointer = library.tegas_answer(number, ctypes.byref(length))
    answer = json.loads(ctypes.string_at(pointer, length.value))
    assert library.tegas_free(number) == 1
    return answer


def command(*args, stdin=None):
    done = subprocess.run([sys.argv[2], *args], input=stdin, capture_output=True)
    return done.returncode, done.stdout


def encode(data):
    return base64.b64encode(data).decode()


profiles = {p.stem: encode(p.read_bytes()) for p in (CONFORMANCE / "profiles").glob("*.json")}
# This case hands the checker a list with a file that the document does not
# name, `A.png` beside `a.png`. Neither the command nor this library passes such a
# file on, so here it is compared with the command alone. The tests of
# tegas-core hold the checker to its expected result.
CHECKER_LIST = "T1704-bad-case"
cases = sorted(p.parent for p in CONFORMANCE.glob("cases/*/*/case.json"))
assert len(cases) > 100
for case in cases:
    about = json.loads((case / "case.json").read_text("utf-8"))
    source = (case / "input.tegas").read_bytes()
    names = about.get("attachments", [])
    with tempfile.TemporaryDirectory() as folder:
        for name in names:
            Path(folder, name).parent.mkdir(parents=True, exist_ok=True)
            Path(folder, name).write_bytes(b"")
        args = ["check", "--format", "json", "--attachments", folder]
        args += ["--profile-dir", str(CONFORMANCE / "profiles")]
        request = dict(op="check", document=encode(source), profiles=profiles)
        request["attachments"] = {name: "" for name in names}
        if (case / "baseline.tegas").exists():
            args += ["--baseline", str(case / "baseline.tegas")]
            request["baseline"] = encode((case / "baseline.tegas").read_bytes())
        code, out = command(*args, str(case / "input.tegas"))
    ours = call(**request)
    report = json.loads(out)["files"][0]
    del report["file"]
    assert ours["exit-code"] == code, case
    assert {k: ours[k] for k in report} == report, case
    if case.name != CHECKER_LIST:
        expected = json.loads((case / "diagnostics.json").read_text("utf-8"))
        keys = ("code", "severity", "line", "column", "fix")
        assert [[d[k] for k in keys] for d in ours["diagnostics"]] == [
            [d[k] for k in keys] for d in expected
        ], case

    ours = call(op="fmt", document=encode(source))
    code, out = command("fmt", "-", stdin=source)
    assert ours["exit-code"] == code, case
    assert (ours["text"] or "").encode() == out, case
    if about["format"] == "changed":
        assert out == (case / "formatted.tegas").read_bytes(), case
    elif about["format"] == "unchanged":
        assert out == source, case
    else:
        assert ours["refused"], case

print(f"{len(cases)} cases: check and fmt agree with the command and the expected files")
