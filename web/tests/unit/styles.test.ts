import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { en, id } from "../../src/i18n.ts";
import { templateTitle } from "../../src/templates.ts";

const read = (path: string) => readFileSync(new URL(`../../../${path}`, import.meta.url), "utf8");

test("every sample has a title of its own in both languages, not its file name", () => {
  const files = (JSON.parse(read("conformance/samples/samples.json")) as { file: string }[]).map((s) => s.file);
  for (const lang of ["en", "id"] as const) {
    const titles = files.map((file) => templateTitle(file, lang));
    for (const [i, title] of titles.entries()) assert.doesNotMatch(title, /\.tegas|-(en|id)\b/, files[i]);
    assert.equal(new Set(titles).size, files.length, "two samples have one title");
  }
});

test("every released theme has a name and a line in both languages", () => {
  const themes = read("themes/SHA256SUMS").trim().split("\n").map((line) => line.split("  ")[1]!.split("@")[0]!);
  assert.equal(themes.length, 11);
  for (const words of [en, id] as Record<string, string>[]) {
    for (const theme of themes) assert.ok(words[`styleName_${theme}`] && words[`styleFor_${theme}`], theme);
  }
});
