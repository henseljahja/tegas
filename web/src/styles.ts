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
  const ids = (JSON.parse(tegas.styles()) as { id: string }[]).map((s) => s.id);
  /** The text before the last choice, and the one after it. */
  let choice: { before: string; after: string; id: string } | null = null;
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
        choice = { before, after, id };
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
  const note = h("p", { class: "hint" });
  const set = h("fieldset", {}, h("legend", { class: "sr" }, t("tabStyle")), h("div", { class: "style-cards" }, ...radios.map((r) => r.card)));
  const status = h("p", { role: "status", class: "style-status" });
  const undo = button(t("styleUndo"), "secondary", () => {
    if (!choice) return;
    const { before } = choice;
    choice = null;
    say();
    source.replace(before);
  });
  const shown = h("div", {});
  const root = h(
    "div",
    { class: "style-view" },
    h("p", {}, t("styleChoose")),
    note,
    set,
    h("div", { class: "row" }, status, undo),
    h("p", { class: "hint" }, t("stylePdfNote")),
    shown,
  );

  function say(): void {
    status.textContent = choice ? t("styleSet", { name: styleWords(choice.id, lang).name }) : "";
    undo.hidden = !choice;
  }

  /** What was last drawn, so that the preview is made only after a change. */
  let drawn: string | undefined;
  function update(): void {
    const text = source.text();
    // Another edit ends the undo: it would throw that edit away.
    if (choice && choice.after !== text) choice = null;
    say();
    let named: string | null = null;
    try {
      named = tegas.style_of(text);
    } catch {
      named = null;
    }
    set.disabled = source.readOnly || named === null;
    for (const r of radios) r.input.checked = r.id === named;
    note.textContent =
      named === null ? t("styleBroken") : ids.includes(named) ? "" : t("styleUnknown", { id: named });
    note.hidden = !note.textContent;
    if (drawn === text) return;
    drawn = text;
    const read = shown.querySelector(".preview")?.scrollTop ?? 0;
    shown.replaceChildren(...source.preview());
    const host = shown.querySelector(".preview");
    if (host) host.scrollTop = read;
  }

  return { root, update };
}
