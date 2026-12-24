import datetime
import io
import json
import pathlib
import subprocess
import tempfile
import unittest
from unittest import mock

from load import script

keys = script("check-keys")
GOOGLE = "https://accounts.google.com"
NOW = keys.to_time("2026-12-25T03:17:00Z")
SEEN = "2026-12-24T03:17:00Z"
RUN = "2026-12-25T03:17:00Z"


def key(kid, **changes):
    record = {
        "issuer": GOOGLE, "kid": kid, "alg": "RS256", "n": f"n-{kid}", "e": "AQAB",
        "first-seen": SEEN, "last-seen": SEEN, "not-seen-at": None, "gone-at": None,
        "source": "provider",
    }
    record.update({name.replace("_", "-"): value for name, value in changes.items()})
    return record


def text(*records):
    return json.dumps({"key-list-version": 1, "keys": list(records)}, indent=2).encode() + b"\n"


def new_key(kid, **changes):
    return key(kid, **{"first_seen": RUN, "last_seen": RUN, "not_seen_at": SEEN, **changes})


class Step(unittest.TestCase):
    def good(self, old, new):
        keys.check_step(text(*old), text(*new), NOW)

    def bad(self, old, new):
        with self.assertRaises(keys.Wrong):
            keys.check_step(text(*old), text(*new), NOW)

    def test_a_usual_day(self):
        self.good([key("a"), key("b")],
                  [key("a", last_seen=RUN), key("b", gone_at=RUN), new_key("c")])

    def test_a_planted_key_without_a_start(self):
        self.bad([key("a")], [key("a", last_seen=RUN), new_key("x", not_seen_at=None)])

    def test_a_planted_key_with_an_old_first_seen(self):
        self.bad([key("a")], [key("a", last_seen=RUN), new_key("x", first_seen="2020-01-01T00:00:00Z")])

    def test_a_removed_or_changed_key(self):
        self.bad([key("a"), key("b")], [key("a", last_seen=RUN)])
        self.bad([key("a")], [key("a", last_seen=RUN, n="other")])
        self.bad([key("a")], [key("a", last_seen=RUN, not_seen_at="2020-01-01T00:00:00Z")])

    def test_a_time_that_is_not_this_run(self):
        self.bad([key("a")], [key("a", last_seen="2027-12-25T03:17:00Z")])
        self.bad([key("a")], [key("a", gone_at="2026-12-24T04:00:00Z")])

    def test_another_issuer_or_source_or_member(self):
        for change in ({"issuer": "https://login.example"}, {"source": "published"}, {"extra": 1}):
            self.bad([key("a")], [key("a", last_seen=RUN), new_key("c", **change)])

    def test_a_member_written_twice(self):
        twice = text(key("a")).replace(b'"kid": "a",', b'"kid": "z", "kid": "a",')
        with self.assertRaises(keys.Wrong):
            keys.check_step(text(key("a")), twice, NOW)


class Google(unittest.TestCase):
    served = {"keys": [{"kid": "a", "n": "n-a", "e": "AQAB"}]}

    def test_a_key_google_does_not_serve(self):
        old = text(key("a"))
        keys.check_served(old, text(key("a", last_seen=RUN)), self.served)
        with self.assertRaises(keys.Wrong):
            keys.check_served(old, text(key("a", last_seen=RUN), new_key("x")), self.served)
        with self.assertRaises(keys.Wrong):
            keys.check_served(old, text(key("a", gone_at=RUN)), self.served)


class Repository(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.root = pathlib.Path(folder.name)
        (self.root / "keys").mkdir()
        self.git("init", "-q", "-b", "main")

    def git(self, *args):
        return subprocess.run(["git", "-C", str(self.root), *args], check=True,
                              capture_output=True, text=True).stdout.strip()

    def commit(self, author, *records):
        (self.root / keys.LIST).write_bytes(text(*records))
        self.git("add", "-A")
        self.git("-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q",
                 "--allow-empty", "-m", "x", f"--author={author} <t@example.com>")
        return self.git("rev-parse", "HEAD")

    def test_a_change_by_a_person_is_refused(self):
        base = self.commit("A Person", key("a"))
        keys.check_unchanged(self.root, base)
        self.commit(keys.BOT, key("a"), key("x"))
        with self.assertRaises(keys.Wrong):
            keys.check_unchanged(self.root, base)

    def test_the_commit_step_pushes_only_the_checked_list(self):
        self.commit("A Person", key("a"))
        remote = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(remote.cleanup)
        self.git("init", "-q", "--bare", "-b", "main", remote.name)
        self.git("config", "core.autocrlf", "false")
        self.git("remote", "add", "origin", remote.name)
        self.git("push", "-q", "origin", "main")
        now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        collected = self.root.parent / f"{self.root.name}.collected"
        self.addCleanup(collected.unlink, missing_ok=True)

        def served(*_, **__):
            return io.BytesIO(json.dumps(Google.served).encode())

        with mock.patch("urllib.request.urlopen", served):
            collected.write_bytes(text(key("a"), new_key("x", first_seen=now, last_seen=now)))
            with self.assertRaises(keys.Wrong):
                keys.commit(self.root, collected)
            collected.write_bytes(text(key("a", last_seen=now)))
            keys.commit(self.root, collected)
        self.assertEqual(self.git("--git-dir", remote.name, "log", "-1", "--format=%an", "main"), keys.BOT)
        self.assertEqual(self.git("--git-dir", remote.name, "show", f"main:{keys.LIST}").encode() + b"\n",
                         collected.read_bytes())

    def test_a_key_planted_on_main_during_the_run(self):
        many = [key(kid) for kid in ("a", "b", "c", "d")]
        checked_out = self.commit("A Person", *many)
        remote = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(remote.cleanup)
        self.git("init", "-q", "--bare", "-b", "main", remote.name)
        self.git("config", "core.autocrlf", "false")
        self.git("remote", "add", "origin", remote.name)
        planted = self.commit("A Person", *many, key("x"))
        self.git("push", "-q", "origin", "main")
        self.git("reset", "-q", "--hard", checked_out)
        now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        collected = self.root.parent / f"{self.root.name}.collected"
        self.addCleanup(collected.unlink, missing_ok=True)
        collected.write_bytes(text(key("a", last_seen=now), *many[1:]))

        def served(*_, **__):
            return io.BytesIO(json.dumps(Google.served).encode())

        with mock.patch("urllib.request.urlopen", served), self.assertRaisesRegex(keys.Wrong, "during this run"):
            keys.commit(self.root, collected)
        self.assertEqual(self.git("--git-dir", remote.name, "rev-parse", "main"), planted)

    def test_a_gone_key_that_the_job_never_saw(self):
        self.commit(keys.BOT, key("a"))
        self.commit("A Person", key("a"), key("x"))
        before = text(key("a"), key("x"))
        keys.check_gone(self.root, before, text(key("a", gone_at=RUN), key("x")))
        with self.assertRaises(keys.Wrong):
            keys.check_gone(self.root, before, text(key("a"), key("x", gone_at=RUN)))


if __name__ == "__main__":
    unittest.main()
