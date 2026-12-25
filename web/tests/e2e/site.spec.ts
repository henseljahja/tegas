/** The web site of the project: its main pages at phone and desktop size. */
import { readdirSync } from "node:fs";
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
  // The document is what the PDF engine printed, and its text says so.
  const made = page.locator("#demo .made img");
  const none = page.getByText("No document is made.");
  await expect(made).toHaveAttribute("alt", /Rp 1,500,000/);
  await expect.poll(() => made.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  await expect(none).toBeHidden();
  await page.getByRole("button", { name: "Write a wrong total" }).click();
  await expect(none).toBeVisible();
  await expect(made).toBeHidden();
  await expect(page.locator("#demo .result")).toContainText("error T1602: The rows add up to IDR 1500000, but the cell says IDR 1600000.");
  await fits(page);
  await page.getByRole("button", { name: "Put the right total back" }).click();
  await expect(page.locator("#demo .verdict")).toContainText("No errors.");
  await expect(page.locator("#demo .result")).toBeEmpty();
  await expect(made).toBeVisible();
  await expect(none).toBeHidden();
  await page.getByLabel("Total written in the file, IDR").fill("7");
  await expect(page.locator("#demo .result")).toContainText("T1602");

  await page.getByRole("link", { name: "Bahasa Indonesia" }).click();
  await expect(page.locator("html")).toHaveAttribute("lang", "id");
  await expect(page.locator("#demo .made img")).toHaveAttribute("alt", /Rp 1\.500\.000/);
  await expect(page.locator(".notice")).toContainText("Dokumentasinya dalam bahasa Inggris.");
  await page.getByRole("button", { name: "Tulis total yang salah" }).click();
  await expect(page.locator("#demo .result")).toContainText("T1602");
  // The checker speaks English on the Indonesian page too.
  await expect(page.locator("#demo .result")).toHaveAttribute("lang", "en");
  await fits(page);
});

test("a checker that cannot be loaded refuses nothing", async ({ page }) => {
  await page.route("**/core_bg.wasm.gzip", (route) => route.fulfill({ status: 500 }));
  await page.goto(`${SITE}/tegas/`);
  await page.getByRole("button", { name: "Write a wrong total" }).click();
  const demo = page.locator("#demo");
  await expect(demo.locator(".verdict")).toHaveText("The checker could not be loaded.");
  await expect(demo).not.toHaveClass(/wrong/);
  await expect(demo.locator(".made")).toBeHidden();
  await expect(demo.locator(".none")).toBeHidden();
  await page.getByRole("button", { name: "Put the right total back" }).click();
  await expect(demo.locator(".made")).toBeVisible();
  await expect(demo).not.toHaveClass(/wrong/);
  // The browser reports the refused request, which this test made.
  failures = failures.filter((failure) => !failure.includes("500"));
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
  const profiles = readdirSync("../profiles").filter((name) => name.endsWith(".json"));
  expect(await pictures.count()).toBe(profiles.length);
  // Each picture leads to the same file at full size.
  for (const link of await page.locator(".gallery a:has(img)").all()) {
    expect(await link.getAttribute("href")).toBe(await link.locator("img").getAttribute("src"));
  }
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

test("the home page leads to the styles, in both languages", async ({ page }) => {
  const styles = readdirSync("public/styles").filter((name) => name.endsWith(".png"));
  expect(styles.length).toBe(11);
  for (const [home, link, path, heading] of [
    ["", "See the styles", "styles/", "Styles"],
    ["id/", "Lihat gayanya", "id/styles/", "Gaya"],
  ]) {
    await page.goto(`${SITE}/tegas/${home}`);
    await expect(page.locator("main")).toContainText("LaTeX");
    await fits(page);
    await page.getByRole("link", { name: link }).click();
    await expect(page).toHaveURL(`${SITE}/tegas/${path}`);
    await expect(page.getByRole("heading", { level: 1, name: heading })).toBeVisible();
    await branded(page);
    const pictures = page.locator(".gallery img");
    await expect(pictures).toHaveCount(styles.length);
    for (const picture of await pictures.all()) {
      await picture.scrollIntoViewIfNeeded();
      await expect.poll(() => picture.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(240);
    }
    await fits(page);
    // The navigation leads here too, and marks the page.
    const nav = page.locator("header nav").getByRole("link", { name: heading, exact: true });
    await expect(nav).toHaveAttribute("aria-current", "page");
    await expect(nav).toHaveAttribute("href", /styles\/$/);
    await expect(page.locator(".gallery h2").first()).toHaveText("Straventa");
    const names = await page.locator(".gallery h2").allInnerTexts();
    expect(names.slice(1)).toEqual([...names.slice(1)].sort((a, b) => a.localeCompare(b, path.startsWith("id/") ? "id" : "en")));
  }
  await page.getByRole("link", { name: "English" }).click();
  await expect(page).toHaveURL(`${SITE}/tegas/styles/`);
});

test("the app, which can be hosted alone, holds the licences of its fonts", async ({ request }) => {
  for (const name of ["newsreader", "hanken-grotesk", "jetbrains-mono"]) {
    const licence = await request.get(`${SITE}/tegas/app/assets/LICENSE-${name}.txt`);
    expect(await licence.text()).toContain("SIL OPEN FONT LICENSE");
  }
});

test("the old address of the editor leads to it", async ({ page }) => {
  await page.goto(`${SITE}/tegas/editor.html`);
  await expect(page).toHaveURL(`${SITE}/tegas/app/editor.html`);
  await expect(page.getByRole("textbox", { name: "Document text" })).toBeVisible();
});
