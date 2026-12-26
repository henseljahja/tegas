#!/usr/bin/env python3
"""The notices of everything of other people that a Tegas program or package holds.

Usage: scripts/third-party-notices.py OUT [--web]   writes the notices to OUT.
       scripts/third-party-notices.py --check FILE...
                                  fails unless every built file holds them.

One file for every program and package: the crates of all of them together, on
all the systems that a release is for. `--web` adds the npm packages whose files
are part of the web pages. It fails when a crate has no licence text and there is
no standard text for its licence, so that nothing is left out without a word.
"""
import json
import pathlib
import re
import subprocess
import sys
import tarfile
import zipfile
import zlib

ROOT = pathlib.Path(__file__).resolve().parents[1]
NAME = "THIRD-PARTY-NOTICES.txt"

# The workspaces, and the crates of each that are shipped.
SHIPPED = [
    ("Cargo.toml", ["tegas-cli", "tegas-wasm"], ["--features", "tegas-wasm/engine"]),
    ("bindings/python/Cargo.toml", ["tegas-python"], []),
    ("bindings/node/Cargo.toml", ["tegas-node"], []),
    ("bindings/c/Cargo.toml", ["tegas-c"], []),
]
TARGETS = [
    "x86_64-unknown-linux-musl",
    "aarch64-unknown-linux-musl",
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "wasm32-unknown-unknown",
]
FONTS = ["themes/fonts/OFL-*.txt", "crates/tegas-render/fonts/LICENSE-*.txt"]
WEB_PACKAGES = [
    "pdfjs-dist",
    "@fontsource-variable/hanken-grotesk",
    "@fontsource-variable/jetbrains-mono",
    "@fontsource-variable/newsreader",
]
# The names that licence and notice files have.
TEXT = re.compile(r"(?i)^(licen[cs]e|copying|copyright|notice|unlicense|ofl)")
SKIP = {"tests", "benches", "examples", "target", "node_modules"}
LICENCE = re.compile(r"(?i)^(licen[cs]e|copying|unlicense)")
CODE = {".rs", ".py", ".js", ".ts", ".toml", ".json", ".yml"}

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in the
Software without restriction, including without limitation the rights to use,
copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the
Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
"""
BSD3 = """Redistribution and use in source and binary forms, with or without modification,
are permitted provided that the following conditions are met:

1. Redistributions of source code must retain the above copyright notice, this
   list of conditions and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this
   list of conditions and the following disclaimer in the documentation and/or
   other materials provided with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may
   be used to endorse or promote products derived from this software without
   specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND
ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE FOR
ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS
OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING
NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN
IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
"""
ZERO_BSD = """Permission to use, copy, modify, and/or distribute this software for any purpose
with or without fee is hereby granted.
"""


def read(path):
    text = path.read_text(encoding="utf-8", errors="replace")
    return text.replace("\r\n", "\n").strip() + "\n"


def standard_texts():
    return {"Apache-2.0": read(ROOT / "LICENSE"), "MIT": MIT, "BSD-3-Clause": BSD3, "0BSD": ZERO_BSD}


def standard(expression, texts):
    """The standard texts that satisfy a licence expression, or None.

    Of `A OR B` one is taken, of `A AND B` both are needed.
    """
    tokens = re.findall(r"\(|\)|[^\s()/]+|/", expression or "")

    def either():
        found = both()
        while tokens and tokens[0] in ("OR", "/"):
            tokens.pop(0)
            other = both()
            found = found if found is not None else other
        return found

    def both():
        found = one()
        while tokens and tokens[0] == "AND":
            tokens.pop(0)
            other = one()
            found = None if found is None or other is None else found | other
        return found

    def one():
        if not tokens:
            return None
        token = tokens.pop(0)
        if token == "(":
            found = either()
            if tokens:
                tokens.pop(0)
            return found
        if tokens and tokens[0] == "WITH":
            # An exception is a text of its own, which is not here.
            del tokens[:2]
            return None
        return {token} if token in texts else None

    found = either()
    return None if found is None else sorted(found)


def shipped_crates():
    crates = {}
    for manifest, roots, more in SHIPPED:
        command = ["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", str(ROOT / manifest)]
        for target in TARGETS:
            command += ["--filter-platform", target]
        done = subprocess.run(command + more, capture_output=True, check=True, cwd=ROOT)
        data = json.loads(done.stdout)
        packages = {p["id"]: p for p in data["packages"]}
        nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
        todo = [i for i, p in packages.items() if p["source"] is None and p["name"] in roots]
        seen = set()
        while todo:
            at = todo.pop()
            if at in seen:
                continue
            seen.add(at)
            # Only what ends up in a program: no build or test dependency.
            todo += [d["pkg"] for d in nodes[at]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
        for at in seen:
            package = packages[at]
            if package["source"] is not None:
                crates[package["name"], package["version"]] = package
    return [crates[key] for key in sorted(crates)]


def files_of(folder, named=None):
    found = {
        path
        for path in folder.rglob("*")
        if path.is_file()
        and TEXT.match(path.name)
        and path.suffix.lower() not in CODE
        and not SKIP.intersection(path.relative_to(folder).parts[:-1])
    }
    if named and (folder / named).is_file():
        found.add(folder / named)
    return sorted(found, key=lambda p: p.relative_to(folder).as_posix())


def section(title, body):
    return f"{'=' * 78}\n{title}\n{'=' * 78}\n\n{body}\n"


def crate_section(package, texts, shared):
    """One crate. Its texts go to `shared`, so that the same text is written once."""
    name = f"{package['name']} {package['version']}"
    folder = pathlib.Path(package["manifest_path"]).parent
    expression = package.get("license")
    named = package.get("license_file")
    files = files_of(folder, named)
    lines = []

    def add(label, text):
        number = shared.setdefault(text, len(shared) + 1)
        lines.append(f"{label}: text {number}")

    for file in files:
        add(file.relative_to(folder).as_posix(), read(file))
    # A notice, or the licence of a part in a folder, is not the licence of the crate.
    own = any(f.parent == folder and LICENCE.match(f.name) for f in files) or bool(named and (folder / named).is_file())
    if not own:
        chosen = standard(expression, texts)
        if not chosen:
            sys.exit(f"{name} has no licence text, and there is no standard text for `{expression}`")
        authors = ", ".join(package.get("authors") or []) or "its authors"
        lines.append(f"The crate holds no licence text. Copyright (c) {authors}. The standard text:")
        for licence in chosen:
            add(licence, texts[licence])
    link = package.get("repository") or f"https://crates.io/crates/{package['name']}"
    return f"{name}  ({expression or 'see its licence file'})\n{link}\n" + "\n".join(lines) + "\n"


def font_sections(root):
    found = []
    for pattern in FONTS:
        files = sorted(root.glob(pattern))
        if not files:
            sys.exit(f"no font licence matches {pattern}")
        for file in files:
            font = file.stem.split("-", 1)[1]
            found.append(section(f"Font {font}  ({file.relative_to(root).as_posix()})", read(file)))
    return found


def syntax_licences(data):
    """The path and text of each licence in two-face's `acknowledgements_full.bin`.

    Two lists, of the syntaxes and of the themes. Each entry is a kind of 4 bytes,
    the text and the path; a count or a length is 8 bytes, all little-endian."""
    data, at, found = zlib.decompress(data), 0, []

    def take(size):
        nonlocal at
        at += size
        if at > len(data):
            raise ValueError("another layout")
        return data[at - size:at]

    def number(size):
        return int.from_bytes(take(size), "little")

    def string():
        return take(number(8)).decode("utf-8")

    for _ in range(2):
        for _ in range(number(8)):
            number(4)
            text = string()
            found.append((string(), text.replace("\r\n", "\n")))
    if at != len(data) or not all(path and text.strip() for path, text in found):
        raise ValueError("another layout")
    return found


def syntax_section(packages):
    package = next(p for p in packages if p["name"] == "two-face")
    file = pathlib.Path(package["manifest_path"]).parent / "generated/acknowledgements_full.bin"
    try:
        found = syntax_licences(file.read_bytes())
    except (OSError, ValueError, zlib.error) as error:
        sys.exit(f"cannot read the licences of the syntaxes in two-face {package['version']}: {error}")
    return section(
        "Syntaxes and themes for code blocks, inside two-face\nhttps://github.com/sharkdp/bat/tree/master/assets",
        "\n".join(f"--- {path}\n\n{text}" for path, text in found),
    )


def other_sections(packages, texts):
    hyphenation = read(ROOT / "scripts/notices/hyphenation.txt")
    versions = {p["version"] for p in packages if p["name"] == "hypher"}
    expected = hyphenation.split("\n", 1)[0].removeprefix("hypher ")
    if versions != {expected}:
        sys.exit(f"scripts/notices/hyphenation.txt is for hypher {expected}, and {sorted(versions)} is built: make it again")
    return [
        syntax_section(packages),
        section("Hyphenation patterns, inside hypher", f"{hyphenation}\n--- MIT, where a file above names it\n\n{texts['MIT']}"),
        section(
            "Rust standard library  (MIT OR Apache-2.0)\nhttps://github.com/rust-lang/rust",
            "Part of every program and package, with the crates that it is built from.\n"
            "Copyright (c) The Rust Project Contributors and the authors of those crates.\n\n"
            f"--- MIT\n\n{texts['MIT']}\n--- Apache-2.0\n\n{texts['Apache-2.0']}",
        ),
        section("musl libc, inside the Linux programs  (MIT)\nhttps://musl.libc.org", read(ROOT / "scripts/notices/musl-COPYRIGHT.txt")),
    ]


def web_sections():
    found = []
    for name in WEB_PACKAGES:
        folder = ROOT / "web/node_modules" / name
        files = files_of(folder)
        if not files:
            sys.exit(f"the npm package {name} has no licence text in {folder}")
        package = json.loads((folder / "package.json").read_text(encoding="utf-8"))
        body = "\n".join(f"--- {f.relative_to(folder).as_posix()}\n\n{read(f)}" for f in files)
        found.append(section(f"{name} {package['version']}  ({package.get('license')}), npm, in the web pages", body))
    return found


def notices(web=False):
    texts = standard_texts()
    packages = shipped_crates()
    head = (
        "Third-party notices\n\n"
        "Tegas is under the Apache License 2.0. Its programs and packages also hold the\n"
        "software, fonts and data of other people, under the terms below.\n"
        "One list serves every program and package, so one of them may not hold all of it.\n\n"
    )
    parts = font_sections(ROOT) + other_sections(packages, texts)
    shared = {}
    parts.append(section("Rust crates", "The texts that they name are at the end."))
    parts += [crate_section(p, texts, shared) for p in packages]
    if web:
        parts += web_sections()
    parts.append(section("Licence and notice texts of the crates", ""))
    parts += [f"--- text {number}\n\n{text}" for text, number in shared.items()]
    return head + "\n".join(parts)


def held(path):
    """The notices inside a built file."""
    path = pathlib.Path(path)
    if path.suffix in (".whl", ".vsix"):
        where = r"[^/]+\.dist-info/(licenses/)?" if path.suffix == ".whl" else "extension/"
        with zipfile.ZipFile(path) as archive:
            for member in archive.namelist():
                if re.fullmatch(where + re.escape(NAME), member):
                    return archive.read(member).decode("utf-8")
    elif path.name.endswith((".tgz", ".tar.gz")):
        with tarfile.open(path) as archive:
            for member in archive:
                # One folder, then the file: `package/` of npm, `tegas-X/` of an sdist.
                if re.fullmatch(r"[^/]+/" + re.escape(NAME), member.name):
                    return archive.extractfile(member).read().decode("utf-8")
    elif path.is_file():
        return path.read_text(encoding="utf-8")
    sys.exit(f"{path} holds no {NAME}")


def check(paths):
    if not paths:
        sys.exit("name a file to check")
    for path in paths:
        text = held(path)
        for wanted in ("\ntypst 0.15.1 ", "\nFont HostGrotesk ", "\nFont DejaVu ", "Slovak", "\n--- syntaxes/02_Extra/TOML/LICENSE\n", "\nring "):
            if wanted not in text:
                sys.exit(f"the notices of {path} do not name {wanted.strip()}")
        count = len(re.findall(r"(?m)^[\w-]+ \d+\.\d+\.\S+  \(", text))
        print(f"{path}: notices of {count} crates")


def main(args):
    if args[:1] == ["--check"]:
        return check(args[1:])
    out = pathlib.Path(args[0])
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(notices(web="--web" in args[1:]).encode())
    print(f"wrote {out}")


if __name__ == "__main__":
    main(sys.argv[1:])
