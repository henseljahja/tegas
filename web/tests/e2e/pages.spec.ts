/** The editor, the languages, both themes, the keyboard and the notices. */
import { readFileSync } from "node:fs";
import { expect, test, type Page } from "@playwright/test";

import { fits, shot, watch } from "./helpers.ts";

let failures: string[];
test.beforeEach(({ context }) => {
  failures = [];
  watch(context, [], failures);
});
test.afterEach(() => expect(failures).toEqual([]));

const source = (page: Page) => page.getByRole("textbox", { name: "Document text" });

/** `name` is the file name of a sample, which is the value of its choice. */
async function loadTemplate(page: Page, name: string): Promise<void> {
  await page.getByLabel("Start from a template").selectOption(`../../conformance/samples/${name}.tegas`);
  await page.getByRole("button", { name: "Load template" }).click();
}

test("without a registration the page says so, in both languages", async ({ page }, info) => {
  await page.goto("/");
  await expect(page.getByText("No login registration is set up on this page.")).toBeVisible();
  await expect(page.getByText("Signatures are previews.")).toBeVisible();
  const by = page.getByRole("link", { name: "An open source project by Straventa" });
  await expect(by).toHaveAttribute("href", "https://straventa.com");
  await page.emulateMedia({ colorScheme: "dark" });
  await fits(page);
  await shot(page, info, "home-no-registration");
  await page.getByLabel("Language").selectOption("id");
  await expect(page.getByText("Halaman ini belum punya pendaftaran login.")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "id");
  await page.getByLabel("Tema").selectOption("light");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await fits(page);
  await page.getByLabel("Tema").selectOption("");
  await shot(page, info, "home-id");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("lang", "id");
});

test("a wrong company domain is refused before anything is fetched", async ({ page }) => {
  const asked: string[] = [];
  page.on("request", (request) => {
    if (request.url().includes("tegas-company.json")) asked.push(request.url());
  });
  await page.goto("/");
  for (const wrong of ["not a domain", "https://client.example", "client.example/x", "a..b", "localhost", "üñï.example", "javascript:alert(1)"]) {
    await page.getByLabel("Add a company by its web domain").fill(wrong);
    await page.getByRole("button", { name: "Add", exact: true }).click();
    await expect(page.getByRole("alert")).toContainText("Write only the domain, like client.example.");
    await page.getByLabel("Add a company by its web domain").fill("");
  }
  expect(asked).toEqual([]);
});

test("a program file that does not arrive is said in the words of the page", async ({ page }) => {
  await page.route(/\.wasm[^/]*\.gzip/, (route) => route.abort());
  for (const path of ["/", "/editor.html"]) {
    await page.goto(path);
    await expect(page.getByRole("alert")).toContainText("Check the connection and try again.");
    await page.getByLabel("Language").selectOption("id");
    await expect(page.getByRole("alert")).toContainText("Periksa koneksi, lalu coba lagi.");
    await page.getByLabel("Bahasa").selectOption("en");
  }
});

test("a table of a document with attachments exports to Excel", async ({ page }) => {
  await page.goto("/editor.html");
  await loadTemplate(page, "uat-payment-page-en");
  await page.getByRole("tab", { name: "Export" }).click();
  await page.getByLabel("Block").selectOption("table:1");
  await page.getByLabel("Format").selectOption("xlsx");
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "Export", exact: true }).click(),
  ]);
  expect(file.suggestedFilename()).toBe("table-2.xlsx");
});

test("an in-app browser is told to open Safari or Chrome", async ({ browser }, info) => {
  const context = await browser.newContext({
    viewport: info.project.use.viewport,
    userAgent: "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148 Instagram 350.0",
  });
  const page = await context.newPage();
  await page.goto("http://localhost:4173/");
  await page.getByLabel("Open a sealed file (.tegasx)").setInputFiles("../conformance/seal/cases/complete/sealed.tegasx");
  await expect(page.getByText("Open this page in Safari or Chrome")).toBeVisible();
  await context.close();
});

test("the editor checks, fixes, previews and exports", async ({ page }, info) => {
  await page.goto("/editor.html");
  await loadTemplate(page, "api-orders-en");
  await expect(page.getByText("No problems found.").first()).toBeVisible();
  // The preview opens first, and without notes there is no column for them.
  await expect(page.getByRole("tab", { name: "Preview" })).toHaveAttribute("aria-selected", "true");
  await expect(page.locator(".beside")).toBeHidden();

  await source(page).fill((await source(page).inputValue()).replace("---\n\n", "---\n\n\n"));
  await expect(page.getByRole("status")).toContainText("1 warnings");
  await expect(page.locator(".gutter .warning")).toHaveCount(1);
  await expect(page.getByRole("tab", { name: "Problems" })).toHaveText("Problems 1");
  await expect(page.locator(".beside")).not.toHaveAttribute("hidden");
  await page.getByRole("button", { name: "Apply safe fixes" }).click();
  await expect(page.getByText("No problems found.").first()).toBeVisible();
  await fits(page);
  await shot(page, info, "editor-problems");

  await page.getByRole("tab", { name: "Preview" }).click();
  await expect(page.getByRole("region", { name: "Preview" }).locator("h1")).toBeVisible();
  await shot(page, info, "editor-preview");

  // Arrow keys move between the tabs.
  await page.getByRole("tab", { name: "Preview" }).press("ArrowRight");
  await expect(page.getByRole("tab", { name: "Style" })).toBeFocused();
  await page.getByRole("tab", { name: "Style" }).press("ArrowRight");
  await expect(page.getByRole("tab", { name: "Export" })).toBeFocused();
  const block = page.getByLabel("Block");
  const save = page.getByRole("button", { name: "Export", exact: true });
  const exported = async (option: RegExp, format: string) => {
    const value = await block.locator("option").filter({ hasText: option }).first().getAttribute("value");
    await block.selectOption(value!);
    await page.getByLabel("Format").selectOption(format);
    const [file] = await Promise.all([page.waitForEvent("download"), save.click()]);
    return readFileSync(await file.path());
  };
  expect((await exported(/^Operation:/, "openapi")).toString()).toContain('"openapi": "3.1.0"');
  expect((await exported(/^Record:/, "json-schema")).toString()).toContain("$schema");
  expect((await exported(/^Table:/, "csv")).toString()).toContain("\r\n");
  expect((await exported(/^Table:/, "xlsx")).subarray(0, 2).toString()).toBe("PK");
  expect((await exported(/^Whole document:/, "md")).toString()).toMatch(/^# /);
  expect((await exported(/^Whole document:/, "latex")).toString()).toContain("\\documentclass");
  await fits(page);
  await shot(page, info, "editor-export");

  await source(page).fill("---\nformat: 1\n---\n\n## A\n\n[x]{count}\n");
  await expect(page.locator(".gutter .error").first()).toBeVisible();
  await page.getByRole("tab", { name: "Problems" }).click();
  await page.locator(".problems .jump").last().click();
  await expect(source(page)).toBeFocused();
  await shot(page, info, "editor-errors");
});

test("a config section exports, a loss is named, and a sealed file is read-only", async ({ page }) => {
  await page.goto("/editor.html");
  await loadTemplate(page, "config-aplikasi-id");
  await page.getByRole("tab", { name: "Export" }).click();
  const block = page.getByLabel("Block");
  const config = async () =>
    block.selectOption((await block.locator("option").filter({ hasText: /^Config:/ }).first().getAttribute("value"))!);
  const run = page.getByRole("button", { name: "Export", exact: true });
  await config();
  await page.getByLabel("Format").selectOption("yaml");
  await run.click();
  // YAML cannot say a secret reference, and the page says so.
  await expect(page.getByRole("alert").filter({ hasText: "secret reference" })).toBeVisible();

  await source(page).fill(
    "---\nformat: 1\nprofile: config@1.0\ntitle: A\n---\n\n## App {data}\n\n| Key | Type | Value |\n|---|---|---|\n| on | text | no |\n",
  );
  await expect(block.locator("option", { hasText: "Table: App" })).toHaveCount(1);
  await expect(page.getByRole("alert").filter({ hasText: "secret reference" })).toHaveCount(0);
  await config();
  await page.getByLabel("Format").selectOption("yaml");
  const [file] = await Promise.all([page.waitForEvent("download"), run.click()]);
  expect(readFileSync(await file.path(), "utf8")).toBe('"on": "no"\n');

  // The changed text is not thrown away without asking.
  page.once("dialog", (dialog) => void dialog.accept());
  await page.getByLabel("Open a file").setInputFiles("../conformance/seal/cases/complete/sealed.tegasx");
  await expect(page.getByText("It is shown read-only")).toBeVisible();
  await expect(source(page)).not.toBeEditable();
});

test("every template opens without errors", async ({ page }) => {
  await page.goto("/editor.html");
  const template = page.getByLabel("Start from a template");
  await expect(template).toBeVisible();
  const values = await template.locator("option").evaluateAll((all) => all.map((o) => (o as HTMLOptionElement).value));
  const names = values.slice(1).map((v) => v.split("/").pop()!.replace(".tegas", ""));
  expect(names.length).toBeGreaterThan(8);
  for (const name of names) {
    await loadTemplate(page, name);
    // The editor is drawn again, with an empty choice, when the template is in.
    await expect(template).toHaveValue("");
    await expect(source(page)).not.toHaveValue("");
    await page.getByRole("tab", { name: "Problems" }).click();
    await expect(page.locator(".problems li.error"), name).toHaveCount(0);
  }
});

test("example files do not stay for a document that the user opens", async ({ page }) => {
  await page.goto("/editor.html");
  await loadTemplate(page, "user-guide-invoice-en");
  await expect(page.getByText("Attached: new-invoice.png")).toBeVisible();
  await expect(page.getByText("The attached files are made-up examples.")).toBeVisible();
  const text = await source(page).inputValue();
  await page.getByLabel("Open a file").setInputFiles({ name: "mine.tegas", mimeType: "text/plain", buffer: Buffer.from(text) });
  // The own document names a file that the user did not attach.
  await page.getByRole("tab", { name: "Problems" }).click();
  await expect(page.locator(".problems li.error").filter({ hasText: "T1704" })).toHaveCount(1);
});

test("the focus outline of a problem is not cut off by its list", async ({ page }) => {
  await page.goto("/editor.html");
  await source(page).fill("---\nformat: 1\n---\n\n## A\n\n[x]{count}\n");
  await page.getByRole("tab", { name: "Problems" }).click();
  // The list is drawn again when the check of the new text is done.
  await expect(page.getByRole("status")).toContainText("3 errors");
  const jump = page.locator(".problems .jump").first();
  await jump.focus();
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Tab");
  await jump.focus();
  const outline = await jump.evaluate((e) => {
    const style = getComputedStyle(e);
    return { style: style.outlineStyle, width: parseFloat(style.outlineWidth), offset: parseFloat(style.outlineOffset) };
  });
  expect(outline.style).toBe("solid");
  // The list scrolls, so anything outside the button is cut off.
  expect(outline.offset + outline.width).toBeLessThanOrEqual(0);
});

test("the preview keeps its focus outline, and fixes are filled only when there are any", async ({ page }) => {
  await page.goto("/editor.html");
  await loadTemplate(page, "api-orders-en");
  const fix = page.getByRole("button", { name: "Apply safe fixes" });
  await expect(fix).toBeDisabled();
  await expect(fix).not.toHaveClass(/primary/);
  await page.getByRole("tab", { name: "Preview" }).focus();
  await page.keyboard.press("Home");
  await expect(page.getByRole("tab", { name: "Problems" })).toBeFocused();
  await page.keyboard.press("ArrowRight");
  const preview = page.getByRole("region", { name: "Preview" });
  await preview.focus();
  // Beside the text, the panel scrolls and cuts off what is outside the preview.
  if (page.viewportSize()!.width >= 960) await expect(preview).toHaveCSS("outline-offset", "-2px");

  await source(page).fill((await source(page).inputValue()).replace("---\n\n", "---\n\n\n"));
  await expect(fix).toHaveClass(/primary/);
});

test("the large text box shows focus with a 1px border and a soft halo", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "light" });
  await page.goto("/editor.html");
  await source(page).focus();
  const box = page.locator(".code");
  await expect(box).toHaveCSS("border-top-width", "1px");
  // The focus colour on white is far above 3:1; the halo is the signal-100 token.
  await expect(box).toHaveCSS("border-top-color", "rgb(13, 35, 139)");
  await expect(box).toHaveCSS("box-shadow", "rgb(232, 235, 248) 0px 0px 0px 3px");
});

test("the built page is served with the headers that are documented for hosting", async ({ page }) => {
  const readme = readFileSync("README.md", "utf8");
  const block = /Send these headers[\s\S]*?```text\n([\s\S]*?)```/.exec(readme)![1]!;
  for (const path of ["/", "/editor.html"]) {
    const response = await page.goto(path);
    for (const line of block.trim().split("\n")) {
      const [name, value] = line.split(": ");
      expect(response!.headers()[name!.toLowerCase()], line).toBe(value);
    }
    // A build, not the development server.
    expect(await response!.text()).toMatch(/assets\/[^"]+\.js/);
  }
});

// Each browser words its message its own way, and `watch` must know them all.
test("a break of the security policy is noticed", async ({ page }) => {
  await page.setContent(
    `<meta http-equiv="Content-Security-Policy" content="default-src 'none'"><style>p { color: red }</style>`,
  );
  await expect.poll(() => failures.length).toBeGreaterThan(0);
  failures.length = 0;
});

test("a file can be opened with the keyboard only", async ({ page, browserName }) => {
  await page.goto("/");
  const open = page.getByLabel("Open a sealed file (.tegasx)");
  // Safari moves through links only with Option+Tab, so start from the control before.
  const tab = browserName === "webkit" ? "Alt+Tab" : "Tab";
  for (let i = 0; i < 20 && !(await open.evaluate((e) => e === document.activeElement)); i += 1) {
    await page.keyboard.press(tab);
  }
  await expect(open).toBeFocused();
});
