"""Conformance cases for check and fmt, compared with the `tegas` command.

Set TEGAS_BIN to the command if it is not at target/debug/tegas.
"""

import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path

import tegas

ROOT = Path(__file__).resolve().parents[3]
CONFORMANCE = ROOT / "conformance"
BIN = os.environ.get("TEGAS_BIN", str(ROOT / "target/debug/tegas"))
PROFILES = {p.stem: p.read_bytes() for p in (CONFORMANCE / "profiles").glob("*.json")}
CASES = sorted(p.parent for p in CONFORMANCE.glob("cases/*/*/case.json"))
# A configuration without secret references, which every data target can say.
PLAIN = (
    "---\nformat: 1\nprofile: config@1.0\ntitle: A\n---\n\n## App {data}\n\n"
    "| Key | Type | Value |\n|---|---|---|\n| on | text | no |\n"
)

# Compose needs `services` at the root, and env takes no maps, so it has its own.
COMPOSED = (
    "---\nformat: 1\nprofile: config@1.0\ntitle: A\n---\n\n## App {data}\n\n"
    "| Key | Type | Value |\n|---|---|---|\n| services.web.image | text | web:1 |\n"
)


def command(*args, stdin=None):
    done = subprocess.run([BIN, *args], input=stdin, capture_output=True)
    return done.returncode, done.stdout


def plain(diagnostics):
    keys = ("code", "severity", "line", "column", "fix")
    return [{k: d[k] for k in keys} for d in diagnostics]


class Conformance(unittest.TestCase):
    def test_check(self):
        self.assertGreater(len(CASES), 100)
        for case in CASES:
            with self.subTest(case=case.name), tempfile.TemporaryDirectory() as folder:
                about = json.loads((case / "case.json").read_text("utf-8"))
                names = about.get("attachments", [])
                for name in names:
                    path = Path(folder, name)
                    path.parent.mkdir(parents=True, exist_ok=True)
                    path.write_bytes(b"")
                # A file system that ignores case cannot hold `a.png` and `A.png`,
                # so the command cannot be compared there.
                held = len(list(Path(folder).rglob("*.*"))) == len(names)
                args = ["check", "--format", "json", "--attachments", folder]
                args += ["--profile-dir", str(CONFORMANCE / "profiles")]
                baseline = None
                if (case / "baseline.tegas").exists():
                    baseline = (case / "baseline.tegas").read_bytes()
                    args += ["--baseline", str(case / "baseline.tegas")]
                code, out = command(*args, str(case / "input.tegas"))
                theirs = json.loads(out)
                ours = tegas.check(
                    (case / "input.tegas").read_bytes(),
                    attachments={name: b"" for name in names},
                    baseline=baseline,
                    profiles=PROFILES,
                )
                if held:
                    self.assertEqual(ours["exit-code"], code)
                    file = theirs["files"][0]
                    del file["file"]
                    self.assertEqual({k: ours[k] for k in file}, file)
                    self.assertEqual(ours["note"], theirs.get("note"))
                expected = json.loads((case / "diagnostics.json").read_text("utf-8"))
                self.assertEqual(plain(ours["diagnostics"]), plain(expected))

    def test_fmt(self):
        for case in CASES:
            with self.subTest(case=case.name):
                source = (case / "input.tegas").read_bytes()
                ours = tegas.fmt(source)
                code, out = command("fmt", "-", stdin=source)
                self.assertEqual(ours["exit-code"], code)
                self.assertEqual((ours["text"] or "").encode("utf-8"), out)
                _, report = command("fmt", "--check", "--format", "json", "-", stdin=source)
                file = json.loads(report)["files"][0]
                for key in ("changed", "refused", "diagnostics"):
                    self.assertEqual(ours[key], file[key], key)
                expected = json.loads((case / "case.json").read_text("utf-8"))["format"]
                if expected == "refused":
                    self.assertIsNone(ours["text"])
                else:
                    wanted = source
                    if expected == "changed":
                        wanted = (case / "formatted.tegas").read_bytes()
                    self.assertEqual(ours["text"].encode("utf-8"), wanted)


class Other(unittest.TestCase):
    """One run of each other operation, compared with the command."""

    sample = CONFORMANCE / "samples/config-aplikasi-id.tegas"

    def test_tree(self):
        code, out = command("tree", str(self.sample))
        ours = tegas.tree(self.sample.read_bytes())
        self.assertEqual((ours["exit-code"], ours["tree"]), (code, json.loads(out)))

    def test_export_every_target_and_import(self):
        targets = "html pdf docx xlsx md latex csv json yaml toml env properties k8s compose json-schema openapi openapi-yaml proto"
        samples = [
            self.sample,
            CONFORMANCE / "samples/api-orders-en.tegas",
            CONFORMANCE / "samples/api-stock-rpc-en.tegas",
            CONFORMANCE / "samples/config-web-kubernetes-en.tegas",
        ]
        written = {}
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        plain_file = Path(scratch.name, "plain.tegas")
        plain_file.write_text(PLAIN, "utf-8")
        composed_file = Path(scratch.name, "composed.tegas")
        composed_file.write_text(COMPOSED, "utf-8")
        for sample in [*samples, plain_file, composed_file]:
            for to in targets.split():
                with self.subTest(sample=sample.name, to=to), tempfile.TemporaryDirectory() as folder:
                    out = Path(folder, "out")
                    args = ["export", to, str(sample), "-o", str(out)]
                    record = None
                    if to == "xlsx":
                        args.append("--tables-only")
                    if to == "json-schema":
                        record = "Order"
                        args += ["--record", record]
                    code, _ = command(*args)
                    try:
                        ours = tegas.export(
                            sample.read_bytes(), to, tables_only=to == "xlsx", record=record
                        )
                    except tegas.TegasError:
                        self.assertEqual(code, 2)
                        continue
                    self.assertEqual(ours["exit-code"], code)
                    self.assertEqual(ours["output"], out.read_bytes())
                    written[to] = ours["output"]
        self.assertEqual(sorted(written), sorted(t for t in targets.split()))
        for to in ("docx", "xlsx", "md", "json", "yaml", "toml"):
            with self.subTest(imported=to), tempfile.TemporaryDirectory() as folder:
                given = Path(folder, f"in.{to}")
                given.write_bytes(written[to])
                draft = Path(folder, "draft.tegas")
                code, _ = command("import", str(given), "-o", str(draft))
                try:
                    ours = tegas.import_file(given.name, written[to])
                except tegas.TegasError:
                    self.assertEqual(code, 2)
                    continue
                self.assertEqual(code, 0)
                self.assertEqual(ours["draft"], draft.read_bytes())

    def test_verify(self):
        """Every sealed case, with its final PDF, newer files and roots."""
        seal = CONFORMANCE / "seal"
        cases = sorted((seal / "cases").iterdir())
        self.assertGreater(len(cases), 80)
        with_final = 0
        for case in cases:
            with self.subTest(case=case.name), tempfile.TemporaryDirectory() as home:
                about = json.loads((case / "case.json").read_text("utf-8"))
                sealed, trusted, keys = (seal / about[k] for k in ("sealed", "trusted", "keys"))
                args = ["verify", "--format", "json", "--home", home]
                args += ["--trusted", str(trusted), "--keys", str(keys)]
                final = None
                if about["final"]:
                    with_final += 1
                    final = (seal / about["final"]).read_bytes()
                    args.append(str(seal / about["final"]))
                args.append(str(sealed))
                newer = {}
                for path in about["others"]:
                    args += ["--newer", str(seal / path)]
                    newer[str(seal / path)] = (seal / path).read_bytes()
                roots = {}
                for kind, paths in about["roots"].items():
                    flag = "--root-emeterai" if kind == "e-meterai" else f"--root-{kind}"
                    for path in paths:
                        args += [flag, str(seal / path)]
                        roots.setdefault(kind, []).append((seal / path).read_bytes())
                for name in ("expect-author", "require-profile"):
                    if about[name] is not None:
                        args += [f"--{name}", about[name]]
                code, out = command(*args)
                ours = tegas.verify(
                    sealed.read_bytes(),
                    final_pdf=final,
                    trusted=trusted.read_bytes(),
                    keys=keys.read_bytes(),
                    newer=newer,
                    expect_author=about["expect-author"],
                    require_profile=about["require-profile"],
                    roots=roots,
                )
                self.assertEqual(ours["exit-code"], code)
                self.assertEqual(ours, json.loads(out))
        self.assertGreater(with_final, 10)

    def test_check_against_a_wrong_schema(self):
        ours = tegas.check_against("nope", "x", "a.json", "{}")
        self.assertEqual(ours["diagnostics"], [])
        self.assertTrue(ours["schema-diagnostics"])

    def test_cannot_run(self):
        with self.assertRaises(tegas.TegasError):
            tegas.export(self.sample.read_bytes(), "exe")


if __name__ == "__main__":
    unittest.main()
