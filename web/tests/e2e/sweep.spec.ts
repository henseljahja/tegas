/** Every conformance case and every sample, in the built pages. The Rust tests
 * hold the exact results; these find what breaks on the way into the browser.
 * One browser is enough: see `playwright.config.ts`. */
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

import { setText, watch } from "./helpers.ts";
import { root } from "./setup.ts";

test.describe.configure({ mode: "parallel" });

let failures: string[];
test.beforeEach(({ context }) => {
  failures = [];
  watch(context, [], failures);
});
test.afterEach(() => expect(failures).toEqual([]));

const conformance = join(root, "conformance");
const json = (...path: string[]) => JSON.parse(readFileSync(join(conformance, ...path), "utf8"));

/** Cases that need a profile of `conformance/profiles`, which the page lacks. */
const OWN_PROFILE = [
  "rules/T1501-bad", "rules/T1501-bad-enum-after-broken-heading", "rules/T2002-bad-field", "rules/T2002-bad-kind",
  "rules/T2002-bad-label", "rules/T2002-bad-member", "rules/T2008-bad-list", "types/enum-bad", "hard/enum-default",
];

for (const kind of ["rules", "types", "hard", "targets"]) {
  test(`the editor finds the problems of each case in ${kind}`, async ({ page }) => {
    test.setTimeout(600_000);
    const profiles = readdirSync(join(root, "profiles"));
    await page.goto("/editor.html");
    await page.getByRole("tab", { name: /Problems/ }).click();
    const wrong: unknown[] = [];
    let compared = 0;
    for (const name of readdirSync(join(conformance, "cases", kind))) {
      const folder = join(conformance, "cases", kind, name);
      const bytes = readFileSync(join(folder, "input.tegas"));
      const source = bytes.toString("utf8");
      // A text box holds no broken UTF-8 and no CR, and the page takes no baseline to compare with.
      if (!Buffer.from(source).equals(bytes) || source.includes("\r")) continue;
      if (existsSync(join(folder, "baseline.tegas")) && name.includes("bad")) continue;
      if (OWN_PROFILE.includes(`${kind}/${name}`)) continue;
      // The list is drawn anew after each check, also when nothing in it changes.
      await page.evaluate(() => {
        const panel = document.querySelector("#panel")!;
        (window as unknown as { drawn: Promise<void> }).drawn = new Promise((done) => {
          const seen = new MutationObserver(() => {
            seen.disconnect();
            done();
          });
          seen.observe(panel, { childList: true });
        });
      });
      await setText(page, source);
      await page.evaluate(() => (window as unknown as { drawn: Promise<void> }).drawn);
      const found = (await page.locator("#panel .problems li").allTextContents()).map(
        (text) => `${/[A-Z]\d{4}/.exec(text)?.[0]} ${/line (\d+)/i.exec(text)?.[1]}`,
      );
      const profile = /^profile: *(\S+)/m.exec(source)?.[1];
      const lacks = !profiles.includes(`${profile}.json`);
      const want: string[] = json("cases", kind, name, "diagnostics.json").map((d: { code: string; line: number }) => `${d.code} ${d.line}`);
      // The page has no attachments here, and no profile that only the tests use.
      // So it may report more of these two than the case, and never less.
      const attached = json("cases", kind, name, "case.json").attachments?.length;
      const more = [...found];
      for (const d of want) if (more.includes(d)) more.splice(more.indexOf(d), 1);
      const extra = more.filter((d) => !(lacks && d === "T2001 3") && !(attached && d.startsWith("T1704")));
      if (extra.length || more.length !== found.length - want.length) wrong.push({ name, want, found });
      compared++;
    }
    expect(wrong).toEqual([]);
    expect(compared).toBeGreaterThan(0);
  });
}

/** What the page cannot find in these files: it does not trust their made-up
 * login providers, so it stops before the token, and it holds no list of the
 * keys, time stamp roots, authors or profiles that the command is given. */
const BEHIND_TRUST = /^(S3006|S3009|S3010|S4009|S4012|S4013|S50(0[5-9]|1\d)|S7005)$/;
/** Files where the page stops earlier, or has no such option. */
const NOT_REACHED: Record<string, string> = {
  "engine-older": "S3007",
  "expected-author-empty": "S3011",
  "final-of-another-file": "S7002",
  "final-signature-page-changed": "S7002",
};

test("each broken sealed file is refused, or fails with its codes", async ({ page }) => {
  test.setTimeout(900_000);
  const seal = join(conformance, "seal");
  await page.goto("/");
  const wrong: unknown[] = [];
  const check = page.getByRole("button", { name: "Check signatures" });
  const close = page.getByRole("button", { name: "Close the file" });
  const refused = page.locator(".output .alert.bad").first();
  const card = page.locator(".card", { has: check });
  for (const name of readdirSync(join(seal, "cases"))) {
    const given = json("seal/cases", name, "case.json");
    const want: string[] = json("seal/cases", name, "expected.json").codes;
    if (await close.isVisible()) await close.click();
    else await page.goto("/");
    await page.getByLabel("Open a sealed file (.tegasx)").setInputFiles(join(seal, given.sealed));
    await expect(check.or(refused).first(), name).toBeVisible();
    if (!(await check.isVisible())) {
      const said = await refused.innerText();
      if (!want.some((code) => said.includes(code))) wrong.push({ name, want, said });
      continue;
    }
    if (given.final) await page.getByLabel("Final PDF to check too (optional)").setInputFiles(join(seal, given.final));
    if (given["expect-author"] !== null) await page.getByLabel("Expected author (optional)").fill(given["expect-author"]);
    await check.click();
    const result = card.locator(".output .alert").first();
    await expect(result, name).toBeVisible({ timeout: 60_000 });
    // No provider of these files is trusted, so not even a good one may pass.
    // About one file in five has no code that the page can reach: for those
    // this shows only that the page stands them.
    await expect(result, name).toHaveClass(/bad/);
    const found = await card.locator(".output li").allInnerTexts();
    const missing = want.filter(
      (code) => !BEHIND_TRUST.test(code) && NOT_REACHED[name] !== code && !found.some((line) => line.startsWith(code)),
    );
    if (missing.length) wrong.push({ name, missing, found });
  }
  expect(wrong).toEqual([]);
});

/** Exports that must be refused, and the words of the reason. */
const REFUSED: [RegExp, string][] = [
  [/^api-orders-en record:\w+ proto$/, "Protocol buffers need `package`"],
  [/^config-web-kubernetes-en data:(deployment|service) env$/, "a env file has no maps"],
  [/^config-web-kubernetes-en data:deployment properties$/, "a properties file has no lists"],
  [/^config-web-kubernetes-en data:service properties$/, "holds a `.`"],
  [/^config-(web-kubernetes-en|aplikasi-id) data:\w+ compose$/, "a Compose file needs the map `services`"],
  [/^config-aplikasi-id data:aplikasi (json|yaml|toml|env|properties|kubernetes)$/, "no form for the secret reference"],
];

test("each part of each sample exports in each format, or says why not", async ({ page }) => {
  test.setTimeout(900_000);
  await page.goto("/editor.html");
  // Files are caught before the browser saves them.
  await page.evaluate(() => {
    const caught: Blob[] = ((window as unknown as { caught: Blob[] }).caught = []);
    const make = URL.createObjectURL.bind(URL);
    URL.createObjectURL = (blob: Blob) => {
      caught.push(blob);
      return make(blob);
    };
    HTMLAnchorElement.prototype.click = () => {};
  });
  page.on("dialog", (dialog) => void dialog.accept());
  const wrong: unknown[] = [];
  let exported = 0;
  const met = new Set<string>();
  for (const { file } of json("samples/samples.json") as { file: string }[]) {
    const sample = file.replace(/\.tegas$/, "");
    const source = readFileSync(join(conformance, "samples", `${sample}.tegas`), "utf8");
    await page.getByLabel("Start from a template").selectOption(`../../conformance/samples/${sample}.tegas`);
    await page.getByRole("button", { name: "Load template" }).click();
    await expect(page.getByLabel("Document text")).toHaveValue(source);
    await expect(page.locator(".actions-row [role=status]")).toContainText("No problems found.");
    await page.getByRole("tab", { name: "Export" }).click();
    const rows = await page.evaluate(async () => {
      const { caught } = window as unknown as { caught: Blob[] };
      const list = (id: string) => document.querySelector<HTMLSelectElement>(id)!;
      const choose = (id: string, value: string) => {
        list(id).value = value;
        list(id).dispatchEvent(new Event("change", { bubbles: true }));
      };
      const values = (id: string) => [...list(id).options].map((option) => option.value);
      const rows: { what: string; good: boolean; said: string }[] = [];
      for (const block of values("#export-block")) {
        choose("#export-block", block);
        for (const format of values("#export-format")) {
          choose("#export-format", format);
          caught.length = 0;
          document.querySelector<HTMLButtonElement>("#export-run")!.click();
          let said = "";
          // Each loss is named, and allowed here.
          for (let i = 0; i < 5 && !caught.length; i++) {
            said += document.querySelector("#panel .alert.bad")?.textContent ?? "";
            const allow = [...document.querySelectorAll<HTMLButtonElement>("#panel button")].find((b) => b.textContent === "Export anyway");
            if (!allow) break;
            allow.click();
          }
          const text = (await caught[0]?.text()) ?? "";
          let good = text.length > 0;
          if (["json", "json-schema", "openapi"].includes(format)) {
            try {
              JSON.parse(text);
            } catch {
              good = false;
            }
          }
          if (format === "xlsx") good = text.startsWith("PK\u0003\u0004");
          if (format === "latex") good = text.startsWith("PK\u0003\u0004") || text.includes("\\end{document}");
          rows.push({ what: `${block} ${format}`, good, said });
        }
      }
      return rows;
    });
    for (const { what, good, said } of rows) {
      const reason = REFUSED.find(([which]) => which.test(`${sample} ${what}`))?.[1];
      if (reason ? good || !said.includes(reason) : !good) wrong.push({ sample, what, said });
      else if (reason) met.add(reason);
      else exported++;
    }
  }
  expect(wrong).toEqual([]);
  expect([...met].sort()).toEqual(REFUSED.map(([, reason]) => reason).sort());
  expect(exported).toBeGreaterThan(500);
});
