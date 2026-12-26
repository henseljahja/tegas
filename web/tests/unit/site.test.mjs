import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { brokenLinks, frontMatter, homeHash, render, section, slug } from "../../scripts/build-site.mjs";

test("a link to a missing page or anchor is found", () => {
  const folder = mkdtempSync(join(tmpdir(), "tegas-site-"));
  mkdirSync(join(folder, "docs"));
  writeFileSync(join(folder, "docs/index.html"), '<h2 id="here">Here</h2>');
  const page = (links) => writeFileSync(join(folder, "index.html"), links.map((l) => `<a href="${l}">x</a>`).join(""));
  page(["docs/", "docs/#here", "/tegas/docs/", "https://straventa.github.io/tegas/docs/", "https://github.com/straventa/tegas"]);
  assert.deepEqual(brokenLinks(folder, ["index.html"]), []);
  page(["gone/", "docs/#gone", "/elsewhere/"]);
  assert.equal(brokenLinks(folder, ["index.html"]).length, 3);
  rmSync(folder, { recursive: true });
});

test("a missing heading or file of the repository stops the build", () => {
  assert.throws(() => section("## One\n", "Two"), /no heading/);
  assert.equal(section("## One\na\n```\n## not a heading\n```\n## Two\n", "One"), "## One\na\n```\n## not a heading\n```\n");
  assert.throws(() => render("[x](gone.md)", "README.md", ""), /no file/);
});

test("links of the repository become links of the site, and raw HTML is text", () => {
  const html = render("[a](docs/quickstart.md) [b](README.md#sign) [c](LICENSE) <script>x</script>", "README.md", "../");
  assert.match(html, /href="\.\.\/docs\/quickstart\/"/);
  assert.match(html, /href="\.\.\/docs\/sign\/#sign"/);
  assert.match(html, /href="https:\/\/github\.com\/straventa\/tegas\/blob\/main\/LICENSE"/);
  assert.doesNotMatch(html, /<script>/);
  assert.equal(slug("T1001 not-UTF8!"), "t1001-not-utf8");
});

test("the Install part of the README, which is the install page, says what is needed", () => {
  const build = section(readFileSync(new URL("../../../README.md", import.meta.url), "utf8"), "Install");
  assert.match(build, /raw\.githubusercontent\.com\/straventa\/tegas\/main\/install\.sh \| sh/);
  assert.match(build, /You need Git and Rust/);
  assert.match(build, /git clone https:\/\/github\.com\/straventa\/tegas\ncd tegas\ncargo install --path crates\/tegas-cli/);
});

test("the Indonesian home page follows the English one and the status list", () => {
  const { keys } = frontMatter(readFileSync(new URL("../../site/home.id.md", import.meta.url), "utf8"));
  assert.equal(keys["source-hash"], homeHash(), "update web/site/home.id.md, then set its source-hash to the value above");
});
