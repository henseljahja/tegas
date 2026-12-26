import { spawn } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { get as httpGet } from "node:http";
import { get } from "node:https";
import { join } from "node:path";
import { expect, type Browser, type BrowserContext, type Locator, type Page, type TestInfo } from "@playwright/test";

import { APP, type Provider } from "./provider.ts";
import { root, tegas } from "./setup.ts";

declare module "@playwright/test" {
  interface Page {
    screenshotting?: boolean;
  }
}

export const AUTHOR = "hana@vendor.example";
export const SIGNERS = ["budi", "citra", "dewi", "eko", "fajar"].map((n) => `${n}@client.example`);
export const nameOf = (email: string) => email[0]!.toUpperCase() + email.slice(1, email.indexOf("@"));

export const SOURCE = readFileSync(join(root, "conformance/samples/uat-payment-page-en.tegas"), "utf8");
/** The files that the sample names. Their content is made up. */
export const EVIDENCE = ["login.png", "pay-card.png", "pay-transfer.png", "refund.png", "expired.log"];

export function writeDocument(folder: string): { source: string; files: string[] } {
  const source = join(folder, "uat.tegas");
  writeFileSync(source, SOURCE);
  const files = EVIDENCE.map((name) => join(folder, name));
  // A picture of one grey pixel.
  const png = Buffer.from(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAAAAAA6fptVAAAACklEQVR4nGNoAAAAggCBd81ytgAAAABJRU5ErkJggg==",
    "base64",
  );
  for (const file of files) writeFileSync(file, file.endsWith(".png") ? png : "test log\n");
  return { source, files };
}

/** The page may talk to itself, the provider and company files, and nothing else. */
export function watch(context: BrowserContext, allowed: string[], failures: string[]): void {
  context.on("request", (request) => {
    const url = new URL(request.url());
    if (!["http:", "https:"].includes(url.protocol)) return;
    if (url.origin !== "http://localhost:4173" && !allowed.includes(url.origin)) failures.push(`request to ${url.origin}`);
  });
  context.on("page", (page) => {
    page.on("pageerror", (error) => failures.push(`page error: ${error.message}`));
    page.on("console", (message) => {
      // WebKit: Playwright adds a style of its own to take a screenshot, which
      // the policy of the page refuses. Nothing else is left out.
      if (page.screenshotting && /refused to apply a stylesheet/i.test(message.text())) return;
      if (/content[- ]security[- ]policy|refused to/i.test(message.text())) failures.push(message.text());
    });
  });
}

export function settings(provider: Provider, registrations = ["vendor.example"], companies = ["client.example"]) {
  return {
    registrations: registrations.map((domain) => ({
      kind: "oidc", issuer: provider.issuer, "client-id": APP, domain,
    })),
    "company-domains": companies,
  };
}

/** A new browser profile with the hosting settings of the test. */
export async function visitor(
  browser: Browser,
  info: TestInfo,
  provider: Provider,
  failures: string[],
): Promise<{ context: BrowserContext; page: Page }> {
  const { viewport, userAgent, deviceScaleFactor, isMobile, hasTouch } = info.project.use;
  const context = await browser.newContext({
    viewport, userAgent, deviceScaleFactor, isMobile, hasTouch,
    ignoreHTTPSErrors: true, acceptDownloads: true, baseURL: "http://localhost:4173", locale: "en-US",
  });
  watch(context, [provider.issuer, "https://client.example"], failures);
  await context.route("**/tegas-settings.json", (route) => route.fulfill({ json: settings(provider) }));
  await context.route("https://client.example/.well-known/tegas-company.json", (route) =>
    route.fulfill({
      headers: { "access-control-allow-origin": "*" },
      json: {
        "company-file-version": 1,
        domain: "client.example",
        name: "Client",
        providers: [{ kind: "oidc", issuer: provider.issuer, tenant: null, "client-ids": [APP], "user-id-claim": "sub" }],
        "signing-page": null,
      },
    }),
  );
  return { context, page: await context.newPage() };
}

/** A picture in the light and one in the dark scheme of the system. */
export async function shot(page: Page, info: TestInfo, name: string): Promise<void> {
  const folder = join(root, "web/screenshots", info.project.name);
  mkdirSync(folder, { recursive: true });
  const before = await page.evaluate(() => matchMedia("(prefers-color-scheme: dark)").matches);
  page.screenshotting = true;
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    await page.screenshot({ path: join(folder, `${name}-${colorScheme}.png`), fullPage: true, caret: "initial" });
  }
  await page.emulateMedia({ colorScheme: before ? "dark" : "light" });
  page.screenshotting = false;
}

/** Nothing sticks out sideways, and controls are large enough to touch. */
export async function fits(page: Page): Promise<void> {
  const found = await page.evaluate(() => {
    const wide = document.documentElement.scrollWidth - document.documentElement.clientWidth;
    const small = [...document.querySelectorAll<HTMLElement>("button, select, input:not([type=radio]):not([type=checkbox]), textarea, nav a")]
      .filter((e) => e.offsetParent && e.getBoundingClientRect().height < 43.5)
      .map((e) => e.outerHTML.slice(0, 80));
    const unnamed = [...document.querySelectorAll<HTMLInputElement>("input, select, textarea")]
      .filter((e) => !e.labels?.length && !e.getAttribute("aria-label"))
      .map((e) => e.outerHTML.slice(0, 80));
    // A value in a list of facts keeps room for its words.
    const narrow = [...document.querySelectorAll<HTMLElement>("dl.facts dd")]
      .filter((e) => e.offsetParent && e.getBoundingClientRect().width < 0.4 * e.parentElement!.clientWidth)
      .map((e) => e.textContent);
    return { wide, small, unnamed, narrow };
  });
  expect(found).toEqual({ wide: 0, small: [], unnamed: [], narrow: [] });
}

/** Puts a whole text in the editor at once. Typing or `fill` is slow for a large one. */
export async function setText(page: Page, value: string): Promise<void> {
  await page.getByLabel("Document text").evaluate((area: HTMLTextAreaElement, value) => {
    area.value = value;
    area.dispatchEvent(new Event("input", { bubbles: true }));
  }, value);
}

/** Opens a sealed file as one of its people. */
export async function openAs(page: Page, sealed: string, email: string): Promise<void> {
  await page.goto("/");
  await page.getByLabel("Open a sealed file (.tegasx)").setInputFiles(sealed);
  await page.getByLabel("I am").selectOption({ label: `${nameOf(email)} <${email}>` });
}

/** Checks the open file, accepts its warnings and gives the button to log in. */
export async function toLogin(page: Page): Promise<Locator> {
  await page.getByRole("button", { name: "Check the file and continue" }).click();
  const login = page.getByRole("button", { name: /^Log in at / });
  await expect(login).toBeVisible({ timeout: 120_000 });
  const read = page.getByLabel("I have read these warnings.");
  if (await read.isVisible()) await read.check();
  return login;
}

/** Opens a sealed file, signs or rejects as `email`, and saves the result. */
export async function signAs(page: Page, sealed: string, email: string, out: string, reason?: string): Promise<void> {
  await openAs(page, sealed, email);
  if (reason) {
    await page.getByRole("radio", { name: "Reject" }).check();
    await page.getByLabel("Reason for rejecting").fill(reason);
  }
  await (await toLogin(page)).click();
  await expect(page.getByRole("heading", { name: reason ? "Your rejection is added" : "Your signature is added" })).toBeVisible({
    timeout: 120_000,
  });
  await download(page, "Save the file", out);
}

export async function download(page: Page, button: string, out: string): Promise<void> {
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: button }).click(),
  ]);
  await file.saveAs(out);
}

/** Runs the command. When it asks for a login, this acts as the browser of `email`. */
export async function cli(home: string, args: string[], email?: string): Promise<{ code: number; out: string; err: string }> {
  const child = spawn(tegas, args, { env: { ...process.env, TEGAS_HOME: home, HTTPS_PROXY: "", https_proxy: "" } });
  let out = "";
  let err = "";
  let asked = false;
  child.stdout.on("data", (d) => (out += d));
  child.stderr.on("data", (d) => {
    err += d;
    const address = /^https:\/\/\S+$/m.exec(err)?.[0];
    if (address && email && !asked) {
      asked = true;
      get(address, { rejectUnauthorized: false }, (answer) => {
        answer.resume();
        httpGet(answer.headers.location!, (done) => done.resume());
      });
    }
  });
  const code = await new Promise<number>((done) => child.on("close", (c) => done(c ?? -1)));
  return { code, out, err };
}
