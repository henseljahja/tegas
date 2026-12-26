"""action-check.sh, the script of action.yml, with a made-up `tegas`."""
import os
import pathlib
import shutil
import subprocess
import tempfile
import unittest

from load import ROOT


# On Windows the job of the action in checks.yml tries the script.
@unittest.skipUnless(os.name == "posix", "a made-up program as a shell script")
class Action(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = pathlib.Path(temp.name)
        self.repo = self.temp / "repo"
        self.repo.mkdir()
        subprocess.run(["git", "init", "-q", self.repo], check=True)
        (self.repo / "a.tegas").write_text("x\n")
        (self.temp / "tegas").write_text('#!/bin/sh\necho \'{"files":[]}\'\n')
        (self.temp / "tegas").chmod(0o755)

    def check(self, files):
        env = {"PATH": os.environ["PATH"], "TEGAS_BIN": str(self.temp), "FILES": files}
        return subprocess.run(
            [shutil.which("bash"), ROOT / "scripts" / "action-check.sh"],
            cwd=self.repo, env=env, capture_output=True, text=True, timeout=60,
        )

    def test_matching_files_pass(self):
        done = self.check("**/*.tegas")
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)

    def test_no_file(self):
        done = self.check("*.none")
        self.assertEqual(done.returncode, 1)
        self.assertIn("no file matches", done.stdout)

    def test_a_pattern_that_git_refuses_fails_though_another_matches(self):
        done = self.check("*.tegas\n../*.tegas")
        self.assertEqual(done.returncode, 2, done.stdout + done.stderr)
        self.assertIn("git cannot use the pattern", done.stdout)

    def test_a_pattern_is_not_run(self):
        self.check("$(touch ran)")
        self.assertFalse((self.repo / "ran").exists())
