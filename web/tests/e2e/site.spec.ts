/** The web site of the project: its main pages at phone and desktop size. */
import { expect, test, type Page } from "@playwright/test";

import { fits, watch } from "./helpers.ts";

const SITE = "http://localhost:4174";

let failures: string[];
test.beforeEach(({ context }) => {
  failures = [];
  watch(context, [SITE], failures);
  context.on("console", (message) => {
    if (message.type() === "error") failures.push(message.text());
  });
});
test.afterEach(() => expect(failures).toEqual([]));

/** The logo stands in the header, and the Straventa line at the end. */
async function branded(page: Page): Promise<void> {
  await expect(page.getByRole("banner").getByRole("img", { name: "Tegas" })).toBeVisible();
  const by = page.getByRole("contentinfo").getByRole("link", { name: "An open source project by Straventa" });
  await expect(by).toHaveAttribute("href", "https://straventa.com");
  const picture = by.getByRole("img");
  await picture.scrollIntoViewIfNeeded();
  await expect.poll(() => picture.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
}

test("home shows the real error of a wrong total, in both languages", async ({ page }) => {
  await page.goto(`${SITE}/tegas/`);
  await fits(page);
  await branded(page);
  await page.getByRole("button", { name: "Write a wrong total" }).click();
  await expect(page.locator("#demo .result")).toContainText("error T1602: The rows add up to IDR 1500000, but the cell says IDR 1600000.");
  await fits(page);
  await page.getByRole("button", { name: "Put the right total back" }).click();
  await expect(page.locator("#demo .verdict")).toContainText("No errors.");
  await expect(page.locator("#demo .result")).toBeEmpty();
  await page.getByLabel("Total written in the file, IDR").fill("7");
  await expect(page.locator("#demo .result")).toContainText("T1602");

  await page.getByRole("link", { name: "Bahasa Indonesia" }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "id");
  await page.getByRole("button", { name: "Tulis total yang salah" }).click();
  await expect(page.locator("#demo .result")).toContainText("T1602");
  // The checker speaks English on the Indonesian page too.
  await expect(page.locator("#demo .result")).toHaveAttribute("lang", "en");
  await fits(page);
});

test("the text of the example is at least 12px, and a field has one focus ring", async ({ page }) => {
  await page.goto(`${SITE}/tegas/`);
  const size = await page.locator("#demo .source code").evaluate((e) => parseFloat(getComputedStyle(e).fontSize));
  expect(size).toBeGreaterThanOrEqual(12);
  const input = page.getByLabel("Total written in the file, IDR");
  await input.focus();
  await expect(input).toHaveCSS("outline-color", "rgba(0, 0, 0, 0)");
  await expect(input).toHaveCSS("border-top-color", "rgb(13, 35, 139)");
});

test("a document page, the gallery and the editor link", async ({ page }) => {
  await page.goto(`${SITE}/tegas/docs/quickstart/`);
  await expect(page.getByRole("heading", { level: 1, name: "Quickstart" })).toBeVisible();
  await branded(page);
  await fits(page);
  await page.goto(`${SITE}/tegas/docs/rules/`);
  await fits(page);

  await page.goto(`${SITE}/tegas/types/`);
  const pictures = page.locator(".gallery img");
  expect(await pictures.count()).toBeGreaterThan(0);
  for (const picture of await pictures.all()) {
    await picture.scrollIntoViewIfNeeded();
    await expect.poll(() => picture.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  }
  await fits(page);

  await page.getByRole("navigation", { name: "Main" }).getByRole("link", { name: "Editor" }).click();
  await expect(page).toHaveURL(`${SITE}/tegas/app/editor.html`);
  await expect(page.getByRole("textbox", { name: "Document text" })).toBeVisible();
  await fits(page);
});

test("the old address of the editor leads to it", async ({ page }) => {
  await page.goto(`${SITE}/tegas/editor.html`);
  await expect(page).toHaveURL(`${SITE}/tegas/app/editor.html`);
  await expect(page.getByRole("textbox", { name: "Document text" })).toBeVisible();
});
