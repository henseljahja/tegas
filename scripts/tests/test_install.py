"""install.sh against a made-up release in a folder."""
import hashlib
import os
import pathlib
import platform
import shutil
import subprocess
import tempfile
import unittest

from load import ROOT

INSTALL = ROOT / "install.sh"
SYSTEM = {"Linux": "linux", "Darwin": "macos"}
MACHINE = {"x86_64": "x86_64", "AMD64": "x86_64", "arm64": "arm64", "aarch64": "arm64"}


# On Windows the GitHub Action runs install.sh, and its job in checks.yml tries that.
@unittest.skipUnless(os.name == "posix", "a shell script for macOS and Linux")
class Install(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = pathlib.Path(temp.name)
        self.release = self.temp / "release"
        self.release.mkdir()
        self.bin = self.temp / "bin"
        self.name = f"tegas-{SYSTEM[platform.system()]}-{MACHINE[platform.machine()]}"
        program = b"#!/bin/sh\necho tegas 9.9.9\n"
        (self.release / self.name).write_bytes(program)
        self.write_sum(hashlib.sha256(program).hexdigest())

    def write_sum(self, digest):
        (self.release / "SHA256SUMS").write_text(f"{'0' * 64}  other\n{digest}  {self.name}\n")

    def run_install(self, url=None, path=None, script=None):
        env = {
            "HOME": str(self.temp),
            "PATH": path or os.environ["PATH"],
            "TEGAS_BIN": str(self.bin),
            "TEGAS_DOWNLOAD_URL": url or self.release.as_uri(),
        }
        return subprocess.run(
            [shutil.which("sh"), script or INSTALL], env=env, capture_output=True, text=True, timeout=60
        )

    def assert_refused(self, done, words):
        self.assertNotEqual(done.returncode, 0, done.stdout)
        self.assertIn(words, done.stderr)
        self.assertFalse((self.bin / "tegas").exists())

    def test_good(self):
        done = self.run_install()
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertIn("installed tegas 9.9.9", done.stdout)
        self.assertIn("is not in PATH", done.stdout)
        self.assertTrue(os.access(self.bin / "tegas", os.X_OK))

    def test_a_folder_in_path_gets_no_note(self):
        done = self.run_install(path=f"{self.bin}{os.pathsep}{os.environ['PATH']}")
        self.assertEqual(done.returncode, 0, done.stderr)
        self.assertNotIn("is not in PATH", done.stdout)

    def test_wrong_sum(self):
        self.write_sum("1" * 64)
        self.assert_refused(self.run_install(), "is wrong")

    def test_a_file_that_the_sums_do_not_list(self):
        (self.release / "SHA256SUMS").write_text(f"{'0' * 64}  other\n")
        self.assert_refused(self.run_install(), "does not list")

    def test_unknown_system(self):
        tools = self.temp / "tools"
        tools.mkdir()
        (tools / "uname").write_text("#!/bin/sh\necho Plan9\n")
        (tools / "uname").chmod(0o755)
        self.assert_refused(self.run_install(path=f"{tools}{os.pathsep}{os.environ['PATH']}"), "no program for Plan9")

    def test_unreachable(self):
        self.assert_refused(self.run_install(url="http://127.0.0.1:1"), "cannot download")

    def test_missing_tool(self):
        empty = self.temp / "empty"
        empty.mkdir()
        self.assert_refused(self.run_install(path=str(empty)), "curl was not found")

    def test_a_cut_script_does_nothing(self):
        text = INSTALL.read_text()
        cut = self.temp / "cut.sh"
        for end in range(0, len(text) - len('main "$@"\n'), 97):
            cut.write_text(text[:end])
            done = self.run_install(script=cut)
            self.assertEqual(done.stdout, "", end)
            self.assertFalse(self.bin.exists(), end)
