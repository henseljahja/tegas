import pathlib
import re
import tomllib
import unittest

from load import ROOT, script

WORKFLOWS = ROOT / ".github" / "workflows"


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


# The one command of a project tool that a job with write access may run: it
# uploads a file that another job checked, and runs no script.
UPLOAD = "npm publish ./dist/*.tgz --access public --provenance --ignore-scripts"


def jobs(name):
    body = read(f".github/workflows/{name}").split("\njobs:\n", 1)[1]
    parts = re.split(r"^  ([a-z][a-z0-9-]*):\n", body, flags=re.M)
    return dict(zip(parts[1::2], parts[2::2]))


class Workflows(unittest.TestCase):
    def test_a_job_that_can_write_runs_no_project_build(self):
        for path in WORKFLOWS.glob("*.yml"):
            for name, body in jobs(path.name).items():
                if ": write" in body:
                    body = body.replace(UPLOAD, "")
                    self.assertIsNone(re.search(r"cargo|target/|npm |scripts/.*\.sh", body), f"{path.name} {name}")

    def test_only_the_key_commit_keeps_the_token(self):
        for path in WORKFLOWS.glob("*.yml"):
            for name, body in jobs(path.name).items():
                checkouts = body.count("actions/checkout@")
                kept = checkouts - body.count("persist-credentials: false")
                self.assertEqual(kept, 1 if (path.name, name) == ("keys.yml", "commit") else 0, f"{path.name} {name}")

    def test_actions_are_pinned(self):
        for path in WORKFLOWS.glob("*.yml"):
            for use in re.findall(r"uses: (\S+)", path.read_text(encoding="utf-8")):
                self.assertTrue(use.startswith("./") or re.search(r"@[0-9a-f]{40}$", use), use)

    def test_a_release_is_gated_and_attested(self):
        release = jobs("release.yml")
        self.assertIn("check-release.py", release["gate"])
        self.assertIn("uses: ./.github/workflows/checks.yml", release["checks"])
        self.assertIn("needs: [gate, checks]", release["build"])
        self.assertIn("attest-build-provenance@", release["attest"])
        self.assertIn("needs: attest", release["draft"])

    def test_publishing_sends_the_files_of_a_release_and_builds_nothing(self):
        text = read(".github/workflows/publish.yml")
        self.assertIn("types: [published]", text)
        self.assertNotIn("actions/checkout@", text)
        publish = jobs("publish.yml")
        self.assertIn("gh attestation verify", publish["files"])
        self.assertIn(UPLOAD, publish["npm"])
        for name in ("npm", "pypi"):
            self.assertIn("needs: files", publish[name])
            self.assertIn(f"environment: {name}", publish[name])

    def test_checks_run_weekly_and_main_is_not_cancelled(self):
        text = read(".github/workflows/checks.yml")
        self.assertIn("schedule:", text)
        self.assertIn("workflow_call:", text)
        self.assertIn("cancel-in-progress: ${{ github.ref != 'refs/heads/main' }}", text)
        for name, body in jobs("checks.yml").items():
            if name not in ("dependencies", "same-bytes"):
                self.assertIn("github.event_name != 'schedule'", body, name)

    def test_the_compiler_is_an_exact_version(self):
        channel = tomllib.loads(read("rust-toolchain.toml"))["toolchain"]["channel"]
        self.assertRegex(channel, r"^\d+\.\d+\.\d+$")


class Release(unittest.TestCase):
    def test_the_tag_must_be_the_version(self):
        release = script("check-release")
        version = tomllib.loads(read("Cargo.toml"))["workspace"]["package"]["version"]
        release.check_tag(ROOT, f"v{version}")
        with self.assertRaises(SystemExit):
            release.check_tag(ROOT, "v999.0.0")


class Licences(unittest.TestCase):
    def check(self, name, licence, dev=True):
        lock = {"packages": {"": {}, f"node_modules/{name}": {"license": licence, "dev": dev}}}
        return script("check-npm-licences").refused(lock, {"MIT", "Apache-2.0"})

    def test_rules(self):
        self.assertEqual(self.check("a", "MIT"), [])
        self.assertEqual(self.check("a", "(GPL-3.0 OR MIT)"), [])
        self.assertEqual(self.check("@fontsource/x", "OFL-1.1"), [])
        self.assertEqual(self.check("lightningcss-linux-x64-gnu", "MPL-2.0"), [])
        for case in (("a", "GPL-3.0"), ("a", None), ("a", "MIT AND GPL-3.0"), ("a", "OFL-1.1"),
                     ("a", "MPL-2.0"), ("lightningcss", "MPL-2.0", False)):
            self.assertTrue(self.check(*case), case)


class IgnoredAdvisories(unittest.TestCase):
    """deny.toml ignores two quick-xml advisories only while these hold."""

    def test_no_document_reaches_the_citation_style_reader(self):
        ignored = tomllib.loads(read("deny.toml"))["advisories"].get("ignore", [])
        self.assertEqual({i["id"] for i in ignored}, {"RUSTSEC-2026-0194", "RUSTSEC-2026-0195"})
        template = re.sub(r"^\s*//.*$", "", read("crates/tegas-render/src/template.typ"), flags=re.M)
        self.assertIsNone(re.search(r"bibliography|\bcite\b|\beval\(", template))
        world = read("crates/tegas-render/src/pdf.rs")
        self.assertRegex(world, r"fn file\(&self, _: FileId\) -> FileResult<Bytes> \{\s*Err\(FileError::AccessDenied\)")


if __name__ == "__main__":
    unittest.main()
