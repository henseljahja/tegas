import pathlib
import sys
import tempfile
import unittest

from load import script

guides = script("check-guides")


def check(markdown):
    with tempfile.TemporaryDirectory() as folder:
        path = pathlib.Path(folder, "guide.md")
        path.write_text(markdown, encoding="utf-8")
        return guides.check(path, sys.executable)


def block(info, text):
    return f"```{info}\n{text}\n```\n\n"


class Guides(unittest.TestCase):
    def test_the_blocks_share_one_shell_and_match_their_text(self):
        good = block("sh", "mkdir a\ncd a") + "Then:\n\n" + block("sh", "basename \"$PWD\"\nfalse") + block("text", "a")
        self.assertEqual(check(good), (2, []))

    def test_other_output_and_a_failure_are_found(self):
        count, problems = check(block("sh", "echo one") + block("text", "two") + block("sh", "false"))
        self.assertEqual((count, len(problems)), (2, 2))
        self.assertIn("guide.md:1: other output", problems[0])
        self.assertIn("ended with status 1", problems[1])

    def test_a_shell_that_stops_is_found(self):
        self.assertIn("the shell stopped", check(block("sh", "exit 0"))[1][0])

    def test_a_skipped_block_is_not_run(self):
        self.assertEqual(check(block("sh skip", "exit 9") + block("text", "x")), (0, []))


if __name__ == "__main__":
    unittest.main()
