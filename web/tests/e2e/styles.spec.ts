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
  await expect(card(page, "Straventa")).toBeFocused();
  await expect(page.locator(".style-status")).toHaveText("Style: Straventa");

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
  const before = await source(page).inputValue();
  await page.getByRole("tab", { name: "Style" }).click();
  await card(page, "Straventa").focus();
  // The default first, the others in the order of their names.
  expect(await page.locator(".style-name b").allInnerTexts()).toEqual([
    "Straventa", "Academic paper", "Asymmetric grid", "Bold colour", "Formal letter and contract", "Friendly guide",
    "Ink saver", "Large print", "Record form", "Report with cover", "Technical sheet",
  ]);
  for (const name of ["Academic paper", "Asymmetric grid"]) {
    await page.keyboard.press("ArrowRight");
    await expect(card(page, name)).toBeChecked();
  }
  await page.keyboard.press("ArrowRight");
  const second = card(page, "Bold colour");
  await expect(second).toBeChecked();
  await expect(source(page)).toHaveValue(/theme: bold@1\.0/);
  // The preview is drawn again a moment later, and the focus stays.
  await expect(preview(page).locator("th").first()).toHaveCSS("background-color", "rgb(163, 25, 91)");
  await expect(second).toBeFocused();
  await page.keyboard.press("ArrowRight");
  const next = card(page, "Formal letter and contract");
  await expect(next).toBeChecked();
  await expect(next).toBeFocused();
  // Shift and Tab leave the group. Safari moves past buttons only with Option.
  await page.keyboard.press(browserName === "webkit" ? "Alt+Shift+Tab" : "Shift+Tab");
  await expect(page.getByRole("button", { name: "Undo" })).toBeFocused();
  // Undo goes back to the text before the first of the choices, and the focus
  // goes to the card of that style.
  await page.keyboard.press("Enter");
  await expect(source(page)).toHaveValue(before);
  await expect(card(page, "Straventa")).toBeChecked();
  await expect(card(page, "Straventa")).toBeFocused();
  await expect(page.locator(".style-status")).toHaveText("Style: Straventa");
});

test("the status is written once for each choice, and undo and preview stay in view", async ({ page }) => {
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  await page.locator(".style-status").evaluate((status) => {
    Object.assign(window, { said: 0 });
    new MutationObserver(() => ((window as unknown as { said: number }).said += 1)).observe(status, { childList: true });
  });
  // The last card, far from the top.
  await page.locator(".style-card").filter({ hasText: "Technical sheet" }).click();
  await expect(preview(page).locator("th").first()).toBeAttached();
  await expect.poll(() => families(page)).toContain("Archivo Narrow");
  // The check runs after 250 ms and updates the panel again.
  await page.waitForTimeout(600);
  expect(await page.evaluate(() => (window as unknown as { said: number }).said)).toBe(1);
  await expect(page.getByRole("button", { name: "Undo" })).toBeInViewport({ ratio: 1 });
  if (page.viewportSize()!.width >= 960) await expect(preview(page)).toBeInViewport({ ratio: 0.9 });
});

test("the preview follows a check that comes after the tab is opened", async ({ page }) => {
  await open(page, "sprint-shop-en");
  const text = await source(page).inputValue();
  await source(page).fill(text.replace(/^title:.*\n/m, ""));
  await page.getByRole("tab", { name: "Preview" }).click();
  await expect(page.getByText("Fix the errors to see the preview.")).toBeVisible();
  // The last error is fixed and the tab opened before the check runs.
  await page.evaluate((fixed) => {
    const area = document.querySelector("textarea")!;
    area.value = fixed;
    area.dispatchEvent(new Event("input"));
    document.getElementById("tab-style")!.click();
  }, text);
  await expect(preview(page).locator("h1")).toBeVisible();
});

test("a broken or unknown style is said, and a sealed file only shows the cards", async ({ page }) => {
  await page.goto("/editor.html");
  await source(page).fill("---\nformat: 1\ntheme: office@1.0\n---\n");
  await page.getByRole("tab", { name: "Style" }).click();
  await expect(page.getByText("This document names office@1.0, which this editor does not have.")).toBeVisible();
  await expect(page.locator(".style-card input:checked")).toHaveCount(0);
  await expect(source(page)).toHaveValue(/office@1\.0/);

  await source(page).fill("---\nformat: 1\nbroken\n---\n");
  await expect(page.getByText("Fix the lines between the two --- first.")).toBeVisible();
  await expect(page.locator(".style-view fieldset")).toHaveAccessibleDescription("Fix the lines between the two --- first.");
  await expect(card(page, "Straventa")).toBeDisabled();

  page.once("dialog", (dialog) => void dialog.accept());
  await page.getByLabel("Open a file").setInputFiles("../conformance/seal/cases/complete/sealed.tegasx");
  await expect(page.getByText("It is shown read-only")).toBeVisible();
  await page.getByRole("tab", { name: "Style" }).click();
  await expect(card(page, "Straventa")).toBeDisabled();
  await expect(card(page, "Straventa")).toBeChecked();
  await expect(page.locator(".style-view fieldset")).toHaveAccessibleDescription("This file is read-only, so its style cannot be changed.");
});

test("a font that cannot be loaded is said, not replaced in silence", async ({ page }) => {
  await page.route("**/*.ttf", (route) => route.abort());
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  await card(page, "Academic paper").check();
  await expect(page.getByText("The font STIX Two Text could not be loaded")).toBeVisible();
});

test("the cards stand two in a row on a phone, the preview beside them on a wide screen, and the app leads to the project site", async ({ page }) => {
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  const cards = page.locator(".style-card");
  await expect(cards).toHaveCount(11);
  const lefts = () => cards.evaluateAll((all) => all.slice(0, 3).map((c) => c.getBoundingClientRect().left));
  const width = page.viewportSize()!.width;
  const left = await lefts();
  if (width < 560) expect([left[1]! > left[0]!, left[2]]).toEqual([true, left[0]]);
  else if (width < 960) expect(left[1]!).toBeGreaterThan(left[0]!);
  else {
    // The panel is narrow beside the text: one column of cards, then the preview.
    expect(left).toEqual([left[0], left[0], left[0]]);
    const card = (await cards.first().boundingBox())!;
    expect((await preview(page).boundingBox())!.x).toBeGreaterThan(card.x + card.width);
    // With the whole width the cards stand side by side again.
    const full = page.viewportSize()!;
    await page.setViewportSize({ width: 900, height: full.height });
    const wide = await lefts();
    expect(wide[1]!).toBeGreaterThan(wide[0]!);
    await fits(page);
    await page.setViewportSize(full);
  }
  // No name takes three lines.
  for (const name of await page.locator(".style-name b").all()) {
    expect(await name.evaluate((b) => b.getBoundingClientRect().height / parseFloat(getComputedStyle(b).lineHeight))).toBeLessThan(2.5);
  }
  await fits(page);
  const site = page.getByRole("contentinfo").getByRole("link", { name: "Project website" });
  await expect(site).toHaveAttribute("href", "https://straventa.github.io/tegas/");
  await page.getByLabel("Language").selectOption("id");
  await expect(page.getByRole("contentinfo").getByRole("link", { name: "Situs proyek" })).toHaveAttribute(
    "href",
    "https://straventa.github.io/tegas/id/",
  );
});

test("the pictures are loaded only when the Style tab is opened", async ({ page }) => {
  const pictures: string[] = [];
  page.on("request", (r) => r.url().includes("/styles/") && pictures.push(r.url()));
  await open(page, "sprint-shop-en");
  await page.waitForLoadState("networkidle");
  expect(pictures).toEqual([]);
  await expect(page.locator(".style-card")).toHaveCount(0);
  await page.getByRole("tab", { name: "Style" }).click();
  await expect.poll(() => pictures.length).toBeGreaterThan(0);
});

test("undo never throws away what was typed just before it", async ({ page }) => {
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  await card(page, "Bold colour").check();
  // Typed and undone before the editor has checked the text.
  await page.evaluate(() => {
    const area = document.querySelector("textarea")!;
    area.value += "\nTyped.\n";
    area.dispatchEvent(new Event("input"));
    [...document.querySelectorAll<HTMLButtonElement>(".style-view button")].find((b) => b.textContent === "Undo")!.click();
  });
  await expect(source(page)).toHaveValue(/theme: bold@1\.0[\s\S]*\nTyped\.\n$/);
  await expect(page.getByRole("button", { name: "Undo" })).toBeHidden();
});

test("no empty band before the first choice, and no outline is cut off", async ({ page }, info) => {
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  await expect(page.locator(".style-status")).toHaveText("Style: Straventa");
  const words = (await page.getByText("Choose how the document looks.").boundingBox())!;
  const first = (await page.locator(".style-card").first().boundingBox())!;
  const row = (await page.locator(".style-view .row").boundingBox())!;
  // The row holds the status, and the cards follow it.
  expect(first.y - (row.y + row.height)).toBeLessThan(12);
  expect(row.y - (words.y + words.height)).toBeLessThan(24);

  // With the keyboard, to a card and back: the whole outline is in view, also
  // in the smallest window that has the preview beside the cards.
  await card(page, "Straventa").focus();
  const desktop = page.viewportSize()!.width >= 960;
  for (const size of desktop ? [{ width: 960, height: 700 }, page.viewportSize()!] : []) {
    await page.setViewportSize(size);
    for (const key of ["ArrowRight", "ArrowRight", "ArrowRight", "ArrowLeft"]) await page.keyboard.press(key);
    await page.waitForTimeout(600);
    await expect(page.locator(".style-card:has(input:focus)")).toHaveCSS("outline-style", "solid");
    const cut = await page.evaluate(() => {
      const label = document.activeElement!.closest(".style-card")!.getBoundingClientRect();
      const column = document.querySelector(".style-pick")!.getBoundingClientRect();
      const under = document.querySelector(".style-view .row")!.getBoundingClientRect();
      // The outline is 2 px wide, 2 px from the card.
      return {
        left: column.left - (label.left - 4),
        right: label.right + 4 - column.right,
        top: Math.max(column.top, under.bottom) - (label.top - 4),
        bottom: label.bottom + 4 - column.bottom,
      };
    });
    for (const [side, by] of Object.entries(cut)) expect(by, `${size.width}: ${side}`).toBeLessThan(1);
  }
  if (!desktop) for (const key of ["ArrowRight", "ArrowRight"]) await page.keyboard.press(key);
  await expect(page.locator(".style-card input:focus")).toBeChecked();
  await shot(page, info, "style-focus");
});

test("beside the text the preview has the height of the panel and shows the whole first page", async ({ page }) => {
  await open(page, "uat-payment-page-en");
  await page.getByRole("tab", { name: "Style" }).click();
  await expect(preview(page).locator("h1")).toBeVisible();
  const note = page.getByText("The PDF can also have a frame");
  if (page.viewportSize()!.width < 960) return;
  const panel = (await page.locator("#panel").boundingBox())!;
  const box = (await preview(page).boundingBox())!;
  const under = (await note.boundingBox())!;
  expect(under.y).toBeGreaterThanOrEqual(box.y + box.height - 1);
  expect(box.height + under.height).toBeGreaterThan(panel.height - 16);
  // A4 is 1.414 times as tall as it is wide.
  await expect
    .poll(async () => (await preview(page).locator("main").boundingBox())!.width * 1.414)
    .toBeLessThan(box.height + 2);
  // Still text for a screen reader.
  await expect(preview(page).getByRole("heading", { name: "Payment page UAT" })).toBeAttached();
  await expect(page.getByRole("region", { name: "Preview" })).toContainText("Five tests ran on the payment page.");
});

test("on a narrow screen a button by the status goes to the preview", async ({ page }) => {
  await open(page, "sprint-shop-en");
  await page.getByRole("tab", { name: "Style" }).click();
  const go = page.getByRole("button", { name: "See preview" });
  if (page.viewportSize()!.width >= 960) return expect(go).toBeHidden();
  await page.locator(".style-card").filter({ hasText: "Technical sheet" }).click();
  await expect(go).toBeInViewport({ ratio: 1 });
  await expect(preview(page)).not.toBeInViewport({ ratio: 0.5 });
  await go.click();
  await expect(preview(page)).toBeInViewport({ ratio: 0.9 });
  await expect(preview(page)).toBeFocused();
  // A check that ends now draws the preview again, and nothing moves.
  await source(page).dispatchEvent("input");
  await page.waitForTimeout(600);
  await expect(preview(page)).toBeFocused();
  await expect(preview(page)).toBeInViewport({ ratio: 0.9 });
});
