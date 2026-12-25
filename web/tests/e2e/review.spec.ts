/** One test for each defect that a review found. */
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type BrowserContext, type Page } from "@playwright/test";

import { APP, startProvider, type Provider } from "./provider.ts";
import { AUTHOR, cli, download, fits, shot, signAs, SIGNERS, visitor, writeDocument } from "./helpers.ts";

let folder: string;
let provider: Provider;
let failures: string[];

test.beforeEach(async () => {
  folder = mkdtempSync(join(tmpdir(), "tegas-web-"));
  provider = await startProvider(folder);
  failures = [];
});

test.afterEach(async () => {
  await provider.stop();
  rmSync(folder, { recursive: true, force: true });
});

const cases = "../conformance/seal/cases";
const BUDI = SIGNERS[0]!;

/** A sealed file that the command made and the author signed. */
async function sealedByCommand(): Promise<string> {
  const home = join(folder, "home");
  for (const domain of ["vendor.example", "client.example"]) {
    await cli(home, ["trust", "register", "--issuer", provider.issuer, "--client-id", APP, "--domain", domain]);
  }
  const { source } = writeDocument(folder);
  const sealed = join(folder, "cli.tegasx");
  const made = await cli(
    home,
    ["seal", source, "--author", `Hana <${AUTHOR}>`, "--signer", `Budi <${BUDI}>`, "-o", sealed,
      "--ca-file", provider.ca, "--no-browser"],
    AUTHOR,
  );
  expect(made.code, made.err).toBe(0);
  return sealed;
}

const open = (page: Page, file: string) => page.getByLabel("Open a sealed file (.tegasx)").setInputFiles(file);
/** The same file, when the page speaks Indonesian. */
async function open2(page: Page, file: string): Promise<void> {
  await page.getByRole("button", { name: "Tutup berkas" }).click();
  await page.getByLabel("Buka berkas tersegel (.tegasx)").setInputFiles(file);
}
const focusedTag = (page: Page) => page.evaluate(() => document.activeElement?.tagName ?? "");

/** Holds the PDF engine back until the returned function is called. */
async function holdEngine(context: BrowserContext): Promise<() => void> {
  let release!: () => void;
  const held = new Promise<void>((done) => (release = done));
  await context.route("**/engine*.wasm.gzip", async (route) => {
    await held;
    await route.continue();
  });
  return release;
}

test("a choice changed during the check is never signed as the old one", async ({ browser }, info) => {
  const sealed = await sealedByCommand();
  const { page, context } = await visitor(browser, info, provider, failures);
  const release = await holdEngine(context);
  await page.goto("/");
  await open(page, sealed);
  await page.getByRole("button", { name: "Check the file and continue" }).click();
  await expect(page.getByText("Loading the PDF engine")).toBeVisible();
  await page.getByRole("radio", { name: "Reject" }).check();
  await page.getByLabel("Reason for rejecting").fill("The total is wrong");
  release();
  const start = page.getByRole("button", { name: "Check the file and continue" });
  const login = page.getByRole("button", { name: /^Log in at / });
  // The old run ends here. It must show nothing.
  await page.waitForTimeout(3000);
  await expect(login).toHaveCount(0);
  await start.click();
  await expect(login).toBeVisible({ timeout: 120_000 });
  const summary = page.getByRole("group", { name: /before you log in/i });
  await expect(summary).toContainText(BUDI);
  await expect(summary).toContainText("Reject");
  await expect(summary).toContainText("The total is wrong");
  // Focus is on the heading of the next step.
  expect(await focusedTag(page)).toBe("H3");
  await context.close();
});

test("pages that load late never move a button under a tap", async ({ browser }, info) => {
  const sealed = await sealedByCommand();
  const { page, context } = await visitor(browser, info, provider, failures);
  let release!: () => void;
  const held = new Promise<void>((done) => (release = done));
  await context.route("**/pdf.worker*", async (route) => {
    await held;
    await route.continue();
  });
  await page.goto("/");
  await open(page, sealed);
  await expect(page.getByRole("heading", { name: "Document", exact: true })).toBeVisible();
  const start = page.getByRole("button", { name: "Check the file and continue" });
  // Nothing below the pages can be touched before their place is known.
  await expect(page.getByText("Loading the pages")).toBeVisible();
  await expect(start).toBeHidden();
  release();
  const place = () => start.evaluate((e) => Math.round(e.getBoundingClientRect().top + scrollY));
  await expect(start).toBeVisible();
  const first = await place();
  await expect(page.locator(".pages[aria-busy=false] canvas")).toHaveCount(2);
  expect(await place()).toBe(first);
  await context.close();
  expect(failures).toEqual([]);
});

test("a forged signature does not stop the person it names", async ({ browser }, info) => {
  const { source, files } = writeDocument(folder);
  // The forger's provider claims the same address with another key.
  const other = await startProvider(mkdtempSync(join(folder, "other-")));
  const forger = await visitor(browser, info, provider, failures);
  let nonce = "";
  let email = "";
  await forger.context.route(`${provider.issuer}/**`, (route) => {
    const url = new URL(route.request().url());
    const cors = { "access-control-allow-origin": "*" };
    if (url.pathname === "/keys") return route.fulfill({ headers: cors, body: other.keys });
    if (url.pathname === "/token") {
      return route.fulfill({ headers: cors, json: { id_token: other.token(provider.issuer, email, nonce) } });
    }
    if (url.pathname === "/auth") {
      const ask = url.searchParams;
      nonce = ask.get("nonce")!;
      email = ask.get("login_hint")!;
      return route.fulfill({
        contentType: "text/html",
        body: `<meta http-equiv="refresh" content="0;url=http://localhost:4173/?code=x&state=${ask.get("state")}">`,
      });
    }
    return route.fallback();
  });
  const forged = join(folder, "forged-author.tegasx");
  await forger.page.goto("/");
  await forger.page.getByRole("button", { name: "Start a signing round" }).click();
  await forger.page.getByLabel("Document (.tegas)").setInputFiles(source);
  await forger.page.getByLabel("Attached files (if the document uses them)").setInputFiles(files);
  await forger.page.getByLabel("Author", { exact: true }).fill(`Hana <${AUTHOR}>`);
  await forger.page.getByLabel("Signers, one on each line").fill(`Budi <${BUDI}>`);
  await forger.page.getByRole("button", { name: "Seal and continue" }).click();
  await forger.page.getByRole("button", { name: "Check the file and continue" }).click();
  await forger.page.getByRole("button", { name: /^Log in at / }).waitFor({ timeout: 120_000 });
  const agree = forger.page.getByLabel("I have read these warnings.");
  if (await agree.isVisible()) await agree.check();
  await forger.page.getByRole("button", { name: /^Log in at / }).click();
  await forger.page.getByRole("heading", { name: "Your signature is added" }).waitFor({ timeout: 120_000 });
  await download(forger.page, "Save the file", forged);

  const victim = await visitor(browser, info, provider, failures);
  await victim.page.goto("/");
  await open(victim.page, forged);
  const who = victim.page.getByLabel("I am");
  await expect(who.locator("option", { hasText: AUTHOR })).toContainText("not checked");
  await who.selectOption({ label: (await who.locator("option", { hasText: AUTHOR }).textContent())! });
  await victim.page.getByRole("button", { name: "Check the file and continue" }).click();
  await expect(victim.page.getByRole("button", { name: /^Log in at / })).toBeVisible({ timeout: 120_000 });

  // The same for a signer: the forger now signs as Budi too.
  const both = join(folder, "forged-both.tegasx");
  await signAs(forger.page, forged, BUDI, both);
  await victim.page.goto("/");
  await open(victim.page, both);
  await expect(victim.page.getByText("Everybody in this copy already made a decision.")).toBeVisible();
  const mine = join(folder, "mine.tegasx");
  const label = await victim.page.getByLabel("I am").locator("option", { hasText: BUDI }).textContent();
  await victim.page.getByLabel("I am").selectOption({ label: label! });
  await victim.page.getByRole("button", { name: "Check the file and continue" }).click();
  await expect(victim.page.getByRole("button", { name: /^Log in at / })).toBeVisible({ timeout: 120_000 });
  const read = victim.page.getByLabel("I have read these warnings.");
  if (await read.isVisible()) await read.check();
  await victim.page.getByRole("button", { name: /^Log in at / }).click();
  await expect(victim.page.getByRole("heading", { name: "Your signature is added" })).toBeVisible({ timeout: 120_000 });
  await download(victim.page, "Save the file", mine);

  await other.stop();
  await forger.context.close();
  await victim.context.close();
});

test("a merge without login lists says that the states are claims", async ({ page }) => {
  await page.goto("/");
  await page.getByLabel("Merge signed copies").setInputFiles(`${cases}/forged-everybody/sealed.tegasx`);
  await expect(page.getByRole("heading", { name: "Merged copy" })).toBeFocused();
  await expect(page).toHaveTitle("Merged copy · Tegas");
  await expect(page.getByText("Anyone can make such a signature")).toBeVisible();
});

test("a changed company file is refused until the old one is removed", async ({ browser }, info) => {
  const { page, context } = await visitor(browser, info, provider, failures);
  let issuer = provider.issuer;
  await context.route("**/tegas-settings.json", (route) => route.fulfill({ json: {} }));
  await context.route("https://client.example/.well-known/tegas-company.json", (route) =>
    route.fulfill({
      headers: { "access-control-allow-origin": "*" },
      json: {
        "company-file-version": 1, domain: "client.example", name: "Client", "signing-page": null,
        providers: [{ kind: "oidc", issuer, tenant: null, "client-ids": [APP], "user-id-claim": "sub" }],
      },
    }),
  );
  await page.goto("/");
  await page.getByLabel("Add a company by its web domain").fill("client.example");
  await page.getByRole("button", { name: "Add" }).click();
  await expect(page.getByText("Added client.example.")).toBeFocused();
  const trusted = page.getByRole("list", { name: "Logins that this browser trusts" });
  await expect(trusted).toContainText(provider.issuer);

  issuer = "https://login.attacker.example";
  await page.reload();
  const alert = page.getByRole("alert").filter({ hasText: "S6004" });
  await expect(alert).toContainText(provider.issuer);
  await expect(alert).toContainText("https://login.attacker.example");
  await expect(trusted).toContainText(provider.issuer);
  await expect(trusted).not.toContainText("attacker");

  await page.getByRole("button", { name: "Remove client.example" }).click();
  await expect(page.getByText("Removed client.example.")).toBeVisible();
  await expect(page.getByText("No login registration is set up")).toBeVisible();
  expect(await page.evaluate(() => localStorage.getItem("tegas.domains"))).toBe("");
  await context.close();
});

test("verify shows an own profile and the reason of a rejection", async ({ browser, page }, info) => {
  await page.goto("/");
  await open(page, `${cases}/rules-fail/sealed.tegasx`);
  await page.getByRole("button", { name: "Check signatures" }).click();
  await expect(page.getByText("The profile site-note@1.0 is not a released one.")).toBeVisible({ timeout: 120_000 });

  const sealed = await sealedByCommand();
  const signer = await visitor(browser, info, provider, failures);
  const rejected = join(folder, "rejected.tegasx");
  await signAs(signer.page, sealed, BUDI, rejected, "The total is wrong");
  await signer.page.goto("/");
  await open(signer.page, rejected);
  await signer.page.getByRole("button", { name: "Check signatures" }).click();
  await expect(signer.page.locator("table.people")).toContainText(["The total is wrong"], { timeout: 120_000 });
  await signer.context.close();
});

test("old results do not stay beside new inputs", async ({ page }) => {
  await page.goto("/");
  await open(page, `${cases}/complete/sealed.tegasx`);
  await page.getByRole("button", { name: "Check signatures" }).click();
  await expect(page.locator("dl.facts").first()).toBeVisible({ timeout: 120_000 });
  await page.getByLabel("Final PDF to check too (optional)").setInputFiles({
    name: "other.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7\n"),
  });
  await expect(page.locator("dl.facts")).toHaveCount(0);
  await page.getByRole("button", { name: "Check signatures" }).click();
  await expect(page.getByText("Final PDF checked: other.pdf")).toBeVisible({ timeout: 120_000 });
});

test("a check waits for the chosen final PDF, and uses only the last one", async ({ page }) => {
  // Reading a file whose name starts with `slow` waits until the test lets it go.
  await page.addInitScript(() => {
    const read = File.prototype.arrayBuffer;
    const gates: (() => void)[] = [];
    Object.assign(window, { release: () => gates.splice(0).forEach((go) => go()) });
    File.prototype.arrayBuffer = async function () {
      if (this.name.startsWith("slow")) await new Promise<void>((go) => gates.push(go));
      return read.call(this);
    };
  });
  const release = () => page.evaluate(() => (window as unknown as { release: () => void }).release());
  const pick = (name: string) =>
    page.getByLabel("Final PDF to check too (optional)").setInputFiles({
      name, mimeType: "application/pdf", buffer: Buffer.from("%PDF-1.7\n"),
    });
  await page.goto("/");
  await open(page, `${cases}/complete/sealed.tegasx`);
  const check = page.getByRole("button", { name: "Check signatures" });

  // The check is asked for before the file has been read.
  await pick("slow.pdf");
  await check.click();
  await release();
  await expect(page.getByText("Final PDF checked: slow.pdf")).toBeVisible({ timeout: 120_000 });

  // An earlier choice that is read late does not replace a later one.
  await pick("slow-first.pdf");
  await pick("second.pdf");
  await release();
  await check.click();
  await expect(page.getByText("Final PDF checked: second.pdf")).toBeVisible({ timeout: 120_000 });
  await expect(page.getByText("slow-first.pdf")).toHaveCount(0);
});

test("the document can be read as text, in its own language", async ({ page }) => {
  await page.goto("/");
  await open(page, `${cases}/complete/sealed.tegasx`);
  await page.getByRole("button", { name: "Read as text" }).click();
  const text = page.getByRole("region", { name: "Text view" });
  await expect(text.getByRole("heading").first()).toBeVisible();
  await expect(text).toHaveAttribute("lang", /^(en|id)$/);
});

test("focus stays, and forms keep their values", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("button", { name: "Start a signing round" }).press("Enter");
  await expect(page.getByRole("heading", { name: "Start a signing round" })).toBeFocused();
  await page.getByLabel("Author", { exact: true }).fill("Hana <hana@vendor.example>");
  const seal = page.getByRole("button", { name: "Seal and continue" });
  await seal.press("Enter");
  // The missing field is named, marked and focused.
  const source = page.getByLabel("Document (.tegas)");
  await expect(source).toHaveAttribute("aria-invalid", "true");
  await expect(source).toBeFocused();
  await page.getByLabel("Language").focus();
  await page.getByLabel("Language").selectOption("id");
  await expect(page.getByLabel("Bahasa")).toBeFocused();
  await expect(page.getByLabel("Penyusun", { exact: true })).toHaveValue("Hana <hana@vendor.example>");
  await expect(page).toHaveTitle("Mulai putaran tanda tangan · Tegas");
});

test("the editor keeps focus and marks the language", async ({ page }) => {
  await page.goto("/editor.html");
  await page.getByLabel("Start from a template").selectOption("../../conformance/samples/config-aplikasi-id.tegas");
  await page.getByRole("button", { name: "Load template" }).press("Enter");
  const area = page.getByRole("textbox", { name: "Document text" });
  await expect(area).toBeFocused();
  await expect(area).toHaveAttribute("lang", "id");
  await page.getByRole("tab", { name: "Preview" }).click();
  await expect(page.getByRole("region", { name: "Preview" })).toHaveAttribute("lang", "id");

  await area.fill((await area.inputValue()).replace("---\n\n", "---\n\n\n"));
  await page.getByRole("tab", { name: "Problems" }).click();
  await expect(page.locator(".problems .jump [lang=en]").first()).toBeVisible();
  // One button fixes everything, and no button claims to fix one line.
  await expect(page.getByRole("button", { name: /^Fix/ })).toHaveCount(0);
  await page.getByRole("button", { name: "Apply safe fixes" }).press("Enter");
  await expect(page.getByText("No problems found.").first()).toBeVisible();
  await expect(area).toBeFocused();
  await expect(page).toHaveTitle("Editor · Tegas");
});

test("checked controls can be seen in the dark theme", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  await open(page, `${cases}/incomplete/sealed.tegasx`);
  const radio = page.getByRole("radio", { name: "Sign" });
  expect(await radio.evaluate((e) => getComputedStyle(e).accentColor)).toBe("rgb(143, 164, 245)");
});

test("the report shows what was not checked, and compares an expected author", async ({ browser }, info) => {
  const sealed = await sealedByCommand();
  const signer = await visitor(browser, info, provider, failures);
  const signed = join(folder, "signed.tegasx");
  await signAs(signer.page, sealed, BUDI, signed);
  const page = signer.page;
  await page.goto("/");
  await open(page, signed);
  const check = page.getByRole("button", { name: "Check signatures" });
  const fact = (label: string) => page.locator(`dt:text-is('${label}') + dd`);
  await check.click();
  await expect(fact("Expected author")).toHaveText("Not checked: none given", { timeout: 120_000 });
  await expect(fact("Newer version")).toHaveText("Not checked: this page was given no other copy");
  await expect(fact("Certified signature (PSrE)")).toHaveText("Not checked: no final PDF given");
  const people = page.locator("table.people").last();
  await expect(people).toContainText("No time stamp");
  await expect(people).toContainText(`App registration: ${APP}`);
  await expect(people).toContainText("Key from: the provider");
  await expect(people).toContainText("Login: set by this page;");
  await fits(page);

  const author = page.getByLabel("Expected author (optional)");
  await author.fill("eve@other.example");
  // The old answer was not about this input.
  await expect(fact("Expected author")).toHaveCount(0);
  await check.click();
  await expect(fact("Expected author")).toHaveText("Does not match", { timeout: 120_000 });
  await expect(page.getByText("Something failed. See the list.")).toBeVisible();
  await author.fill(AUTHOR);
  await check.click();
  await expect(fact("Expected author")).toHaveText("Matches", { timeout: 120_000 });

  await page.getByLabel("Language").selectOption("id");
  await open2(page, signed);
  await page.getByLabel("Penyusun yang diharapkan (opsional)").fill("eve@other.example");
  await page.getByRole("button", { name: "Periksa tanda tangan" }).click();
  await expect(page.getByText("S3011 Penyusunnya bukan yang diharapkan.")).toBeVisible({ timeout: 120_000 });
  await fits(page);
  await shot(page, info, "7-report-id");
  await signer.context.close();
});
