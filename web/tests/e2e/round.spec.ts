/** A whole signing round in the page, and files that pass between the page and
 * the command. */
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";

import { APP, startProvider, type Provider } from "./provider.ts";
import { AUTHOR, cli, download, fits, nameOf, shot, signAs, SIGNERS, visitor, watch, writeDocument } from "./helpers.ts";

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

/** The command trusts the fake provider for both domains. */
async function commandHome(): Promise<string> {
  const home = join(folder, "home");
  for (const domain of ["vendor.example", "client.example"]) {
    const added = await cli(home, ["trust", "register", "--issuer", provider.issuer, "--client-id", APP, "--domain", domain]);
    expect(added.code, added.err).toBe(0);
  }
  return home;
}

test("five people sign separate copies, merge, finalize and verify", async ({ browser }, info) => {
  const { source, files } = writeDocument(folder);
  const author = await visitor(browser, info, provider, failures);
  const page = author.page;
  await page.goto("/");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Read, sign and check a sealed document");
  await fits(page);
  await shot(page, info, "1-home");

  await page.getByRole("button", { name: "Start a signing round" }).click();
  await page.getByLabel("Document (.tegas)").setInputFiles(source);
  await page.getByLabel("Attached files (if the document uses them)").setInputFiles(files);
  await page.getByLabel("Author", { exact: true }).fill(`${nameOf(AUTHOR)} <${AUTHOR}>`);
  await page.getByLabel("Signers, one on each line").fill(SIGNERS.map((e) => `${nameOf(e)} <${e}>`).join("\n"));
  await fits(page);
  await shot(page, info, "2-seal");
  await page.getByRole("button", { name: "Seal and continue" }).click();
  await expect(page.locator(".pages canvas").first()).toBeVisible({ timeout: 120_000 });
  await expect(page.getByText("0 of 5 signed")).toBeVisible();
  await expect(page.getByRole("button", { name: "Download expired.log" })).toBeVisible();

  await page.getByRole("button", { name: "Check the file and continue" }).click();
  const login = page.getByRole("button", { name: /^Log in at / });
  await expect(login).toBeVisible({ timeout: 120_000 });
  await fits(page);
  await shot(page, info, "3-before-login");
  const agree = page.getByLabel("I have read these warnings.");
  if (await agree.isVisible()) await agree.check();
  await login.click();
  await expect(page.getByRole("heading", { name: "Your signature is added" })).toBeVisible({ timeout: 120_000 });
  // The address holds no code, and the file and key are gone from storage.
  expect(new URL(page.url()).search).toBe("");
  expect(
    await page.evaluate(
      () =>
        new Promise<number>((done) => {
          const open = indexedDB.open("tegas", 1);
          open.onsuccess = () => {
            const count = open.result.transaction("waiting").objectStore("waiting").count();
            count.onsuccess = () => done(count.result);
          };
        }),
    ),
  ).toBe(0);
  await fits(page);
  await shot(page, info, "4-signed");
  const sealed = join(folder, "sealed.tegasx");
  await download(page, "Save the file", sealed);

  const copies: string[] = [];
  for (const email of SIGNERS) {
    const signer = await visitor(browser, info, provider, failures);
    const copy = join(folder, `${email}.tegasx`);
    await signAs(signer.page, sealed, email, copy);
    copies.push(copy);
    await signer.context.close();
  }

  await page.goto("/");
  await page.getByLabel("Merge signed copies").setInputFiles(copies);
  await expect(page.getByRole("heading", { name: "Merged copy" })).toBeVisible();
  await expect(page.getByText("5 of 5 signed")).toBeVisible();
  await fits(page);
  await shot(page, info, "5-merged");
  const merged = join(folder, "merged.tegasx");
  await download(page, "Save the file", merged);

  await page.getByRole("button", { name: "Open the merged file" }).click();
  await page.getByRole("button", { name: "Check signatures" }).click();
  await expect(page.getByText("Every check passed, and this copy is complete.")).toBeVisible({ timeout: 120_000 });
  await page.getByRole("button", { name: "Make the final PDF" }).click();
  const final = join(folder, "final.pdf");
  await expect(page.getByRole("button", { name: "Save the final PDF" })).toBeVisible({ timeout: 120_000 });
  await download(page, "Save the final PDF", final);
  // A changed attach box drops the PDF that no longer fits it.
  const attach = page.getByLabel(/^Attach the sealed file to the PDF/);
  await attach.check();
  await expect(page.getByRole("button", { name: "Save the final PDF" })).toHaveCount(0);
  await attach.uncheck();
  await page.getByLabel("Final PDF to check too (optional)").setInputFiles(final);
  await page.getByRole("button", { name: "Check signatures" }).click();
  await expect(page.locator("dt:text-is('Final PDF') + dd")).toHaveText("Matches", { timeout: 120_000 });
  await fits(page);
  await shot(page, info, "6-verified");

  // The command accepts what the page made.
  const home = await commandHome();
  const checked = await cli(home, ["keys", "fetch", "--ca-file", provider.ca]);
  expect(checked.code, checked.err).toBe(0);
  const verified = await cli(home, ["verify", final, merged]);
  expect(verified.code, verified.out + verified.err).toBe(0);
  expect(failures).toEqual([]);
  await author.context.close();
});

test("a file sealed and signed by the command verifies in the page", async ({ browser }, info) => {
  const home = await commandHome();
  const { source } = writeDocument(folder);
  const sealed = join(folder, "cli.tegasx");
  const signed = join(folder, "cli-signed.tegasx");
  const net = ["--ca-file", provider.ca, "--no-browser"];
  const made = await cli(
    home,
    ["seal", source, "--author", `Hana <${AUTHOR}>`, "--signer", `Budi <${SIGNERS[0]}>`, "-o", sealed, ...net],
    AUTHOR,
  );
  expect(made.code, made.err).toBe(0);
  const done = await cli(home, ["sign", sealed, "--as", SIGNERS[0]!, "-o", signed, ...net], SIGNERS[0]);
  expect(done.code, done.err).toBe(0);

  const { page, context } = await visitor(browser, info, provider, failures);
  await page.goto("/");
  await page.getByLabel("Open a sealed file (.tegasx)").setInputFiles(signed);
  await expect(page.getByText("Everybody in this copy already made a decision.")).toBeVisible();
  await page.getByRole("button", { name: "Check signatures" }).click();
  await expect(page.getByText("Every check passed, and this copy is complete.")).toBeVisible({ timeout: 120_000 });
  // The page made the same PDF bytes as the command.
  await expect(page.locator("dt:text-is('PDF was made from the source') + dd")).toHaveText("Yes");

  // One changed byte of the sealed PDF must be seen.
  const broken = readFileSync(signed);
  broken[broken.indexOf("%PDF-") + 7]! ^= 1;
  writeFileSync(join(folder, "broken.tegasx"), broken);
  await page.goto("/");
  await page.getByLabel("Open a sealed file (.tegasx)").setInputFiles(join(folder, "broken.tegasx"));
  await expect(page.getByText(/S1008|S1011/)).toBeVisible();
  expect(failures).toEqual([]);
  await context.close();
});

test("a rejection with its reason counts, and a refused login signs nothing", async ({ browser }, info) => {
  const home = await commandHome();
  const { source } = writeDocument(folder);
  const sealed = join(folder, "cli.tegasx");
  const made = await cli(
    home,
    ["seal", source, "--author", `Hana <${AUTHOR}>`, "--signer", `Budi <${SIGNERS[0]}>`, "-o", sealed,
      "--ca-file", provider.ca, "--no-browser"],
    AUTHOR,
  );
  expect(made.code, made.err).toBe(0);

  const { page, context } = await visitor(browser, info, provider, failures);
  const rejected = join(folder, "rejected.tegasx");
  await signAs(page, sealed, SIGNERS[0]!, rejected, "The total is wrong");
  await cli(home, ["keys", "fetch", "--ca-file", provider.ca]);
  const verified = await cli(home, ["verify", rejected]);
  expect(verified.code).toBe(1);
  expect(verified.out).toContain("The total is wrong");

  // The provider sends an error back.
  await context.route(`${provider.issuer}/auth**`, (route) => {
    const state = new URL(route.request().url()).searchParams.get("state");
    return route.fulfill({
      contentType: "text/html",
      body: `<meta http-equiv="refresh" content="0;url=http://localhost:4173/?error=access_denied&state=${state}">`,
    });
  });
  await page.goto("/");
  await page.getByLabel("Open a sealed file (.tegasx)").setInputFiles(sealed);
  await page.getByRole("button", { name: "Check the file and continue" }).click();
  const login = page.getByRole("button", { name: /^Log in at / });
  await expect(login).toBeVisible({ timeout: 120_000 });
  const agree = page.getByLabel("I have read these warnings.");
  if (await agree.isVisible()) await agree.check();
  await login.click();
  await expect(page.getByRole("alert").filter({ hasText: "access_denied" })).toBeVisible();
  await expect(page.getByText("0 of 1 signed")).toBeVisible();
  await context.close();
});

test("Google's login, with the ID token after #, signs and verifies", async ({ browser }, info) => {
  const google = "https://accounts.google.com";
  const { source, files } = writeDocument(folder);
  const context = await browser.newContext({ viewport: info.project.use.viewport, acceptDownloads: true, locale: "en-US" });
  watch(context, [google], failures);
  const cors = { "access-control-allow-origin": "*" };
  await context.route("**/tegas-settings.json", (route) =>
    route.fulfill({ json: { registrations: [{ kind: "google", issuer: google, "client-id": APP, domain: "*" }] } }),
  );
  await context.route(`${google}/**`, (route) => {
    const url = new URL(route.request().url());
    if (url.pathname === "/.well-known/openid-configuration") {
      return route.fulfill({ headers: cors, body: provider.discovery(google) });
    }
    if (url.pathname === "/keys") return route.fulfill({ headers: cors, body: provider.keys });
    const ask = url.searchParams;
    expect(ask.get("response_type")).toBe("id_token");
    expect(ask.has("code_challenge")).toBe(false);
    const token = provider.token(google, ask.get("login_hint")!, ask.get("nonce")!);
    return route.fulfill({
      contentType: "text/html",
      body: `<meta http-equiv="refresh" content="0;url=${ask.get("redirect_uri")}#id_token=${token}&state=${ask.get("state")}">`,
    });
  });
  const page = await context.newPage();
  await page.goto("http://localhost:4173/");
  await page.getByRole("button", { name: "Start a signing round" }).click();
  await page.getByLabel("Document (.tegas)").setInputFiles(source);
  await page.getByLabel("Attached files (if the document uses them)").setInputFiles(files);
  await page.getByLabel("Author", { exact: true }).fill(`Hana <${AUTHOR}>`);
  await page.getByLabel("Signers, one on each line").fill(`Budi <${SIGNERS[0]}>`);
  await page.getByRole("button", { name: "Seal and continue" }).click();
  await page.getByRole("button", { name: "Check the file and continue" }).click();
  const login = page.getByRole("button", { name: "Log in at accounts.google.com to finish" });
  await expect(login).toBeVisible({ timeout: 120_000 });
  const agree = page.getByLabel("I have read these warnings.");
  if (await agree.isVisible()) await agree.check();
  await login.click();
  await expect(page.getByRole("heading", { name: "Your signature is added" })).toBeVisible({ timeout: 120_000 });
  expect(new URL(page.url()).hash).toBe("");
  const sealed = join(folder, "google.tegasx");
  await download(page, "Save the file", sealed);
  expect(failures).toEqual([]);
  await context.close();
});
