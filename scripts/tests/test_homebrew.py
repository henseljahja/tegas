import unittest

from load import script

homebrew = script("homebrew-formula")
NAMES = ["tegas-macos-arm64", "tegas-macos-x86_64", "tegas-linux-arm64", "tegas-linux-x86_64"]
SUMS = "".join(f"{str(at) * 64}  {name}\n" for at, name in enumerate(NAMES, 1))


class Formula(unittest.TestCase):
    def test_every_system_gets_its_file_and_sum(self):
        text = homebrew.formula("9.8.7", SUMS + f"{'f' * 64}  tegas-windows-x86_64.exe\n")
        for at, name in enumerate(NAMES, 1):
            self.assertIn(f'/v9.8.7/{name}"\n      sha256 "{str(at) * 64}"', text)
        self.assertIn("test do", text)
        self.assertNotIn("windows", text)

    def test_a_missing_sum_stops(self):
        with self.assertRaises(SystemExit):
            homebrew.formula("9.8.7", SUMS.replace("tegas-linux-arm64", "other"))

    def test_a_version_is_digits_only(self):
        with self.assertRaises(SystemExit):
            homebrew.formula('1"; system "x', SUMS)
