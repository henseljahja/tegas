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
  /** The style that the status line names, the text it is true of, and the text
   * to go back to, if there is one. */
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
      const before = source.text();
      try {
        const after = tegas.set_theme(before, id);
        said = { id, after, before };
        source.replace(after);
        say();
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
    return { id, input, card };
  });
  const note = h("p", { class: "hint", id: "style-note" });
  const set = h("fieldset", { "aria-describedby": note.id }, h("legend", { class: "sr" }, t("tabStyle")), h("div", { class: "style-cards" }, ...radios.map((r) => r.card)));
  const status = h("p", { role: "status", class: "style-status" });
  const undo = button(t("styleUndo"), "secondary", () => {
    if (!said?.before) return;
    const { id: chosen, before } = said;
    said = { id: tegas.style_of(before), after: before, before: null };
    source.replace(before);
    update();
    // The button is gone, so the focus goes to the card of the style that is back.
    (radios.find((r) => r.input.checked) ?? radios.find((r) => r.id === chosen))?.input.focus();
  });
  const shown = h("div", {});
  const root = h(
    "div",
    { class: "style-view" },
    h("p", {}, t("styleChoose")),
    note,
    h("div", { class: "row" }, status, undo),
    set,
    h("div", { class: "style-beside" }, h("p", { class: "hint" }, t("stylePdfNote")), shown),
  );

  function say(): void {
    const name = said && (ids.includes(said.id) ? styleWords(said.id, lang).name : said.id);
    const text = name ? t("styleSet", { name }) : "";
    // Writing the same text again would be read aloud again.
    if (status.textContent !== text) status.textContent = text;
    undo.hidden = !said?.before;
  }

  /** What was last drawn, so that the preview is made only after a change. */
  let drawn: string | undefined;
  function update(): void {
    const text = source.text();
    // Another edit ends the undo: it would throw that edit away.
    if (said && said.after !== text) said = null;
    say();
    let named: string | null = null;
    try {
      named = tegas.style_of(text);
    } catch {
      named = null;
    }
    set.disabled = source.readOnly || named === null;
    for (const r of radios) r.input.checked = r.id === named;
    const why = source.readOnly ? t("styleReadOnly") : named === null ? t("styleBroken") : "";
    const unknown = named === null || ids.includes(named) ? "" : t("styleUnknown", { id: named });
    note.textContent = [why, unknown].filter(Boolean).join(" ");
    note.hidden = !note.textContent;
    if (drawn === text) return;
    drawn = text;
    const read = shown.querySelector(".preview")?.scrollTop ?? 0;
    shown.replaceChildren(...source.preview());
    const host = shown.querySelector(".preview");
    if (host) host.scrollTop = read;
  }

  /** The text was checked again. The preview depends on the result, so the next
   * update draws it even for the same text. */
  function checked(): void {
    drawn = undefined;
  }

  return { root, update, checked };
}
