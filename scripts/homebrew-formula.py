#!/usr/bin/env python3
"""Writes the Homebrew formula of a release, for the tap straventa/homebrew-tap.

Usage: scripts/homebrew-formula.py VERSION SHA256SUMS > Formula/tegas.rb
"""
import pathlib
import re
import sys

SYSTEMS = [("macos", "arm", "arm64"), ("macos", "intel", "x86_64"), ("linux", "arm", "arm64"), ("linux", "intel", "x86_64")]


def formula(version, sums):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        sys.exit(f"{version} is not a version such as 0.2.0")
    found = dict(line.split("  ", 1)[::-1] for line in sums.splitlines() if line)
    blocks = []
    for system in ("macos", "linux"):
        lines = [f"  on_{system} do"]
        for _, cpu, arch in (s for s in SYSTEMS if s[0] == system):
            name = f"tegas-{system}-{arch}"
            digest = found.get(name, "")
            if not re.fullmatch(r"[0-9a-f]{64}", digest):
                sys.exit(f"SHA256SUMS has no sum of {name}")
            lines += [
                f"    on_{cpu} do",
                f'      url "https://github.com/straventa/tegas/releases/download/v{version}/{name}"',
                f'      sha256 "{digest}"',
                "    end",
            ]
        blocks.append("\n".join(lines + ["  end"]))
    notices = found.get("THIRD-PARTY-NOTICES.txt", "")
    if not re.fullmatch(r"[0-9a-f]{64}", notices):
        sys.exit("SHA256SUMS has no sum of THIRD-PARTY-NOTICES.txt")
    return f'''class Tegas < Formula
  desc "Strict document format: check, export and verify"
  homepage "https://github.com/straventa/tegas"
  version "{version}"
  license "Apache-2.0"

{(chr(10) * 2).join(blocks)}

  resource "notices" do
    url "https://github.com/straventa/tegas/releases/download/v{version}/THIRD-PARTY-NOTICES.txt"
    sha256 "{notices}"
  end

  def install
    bin.install Dir["tegas-*"].first => "tegas"
    resource("notices").stage {{ prefix.install "THIRD-PARTY-NOTICES.txt" }}
  end

  test do
    assert_match "tegas #{{version}}", shell_output("#{{bin}}/tegas --version")
    (testpath/"a.tegas").write "Hello.\\n"
    assert_match "T1101", shell_output("#{{bin}}/tegas check #{{testpath}}/a.tegas", 1)
  end
end
'''


if __name__ == "__main__":
    version, sums = sys.argv[1:]
    sys.stdout.write(formula(version, pathlib.Path(sums).read_text(encoding="utf-8")))
