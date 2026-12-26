"""A quick look that the installed Python package works. Run from the repository root."""
import pathlib

import tegas

source = pathlib.Path("conformance/samples/minutes-weekly-en.tegas").read_bytes()
assert tegas.check(source)["errors"] == 0
assert tegas.export(source, "pdf")["output"].startswith(b"%PDF")
print("the installed package checks and exports")
