/** Broken files, wrong people, forged logins, no network and hostile text.
 * Nothing of it may be signed, pass a check or stop the page. */
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Locator, type Page } from "@playwright/test";

import { startProvider, type Provider } from "./provider.ts";
import { AUTHOR, download, openAs, setText, signAs, SIGNERS, toLogin, visitor, watch, writeDocument } from "./helpers.ts";
import { root } from "./setup.ts";

let folder: string;
let provider: Provider;
let failures: string[];

test.beforeEach(async ({ context }) => {
  folder = mkdtempSync(join(tmpdir(), "tegas-web-"));
  provider = await startProvider(folder);
  failures = [];
  watch(context, [], failures);
});

test.afterEach(async () => {
  await provider.stop();
  rmSync(folder, { recursive: true, force: true });
  expect(failures).toEqual([]);
});

const cases = join(root, "conformance/seal/cases");
const complete = join(cases, "complete/sealed.tegasx");
const BUDI = SIGNERS[0]!;
const CITRA = SIGNERS[1]!;

const file = (name: string, content: Buffer | string) => ({
  name, mimeType: "application/octet-stream", buffer: Buffer.from(content as string),
});
const open = (page: Page, sealed: string | ReturnType<typeof file>) =>
  page.getByLabel("Open a sealed file (.tegasx)").setInputFiles(sealed);
const refused = (page: Page) => page.locator(".alert.bad").first();
const added = (page: Page) => page.getByRole("heading", { name: "Your signature is added" });
const merged = (page: Page) => page.getByRole("heading", { name: "Merged copy" });
const text = (page: Page) => page.getByLabel("Document text");
const status = (page: Page) => page.locator(".actions-row [role=status]");

/** The card that checks signatures. */
function checking(page: Page): { button: Locator; result: Locator } {
  const button = page.getByRole("button", { name: "Check signatures" });
  return { button, result: page.locator(".card", { has: button }).locator(".output .alert").first() };
}

/** A document of the profile `record`, with `body` in its first section. */
const record = (body: string, title = "Test") => `---
format: 1
profile: record@1.0
title: ${title}
lang: en
date: 2026-12-01
owner: Budi
status: proposed
---

## Context

${body}

## Decision

Yes.

## Consequences

None.
`;

/** Fills in a signing round for Budi. Nothing is sealed yet. */
async function fillRound(page: Page): Promise<void> {
  const { source, files } = writeDocument(folder);
  await page.goto("/");
  await page.getByRole("button", { name: "Start a signing round" }).click();
  await page.getByLabel("Document (.tegas)").setInputFiles(source);
  await page.getByLabel("Attached files (if the document uses them)").setInputFiles(files);
  await page.getByLabel("Author", { exact: true }).fill(`Hana <${AUTHOR}>`);
  await page.getByLabel("Signers, one on each line").fill(`Budi <${BUDI}>`);
}

/** A file that the page sealed and the author signed. */
async function sealedByPage(page: Page): Promise<string> {
  await fillRound(page);
  await page.getByRole("button", { name: "Seal and continue" }).click();
  await (await toLogin(page)).click();
  await expect(added(page)).toBeVisible({ timeout: 120_000 });
  const sealed = join(folder, "sealed.tegasx");
  await download(page, "Save the file", sealed);
  return sealed;
}

test("a file that is not a sealed file is refused with a reason", async ({ page }) => {
  const zip = readFileSync(complete);
  await page.goto("/");
  for (const [name, content] of [
    ["empty.tegasx", ""],
    ["text.tegasx", "hello\n"],
    ["a-pdf.tegasx", readFileSync(join(root, "conformance/seal/common/engine.pdf"))],
    ["half.tegasx", zip.subarray(0, zip.length / 2)],
    ["no-end.tegasx", zip.subarray(0, -5)],
    ["longer.tegasx", Buffer.concat([zip, Buffer.from("x")])],
    ["only-an-end.tegasx", Buffer.from([0x50, 0x4b, 5, 6, ...Array(18).fill(0)])],
    ["large.tegasx", Buffer.alloc(45_000_000, "A")],
    ["<img src=x onerror=alert(1)>.tegasx", "x"],
  ] as const) {
    await open(page, file(name, content));
    await expect(refused(page), name).toContainText(/S\d{4}/);
    // The next file must bring its own message.
    await page.goto("/");
  }
  await open(page, complete);
  await expect(page.getByRole("heading", { name: "Gate check" })).toBeVisible();
});

test("a complete file passes, and with one changed bit it never does", async ({ browser }, info) => {
  test.setTimeout(600_000);
  const { context, page } = await visitor(browser, info, provider, failures);
  const signed = join(folder, "signed.tegasx");
  await signAs(page, await sealedByPage(page), BUDI, signed);
  const good = readFileSync(signed);
  const { button, result } = checking(page);
  const check = async (content: Buffer, what: string) => {
    await page.goto("/");
    await open(page, file("copy.tegasx", content));
    await expect(button.or(refused(page)).first(), what).toBeVisible();
    if (!(await button.isVisible())) return "refused";
    await button.click();
    await expect(result, what).toBeVisible({ timeout: 60_000 });
    return result.innerText();
  };
  const passed = "Every check passed, and this copy is complete.";
  expect(await check(good, "unchanged")).toContain(passed);
  const passing: number[] = [];
  for (let i = 0; i < 40; i++) {
    const at = Math.floor((i + 0.5) * (good.length / 40));
    const copy = Buffer.from(good);
    copy[at]! ^= 1;
    if ((await check(copy, `byte ${at}`)).includes(passed)) passing.push(at);
  }
  expect(passing).toEqual([]);
  await context.close();
});

test("copies that do not belong together are not merged", async ({ page }) => {
  for (const other of ["other-title", "zip-cut"]) {
    await page.goto("/");
    await page.getByLabel("Merge signed copies").setInputFiles([complete, join(cases, other, "sealed.tegasx")]);
    await expect(refused(page), other).toContainText(/S\d{4}/);
    await expect(merged(page)).toBeHidden();
  }
});

test("a signing round refuses wrong people and documents", async ({ browser }, info) => {
  const { context, page } = await visitor(browser, info, provider, failures);
  const seal = page.getByRole("button", { name: "Seal and continue" });
  const hana = `Hana <${AUTHOR}>`;
  const budi = `Budi <${BUDI}>`;
  for (const [author, signers, reason] of [
    ["", budi, "This line is not"],
    ["Hana", budi, "This line is not"],
    [`<b>Hana</b> <${AUTHOR}>`, budi, "This line is not"],
    [hana, "Budi budi@client.example", "This line is not"],
    [hana, "Zed <zed@nowhere.example>", "No login provider is known for zed@nowhere.example"],
    [hana, `${budi}\n${budi}`, "S2004"],
    [hana, `${budi}\nBudi <${BUDI.toUpperCase()}>`, "S2004"],
  ] as const) {
    await fillRound(page);
    await page.getByLabel("Author", { exact: true }).fill(author);
    await page.getByLabel("Signers, one on each line").fill(signers);
    await seal.click();
    await expect(refused(page), `${author} / ${signers}`).toContainText(reason, { timeout: 60_000 });
  }
  const source = readFileSync(join(folder, "uat.tegas"), "utf8");
  for (const [wrong, reason] of [
    ["", "S3001"],
    ["hello", "S3001"],
    [source.replace("uat@1.0", "nothing@1.0"), "The profile `nothing@1.0` was not found"],
  ] as const) {
    await fillRound(page);
    await page.getByLabel("Document (.tegas)").setInputFiles(file("wrong.tegas", wrong));
    await seal.click();
    await expect(refused(page), wrong.slice(0, 40)).toContainText(reason, { timeout: 60_000 });
  }
  await fillRound(page);
  await page.getByLabel("Attached files (if the document uses them)").setInputFiles([]);
  await seal.click();
  await expect(refused(page)).toContainText("T1704 `login.png` is not attached", { timeout: 60_000 });
  await context.close();
});

test("a login as somebody else signs nothing", async ({ browser }, info) => {
  const { context, page } = await visitor(browser, info, provider, failures);
  const sealed = await sealedByPage(page);
  await context.route((url) => url.origin === provider.issuer && url.pathname === "/auth", (route) => {
    const url = new URL(route.request().url());
    url.searchParams.set("login_hint", CITRA);
    return route.continue({ url: url.href });
  });
  await openAs(page, sealed, BUDI);
  await (await toLogin(page)).click();
  await expect(refused(page)).toContainText(CITRA, { timeout: 60_000 });
  await expect(added(page)).toBeHidden();
  await expect(page.getByText("0 of 1 signed")).toBeVisible();
  await context.close();
});

test("a changed or missing login token signs nothing", async ({ browser }, info) => {
  const author = await visitor(browser, info, provider, failures);
  const sealed = await sealedByPage(author.page);
  await author.context.close();
  const part = (value: object) => Buffer.from(JSON.stringify(value)).toString("base64url");
  const claims = (token: string[]) => JSON.parse(Buffer.from(token[1]!, "base64url").toString());
  const changed = (change: (token: string[]) => string) => (body: string) => {
    const answer = JSON.parse(body);
    return JSON.stringify({ ...answer, id_token: change(answer.id_token.split(".")) });
  };
  for (const [what, status, reason, change] of [
    ["another name", 200, "S5010", changed((t) => [t[0], part({ ...claims(t), name: "Somebody" }), t[2]].join("."))],
    ["no signature", 200, "S5002", changed((t) => `${part({ alg: "none" })}.${t[1]}.`)],
    ["no token", 200, "no id_token in the answer", () => "{}"],
    ["no JSON", 200, "JSON", () => "<html>"],
    ["server error", 500, "HTTP 500", () => "{}"],
  ] as [string, number, string, (body: string) => string][]) {
    const { context, page } = await visitor(browser, info, provider, failures);
    let used = false;
    await context.route(`${provider.issuer}/token`, async (route) => {
      const response = await route.fetch();
      used = true;
      await route.fulfill({ response, status, body: change(await response.text()) });
    });
    await openAs(page, sealed, BUDI);
    await (await toLogin(page)).click();
    await expect(refused(page), what).toContainText(reason, { timeout: 60_000 });
    await expect(added(page), what).toBeHidden();
    expect(used, what).toBe(true);
    await context.close();
  }
});

test("a made-up or repeated login answer does nothing", async ({ browser }, info) => {
  const { context, page } = await visitor(browser, info, provider, failures);
  for (const answer of [
    "/?code=abc&state=made-up",
    "/#id_token=a.b.c&state=made-up",
    "/?error=access_denied&state=made-up",
    "/?state=%00%3Cscript%3E&error=%3Cimg%20src=x%3E",
  ]) {
    await page.goto(answer);
    await expect(refused(page), answer).toContainText("is gone");
    const { search, hash } = new URL(page.url());
    expect(search + hash, answer).toBe("");
    // Two addresses that differ only after # load the page once.
    await page.goto("about:blank");
  }
  let answer = "";
  page.on("request", (request) => {
    if (request.isNavigationRequest() && /[?&]code=/.test(request.url())) answer = request.url();
  });
  await sealedByPage(page);
  expect(answer).not.toBe("");
  await page.goto(answer);
  await expect(refused(page)).toContainText("is gone");
  await context.close();
});

test("nobody signs before the author, twice, or rejects without a reason", async ({ browser }, info) => {
  const { context, page } = await visitor(browser, info, provider, failures);
  const go = page.getByRole("button", { name: "Check the file and continue" });
  await fillRound(page);
  await page.getByRole("button", { name: "Seal and continue" }).click();
  await expect(page.getByText("The author signs first.")).toBeVisible({ timeout: 120_000 });
  await expect(page.getByLabel("I am").locator("option")).toHaveCount(1);

  const sealed = await sealedByPage(page);
  await openAs(page, sealed, BUDI);
  await page.getByRole("radio", { name: "Reject" }).check();
  for (const reason of ["", "   \n "]) {
    await page.getByLabel("Reason for rejecting").fill(reason);
    await go.click();
    await expect(refused(page)).toContainText("Write why you reject.");
  }

  const yes = join(folder, "yes.tegasx");
  await signAs(page, sealed, BUDI, yes);
  await page.goto("/");
  await open(page, yes);
  await page.getByLabel("I am").selectOption("1");
  await go.click();
  await expect(refused(page)).toContainText("S4014", { timeout: 60_000 });

  // One person who signs one copy and rejects another: not complete.
  const no = join(folder, "no.tegasx");
  await signAs(page, sealed, BUDI, no, "Ünï 🎉 <b>no</b>");
  await page.goto("/");
  await page.getByLabel("Merge signed copies").setInputFiles([yes, no]);
  await expect(merged(page)).toBeVisible();
  await page.getByRole("button", { name: "Open the merged file" }).click();
  const { button, result } = checking(page);
  await button.click();
  await expect(result).toHaveClass(/bad/, { timeout: 120_000 });
  await expect(page.locator(".output li", { hasText: "S4013" })).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Make the final PDF" })).toHaveCount(0);
  await expect(page.locator(".reason", { hasText: "<b>no</b>" }).first()).toBeVisible();
  await context.close();
});

test("without a network nothing is signed or passes, and the page says why", async ({ browser }, info) => {
  const { context, page } = await visitor(browser, info, provider, failures);
  const sealed = await sealedByPage(page);
  await page.goto("/");
  await page.waitForLoadState("networkidle");
  await context.setOffline(true);
  await open(page, sealed);
  await expect(page.getByLabel("I am")).toBeVisible();
  const { button, result } = checking(page);
  await button.click();
  await expect(result).toHaveClass(/bad/, { timeout: 60_000 });
  await expect(result).toContainText("Check the connection and try again.");
  await context.close();
});

test("the editor stands odd and hostile text", async ({ page }) => {
  let dialogs = 0;
  page.on("dialog", (dialog) => {
    dialogs++;
    void dialog.accept();
  });
  await page.goto("/editor.html");
  // Each of these is an error. The good text before it shows that the page still checks.
  for (const [what, value] of [
    ["empty", ""],
    ["an open front", "---\nformat: 1"],
    ["a NUL", record("a\u0000b")],
    ["a hidden change of direction", record("a \u202Eb")],
    ["a hidden joiner in an emoji", record("👩\u200D👧")],
    ["HTML", record("<script>alert(1)</script>")],
    ["a picture with a script", record("a <img src=x onerror=alert(1)>")],
    ["a script link", record("[x](javascript:alert(1))")],
    ["a line that is too long", record("w".repeat(200_000))],
    ["a huge number", record(`[${"9".repeat(500)}]{count}`)],
    ["many errors", record("[x]{count} ".repeat(3000))],
    ["a deep formula", record(`\`${"\\frac{1}{".repeat(400)}1${"}".repeat(400)}\`{math}`)],
  ] as const) {
    await setText(page, record("fine"));
    await expect(status(page), `before ${what}`).toContainText("No problems found.");
    await setText(page, value);
    await expect(status(page), what).not.toContainText("No problems found.");
  }
  await page.getByRole("tab", { name: "Preview" }).click();
  const preview = page.locator("#panel .preview");
  for (const [what, value, shown] of [
    ["other scripts", record("👩👧 🎉 شكرا עברית marker-1"), "marker-1"],
    ["markup as text", record("`<script>alert(1)</script>` \\<img src=x onerror=alert(1)> marker-2"), "marker-2"],
    ["markup in the title", record("marker-3", '"<img src=x onerror=alert(1)>"'), "marker-3"],
    ["a long word", record(`${"w".repeat(60_000)} marker-4`), "marker-4"],
    ["a large table", record(
      ["marker-5", "", "| N {count} |", "|-----------|", ...Array.from({ length: 5000 }, (_, i) => `| ${i} |`)].join("\n"),
    ), "marker-5"],
  ] as const) {
    await setText(page, value);
    await expect(preview, what).toContainText(shown);
    const active = await preview.evaluate(
      (host) => host.shadowRoot!.querySelectorAll('script, [onerror], a[href^="javascript"], a[href^="data"]').length,
    );
    expect(active, what).toBe(0);
  }
  expect(dialogs).toBe(0);
});

test("typed text is not replaced without a question", async ({ page }) => {
  await page.goto("/editor.html");
  await text(page).fill("mine");
  let asked = 0;
  page.on("dialog", (dialog) => {
    asked++;
    void dialog.dismiss();
  });
  await page.getByLabel("Start from a template").selectOption({ index: 1 });
  await page.getByRole("button", { name: "Load template" }).click();
  await expect.poll(() => asked).toBe(1);
  await page.getByLabel("Open a file").setInputFiles(file("other.tegas", record("a")));
  await expect.poll(() => asked).toBe(2);
  await page.getByLabel("Language").selectOption("id");
  await expect(page.getByLabel("Teks dokumen")).toHaveValue("mine");
});

test("the pages work when the browser blocks their storage", async ({ page }) => {
  await page.addInitScript(() =>
    Object.defineProperty(window, "localStorage", {
      get() {
        throw new DOMException("blocked", "SecurityError");
      },
    }),
  );
  await page.goto("/");
  await expect(page.getByLabel("Open a sealed file (.tegasx)")).toBeVisible();
  await page.goto("/editor.html");
  await expect(text(page)).toBeVisible();
});
