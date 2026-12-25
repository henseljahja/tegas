/** The Style tab of the editor: one card for each style, and the document in the
 * chosen one. */
import { translate, type Key, type Lang } from "./i18n.ts";
import { button, h, lang, t } from "./ui.ts";
import type { Tegas } from "./wasm.ts";

/** The name of a style and who it is for. */
export function styleWords(id: string, of: Lang): { name: string; about: string } {
  const slug = id.split("@")[0]!;
  return {
    name: translate(of, `styleName_${slug}` as Key),
    about: translate(of, `styleFor_${slug}` as Key),
  };
}

export interface StyleSource {
  /** The text in the editor. */
  text(): string;
  /** Puts another text in the editor. */
  replace(text: string): void;
  readOnly: boolean;
  /** The document in its style, or why there is none. */
  preview(): Node[];
}

/** The panel is made once for each drawing of the editor and then only updated,
 * so that the chosen card keeps the focus. */
export function styleView(tegas: Tegas, source: StyleSource) {
  // The default style first, the others by the name that is shown.
  const ids = (JSON.parse(tegas.styles()) as { id: string }[])
    .map((s) => s.id)
    .sort(
      (a, b) =>
        Number(b.startsWith("straventa@")) - Number(a.startsWith("straventa@")) ||
        styleWords(a, lang).name.localeCompare(styleWords(b, lang).name, lang),
    );
  /** The style of the last choice, the text it made, and the text before the
   * first of a row of choices, if it can be gone back to. */
  let said: { id: string; after: string; before: string | null } | null = null;
  const radios = ids.map((id) => {
    const slug = id.split("@")[0]!;
    const { name, about } = styleWords(id, lang);
    const input = h("input", {
      type: "radio",
      name: "style",
      id: `style-${slug}`,
      value: id,
      "aria-labelledby": `style-${slug}-name`,
      "aria-describedby": `style-${slug}-for`,
    });
    input.addEventListener("change", () => {
      const text = source.text();
      // Arrow keys choose each card that they pass, so undo goes past them all.
      const before = said?.after === text && said.before !== null ? said.before : text;
      try {
        const after = tegas.set_theme(text, id);
        said = { id, after, before };
        source.replace(after);
        say(id);
        // The status has grown, and could now lie over the card.
        reveal(card);
      } catch {
        // The front matter broke since the cards were drawn.
        update();
      }
    });
    const card = h(
      "label",
      { class: "style-card", for: input.id },
      h("img", { src: `./styles/${slug}.png`, alt: "", width: "240", height: "339" }),
      h("span", { class: "style-name" }, input, h("b", { id: `style-${slug}-name` }, name)),
      h("span", { class: "hint", id: `style-${slug}-for` }, about),
      h("span", { class: "style-chosen", "aria-hidden": "true" }, `✓ ${t("styleChosen")}`),
    );
    // For the keyboard: an outline, and the whole card in view and not under the
    // status. A key is let go after the browser has scrolled to the radio, and
    // WebKit does not call the focus of an arrow key visible.
    input.addEventListener("keyup", () => {
      card.classList.add("keyed");
      reveal(card);
    });
    input.addEventListener("blur", () => card.classList.remove("keyed"));
    return { id, input, card };
  });
  const note = h("p", { class: "hint", id: "style-note" });
  const set = h("fieldset", { "aria-describedby": note.id }, h("legend", { class: "sr" }, t("tabStyle")), h("div", { class: "style-cards" }, ...radios.map((r) => r.card)));
  const status = h("p", { role: "status", class: "style-status" });
  const undo = button(t("styleUndo"), "secondary", () => {
    if (!said?.before) return;
    const { id: chosen, after, before } = said;
    // Text typed just now, before the next update, is never thrown away.
    if (source.text() === after) {
      said = { id: tegas.style_of(before), after: before, before: null };
      source.replace(before);
    }
    update();
    // The button is gone, so the focus goes to the card of the style that is back.
    (radios.find((r) => r.input.checked) ?? radios.find((r) => r.id === chosen))?.input.focus();
  });
  const shown = h("div", { class: "style-shown" });
  // Below the cards on a narrow screen.
  const toPreview = button(t("styleSeePreview"), "secondary", () => {
    const host = shown.querySelector<HTMLElement>(".preview") ?? shown;
    host.scrollIntoView();
    host.focus({ preventScroll: true });
  });
  toPreview.classList.add("style-to-preview");
  const row = h("div", { class: "row" }, status, toPreview, undo);
  /** The whole card in view, and not under the status. */
  function reveal(card: HTMLElement): void {
    card.style.scrollMargin = `${row.offsetHeight + 4}px 0 4px`;
    card.scrollIntoView({ block: "nearest" });
  }
  // Under the preview on a narrow screen, where the status has scrolled away.
  const toCards = button(t("styleBack"), "secondary", () => {
    const at = radios.find((r) => r.input.checked) ?? radios[0]!;
    at.input.focus({ preventScroll: true });
    reveal(at.card);
  });
  toCards.classList.add("style-to-cards");
  const root = h(
    "div",
    { class: "style-view" },
    h("div", { class: "style-pick" }, h("p", {}, t("styleChoose")), note, row, set),
    h("div", { class: "style-beside" }, shown, toCards, h("p", { class: "hint" }, t("stylePdfNote"))),
  );

  /** Side by side with the cards, the whole first page is in view, made small.
   * It stays text, so a screen reader reads it as before. */
  const wide = matchMedia("(min-width: 960px)");
  const fit = new ResizeObserver(([entry]) => {
    const host = entry!.target as HTMLElement;
    const page = host.shadowRoot?.querySelector("main");
    if (!page || !host.clientWidth) return;
    if (!wide.matches) return void (page.style.zoom = "");
    // The full width of the page, as its own style says it. A4 is √2 times as tall.
    const style = getComputedStyle(page);
    const full = [style.maxWidth, style.paddingLeft, style.paddingRight].reduce((n, v) => n + parseFloat(v), 0);
    page.style.zoom = String(Math.min(1, host.clientWidth / full, host.clientHeight / (full * Math.SQRT2)));
  });

  /** `named` is the style of the text, shown when nothing was chosen here. */
  function say(named: string | null): void {
    const id = said?.id ?? (named !== null && ids.includes(named) ? named : null);
    const name = id && (ids.includes(id) ? styleWords(id, lang).name : id);
    const text = name ? t("styleSet", { name }) : "";
    // Writing the same text again would be read aloud again.
    if (status.textContent !== text) status.textContent = text;
    undo.hidden = !said?.before || said.before === said.after;
  }

  /** What was last drawn, so that the preview is made only after a change. */
  let drawn: string | undefined;
  function update(): void {
    const text = source.text();
    // Another edit ends the undo: it would throw that edit away.
    if (said && said.after !== text) said = null;
    let named: string | null = null;
    try {
      named = tegas.style_of(text);
    } catch {
      named = null;
    }
    say(named);
    set.disabled = source.readOnly || named === null;
    for (const r of radios) r.input.checked = r.id === named;
    const why = source.readOnly ? t("styleReadOnly") : named === null ? t("styleBroken") : "";
    const unknown = named === null || ids.includes(named) ? "" : t("styleUnknown", { id: named });
    note.textContent = [why, unknown].filter(Boolean).join(" ");
    note.hidden = !note.textContent;
    if (drawn === text) return;
    drawn = text;
    const old = shown.querySelector(".preview");
    const read = old?.scrollTop ?? 0;
    const focused = old !== null && old === document.activeElement;
    shown.replaceChildren(...source.preview());
    const host = shown.querySelector<HTMLElement>(".preview");
    fit.disconnect();
    if (!host) return;
    host.scrollTop = read;
    fit.observe(host);
    if (focused) host.focus({ preventScroll: true });
  }

  /** The text was checked again. The preview depends on the result, so the next
   * update draws it even for the same text. */
  function checked(): void {
    drawn = undefined;
  }

  return { root, update, checked };
}
