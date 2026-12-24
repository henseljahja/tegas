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

async function loadTemplate(page: Page, label: string): Promise<void> {
  await page.getByLabel("Start from a template").selectOption({ label });
  await page.getByRole("button", { name: "Load template" }).click();
}

test("without a registration the page says so, in both languages", async ({ page }, info) => {
  await page.goto("/");
  await expect(page.getByText("No login registration is set up on this page.")).toBeVisible();
  await expect(page.getByText("Signatures are previews.")).toBeVisible();
  await page.emulateMedia({ colorScheme: "dark" });
  await fits(page);
  await shot(page, info, "home-dark-no-registration");
  await page.getByLabel("Language").selectOption("id");
  await expect(page.getByText("Halaman ini belum punya pendaftaran login.")).toBeVisible();
  await expect(page.locator("html")).toHaveAttribute("lang", "id");
  await page.getByLabel("Tema").selectOption("light");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light");
  await fits(page);
  await shot(page, info, "home-light-id");
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("lang", "id");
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

  await source(page).fill((await source(page).inputValue()).replace("---\n\n", "---\n\n\n"));
  await expect(page.getByRole("status")).toContainText("1 warnings");
  await expect(page.locator(".gutter .warning")).toHaveCount(1);
  await page.getByRole("button", { name: "Apply safe fixes" }).click();
  await expect(page.getByText("No problems found.").first()).toBeVisible();
  await fits(page);
  await shot(page, info, "editor-problems");

  await page.getByRole("tab", { name: "Preview" }).click();
  await expect(page.getByRole("region", { name: "Preview" }).locator("h1")).toBeVisible();
  await shot(page, info, "editor-preview");

  // Arrow keys move between the tabs.
  await page.getByRole("tab", { name: "Preview" }).press("ArrowRight");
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
  const names = (await template.locator("option").allInnerTexts()).slice(1);
  expect(names.length).toBeGreaterThan(8);
  for (const name of names) {
    await loadTemplate(page, name);
    await expect(source(page)).not.toHaveValue("");
    // Some examples name evidence files, which the user attaches. Nothing else is wrong.
    await page.getByRole("tab", { name: "Problems" }).click();
    await expect(page.locator(".problems li.error").filter({ hasNotText: "T1704" }), name).toHaveCount(0);
  }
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
