/** The Style tab of the editor, the titles of the templates and the clean preview. */
import { expect, test, type Page } from "@playwright/test";

import { fits, shot, watch } from "./helpers.ts";

let failures: string[];
test.beforeEach(({ context }) => {
  failures = [];
  watch(context, [], failures);
});
test.afterEach(() => expect(failures).toEqual([]));

const source = (page: Page) => page.getByRole("textbox", { name: "Document text" });
const card = (page: Page, name: string) => page.getByRole("radio", { name, exact: true });
const preview = (page: Page) => page.locator(".style-view .preview");

async function open(page: Page, sample: string): Promise<void> {
  await page.goto("/editor.html");
  await page.getByLabel("Start from a template").selectOption(`../../conformance/samples/${sample}.tegas`);
  await page.getByRole("button", { name: "Load template" }).click();
  await expect(source(page)).toHaveValue(/^---/);
}

/** The families that the page has loaded as fonts of its own. */
const families = (page: Page) =>
  page.evaluate(() => [...document.fonts].filter((f) => f.status === "loaded").map((f) => f.family.replaceAll('"', "")));

test("templates have readable titles in the language of the page", async ({ page }) => {
  await page.goto("/editor.html");
  const options = page.getByLabel("Start from a template").locator("option");
  await expect(options.filter({ hasText: "Invoice: cashier system (Indonesian document)" })).toHaveCount(1);
  for (const title of await options.allInnerTexts()) expect(title).not.toMatch(/-(en|id)$/);
  await page.getByLabel("Language").selectOption("id");
  const indonesian = page.getByLabel("Mulai dari templat").locator("option");
  await expect(indonesian.filter({ hasText: "Faktur: sistem kasir (dokumen bahasa Indonesia)" })).toHaveCount(1);
});

test("the preview hands the parser no inline style, and no policy error is printed", async ({ page }) => {
  await page.addInitScript(() => {
    const parse = DOMParser.prototype.parseFromString;
    const styled: string[] = [];
    Object.assign(window, { styled, parsedTimes: 0 });
    DOMParser.prototype.parseFromString = function (text: string, type: DOMParserSupportedType) {
      (window as unknown as { parsedTimes: number }).parsedTimes += 1;
      if (/<style|<[^>]*\sstyle=/i.test(text)) styled.push(text.slice(0, 200));
      return parse.call(this, text, type);
    };
  });
  const printed: string[] = [];
  page.on("console", (m) => m.type() === "error" && printed.push(m.text()));
  // A plain document, one with formulas and one with pictures.
  for (const sample of ["api-orders-en", "record-sensor-calibration-en", "uat-payment-page-en"]) {
    await open(page, sample);
    await expect(page.locator("#panel .preview h1")).toBeVisible();
  }
  const got = await page.evaluate(() => {
    const w = window as unknown as { styled: string[]; parsedTimes: number };
    return { styled: w.styled, parsed: w.parsedTimes > 0 };
  });
  expect(got).toEqual({ styled: [], parsed: true });
  expect(printed).toEqual([]);
  // The style still arrives, as a constructed sheet.
  await expect(page.locator("#panel .preview main")).toHaveCSS("max-width", "832px");
});

test("a style is chosen with its card, previewed and undone", async ({ page }, info) => {
  const fonts: string[] = [];
  page.on("request", (r) => r.url().endsWith(".ttf") && fonts.push(r.url().split("/").pop()!));
  await open(page, "uat-payment-page-en");
  const before = await source(page).inputValue();
  await page.getByRole("tab", { name: "Style" }).click();
  await expect(page.locator(".style-card")).toHaveCount(11);
  await expect(card(page, "Straventa")).toBeChecked();
  for (const image of await page.locator(".style-card img").all()) {
    await image.scrollIntoViewIfNeeded();
    await expect.poll(() => image.evaluate((e: HTMLImageElement) => e.naturalWidth)).toBe(240);
  }
  await expect(preview(page).locator("h1")).toBeVisible();
  // A new family is fetched only when a style needs it.
  expect(fonts).toEqual([]);

  await page.locator(".style-card").filter({ hasText: "Formal letter and contract" }).click();
  await expect(card(page, "Formal letter and contract")).toBeChecked();
  await expect(source(page)).toHaveValue(/\nlang: en\ntheme: formal@1\.0\n/);
  await expect(page.locator(".style-status")).toHaveText("Style: Formal letter and contract");
  await expect.poll(() => families(page)).toContain("STIX Two Text");
  expect(fonts.length).toBe(2);
  for (const font of fonts) expect(font).toMatch(/^STIXTwoText/);
  await expect(preview(page).locator("h1")).toHaveCSS("text-align", "center");
  await expect(page.locator(".style-card:has(input:checked) .style-chosen")).toHaveText("✓ Chosen");
  await fits(page);
  await shot(page, info, "style-formal");

  await page.getByRole("button", { name: "Undo" }).click();
  await expect(source(page)).toHaveValue(before);
  await expect(card(page, "Straventa")).toBeChecked();
  await expect(page.getByRole("button", { name: "Undo" })).toBeHidden();
  await expect(page.locator(".style-status")).toHaveText("");

  // Another edit ends the undo, which would throw it away.
  await card(page, "Bold colour").check();
  await source(page).fill((await source(page).inputValue()) + "\nMore.\n");
  await expect(page.getByRole("button", { name: "Undo" })).toBeHidden();

  await page.getByLabel("Language").selectOption("id");
  await page.getByRole("tab", { name: "Gaya" }).click();
  await expect(card(page, "Warna tegas")).toBeChecked();
  await page.getByLabel("Tema").selectOption("dark");
  await card(page, "Cetak besar").check();
  await expect(page.locator(".style-status")).toHaveText("Gaya: Cetak besar");
  await expect.poll(() => families(page)).toContain("Atkinson Hyperlegible Next");
  await fits(page);
  await shot(page, info, "style-id");
});

test("the styles work with the keyboard alone, and focus stays", async ({ page, browserName }) => {
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  await card(page, "Straventa").focus();
  await page.keyboard.press("ArrowRight");
  const second = card(page, "Bold colour");
  await expect(second).toBeChecked();
  await expect(source(page)).toHaveValue(/theme: bold@1\.0/);
  // The preview is drawn again a moment later, and the focus stays.
  await expect(preview(page).locator("th").first()).toHaveCSS("background-color", "rgb(163, 25, 91)");
  await expect(second).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(card(page, "Record form")).toBeChecked();
  await expect(card(page, "Record form")).toBeFocused();
  // Tab leaves the group. Safari moves past buttons only with Option.
  await page.keyboard.press(browserName === "webkit" ? "Alt+Tab" : "Tab");
  await expect(page.getByRole("button", { name: "Undo" })).toBeFocused();
});

test("a broken or unknown style is said, and a sealed file only shows the cards", async ({ page }) => {
  await page.goto("/editor.html");
  await source(page).fill("---\nformat: 1\ntheme: office@1.0\n---\n");
  await page.getByRole("tab", { name: "Style" }).click();
  await expect(page.getByText("This document names office@1.0, which is not on this page.")).toBeVisible();
  await expect(page.locator(".style-card input:checked")).toHaveCount(0);
  await expect(source(page)).toHaveValue(/office@1\.0/);

  await source(page).fill("---\nformat: 1\nbroken\n---\n");
  await expect(page.getByText("Fix the lines between the two `---` first.")).toBeVisible();
  await expect(card(page, "Straventa")).toBeDisabled();

  page.once("dialog", (dialog) => void dialog.accept());
  await page.getByLabel("Open a file").setInputFiles("../conformance/seal/cases/complete/sealed.tegasx");
  await expect(page.getByText("It is shown read-only")).toBeVisible();
  await page.getByRole("tab", { name: "Style" }).click();
  await expect(card(page, "Straventa")).toBeDisabled();
  await expect(card(page, "Straventa")).toBeChecked();
});

test("a font that cannot be loaded is said, not replaced in silence", async ({ page }) => {
  await page.route("**/*.ttf", (route) => route.abort());
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  await card(page, "Academic paper").check();
  await expect(page.getByText("The font STIX Two Text could not be loaded")).toBeVisible();
});

test("the cards stand two in a row on a phone, and the app leads to the project site", async ({ page }) => {
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  const cards = page.locator(".style-card");
  await expect(cards).toHaveCount(11);
  const left = await cards.evaluateAll((all) => all.slice(0, 3).map((c) => c.getBoundingClientRect().left));
  if (page.viewportSize()!.width < 560) expect([left[1]! > left[0]!, left[2]]).toEqual([true, left[0]]);
  else expect(left[1]!).toBeGreaterThan(left[0]!);
  await fits(page);
  const site = page.getByRole("contentinfo").getByRole("link", { name: "Project website" });
  await expect(site).toHaveAttribute("href", "https://straventa.github.io/tegas/");
  await page.getByLabel("Language").selectOption("id");
  await expect(page.getByRole("contentinfo").getByRole("link", { name: "Situs proyek" })).toHaveAttribute(
    "href",
    "https://straventa.github.io/tegas/id/",
  );
});
