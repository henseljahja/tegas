"""third-party-notices.py with made-up crates and packages; no cargo."""
import io
import pathlib
import tarfile
import tempfile
import unittest
import zipfile

from load import ROOT, script

notices = script("third-party-notices")
TEXTS = notices.standard_texts()
GOOD = "\ntypst 0.15.1 \n\nFont HostGrotesk \n\nFont DejaVu \nSlovak\nring \n"


class Crates(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = pathlib.Path(temp.name)

    def section(self, licence, files=()):
        for name in files:
            (self.temp / name).parent.mkdir(exist_ok=True)
            (self.temp / name).write_text(f"the text of {name}\n")
        package = {"name": "made-up", "version": "1.0.0", "license": licence,
                   "manifest_path": str(self.temp / "Cargo.toml")}
        shared = {}
        return notices.crate_section(package, TEXTS, shared), "".join(shared)

    def test_its_own_texts(self):
        section, texts = self.section("MIT", ["LICENSE-MIT", "NOTICE"])
        self.assertIn("the text of LICENSE-MIT", texts)
        self.assertIn("the text of NOTICE", texts)
        self.assertNotIn("standard text", section)

    def test_a_standard_text_when_the_crate_has_none(self):
        section, texts = self.section("MPL-2.0 OR MIT/Apache-2.0")
        self.assertIn("The standard text", section)
        self.assertIn("Permission is hereby granted", texts)

    def test_a_notice_or_the_licence_of_a_part_is_not_enough(self):
        section, texts = self.section("Apache-2.0", ["NOTICE", "part/LICENSE"])
        self.assertIn("The standard text", section)
        self.assertIn("the text of part/LICENSE", texts)

    def test_no_text_at_all_fails(self):
        for licence in ("MPL-2.0", "MIT AND MPL-2.0", "Apache-2.0 WITH LLVM-exception", None):
            with self.assertRaisesRegex(SystemExit, "made-up 1.0.0 has no licence text"):
                self.section(licence)

    def test_expressions(self):
        self.assertEqual(notices.standard("(MIT OR Apache-2.0) AND BSD-3-Clause", TEXTS), ["BSD-3-Clause", "MIT"])
        self.assertIsNone(notices.standard("(MIT OR Apache-2.0) AND Unicode-3.0", TEXTS))

    def test_every_font_of_the_repository(self):
        sections = "".join(notices.font_sections(ROOT))
        for name in ("HostGrotesk", "JetBrainsMono", "LibertinusMath", "STIXTwoText", "DejaVu"):
            self.assertIn(f"Font {name} ", sections)


class BuiltFiles(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.temp = pathlib.Path(temp.name)

    def archive(self, name, member, text=GOOD):
        path = self.temp / name
        if name.endswith((".whl", ".vsix")):
            with zipfile.ZipFile(path, "w") as archive:
                archive.writestr(member, text)
        else:
            with tarfile.open(path, "w:gz") as archive:
                info = tarfile.TarInfo(member)
                info.size = len(text)
                archive.addfile(info, io.BytesIO(text.encode()))
        return path

    def test_each_kind_of_package(self):
        notices.check([
            self.archive("a.tgz", "package/THIRD-PARTY-NOTICES.txt"),
            self.archive("a.tar.gz", "tegas-1.0.0/THIRD-PARTY-NOTICES.txt"),
            self.archive("a.whl", "tegas-1.0.0.dist-info/licenses/THIRD-PARTY-NOTICES.txt"),
            self.archive("a.vsix", "extension/THIRD-PARTY-NOTICES.txt"),
        ])

    def test_a_package_without_them_fails(self):
        for name, member in (("a.tgz", "package/LICENSE"), ("a.whl", "THIRD-PARTY-NOTICES.txt")):
            with self.assertRaisesRegex(SystemExit, "holds no"):
                notices.check([self.archive(name, member)])

    def test_a_list_without_a_known_name_fails(self):
        with self.assertRaisesRegex(SystemExit, "do not name typst"):
            notices.check([self.archive("a.tgz", "package/THIRD-PARTY-NOTICES.txt", GOOD.replace("typst", "x"))])
