/** The frame of both pages and small helpers. No HTML text is ever built from
 * data: elements are made one by one, and text goes in as text. */
import "@fontsource-variable/newsreader";
import "@fontsource-variable/hanken-grotesk";
import "@fontsource-variable/jetbrains-mono";
import "./tokens.css";
import "./app.css";
import { translate, type Key, type Lang } from "./i18n.ts";

function stored(name: string): string | null {
  try {
    return localStorage.getItem(name);
  } catch {
    return null;
  }
}

export function keep(name: string, value: string): void {
  try {
    localStorage.setItem(name, value);
  } catch {
    // A private window may refuse. The page still works for this visit.
  }
}

export { stored };

export let lang: Lang =
  (stored("tegas.lang") as Lang | null) ?? (navigator.language.startsWith("id") ? "id" : "en");

export function t(key: Key, values?: Record<string, string | number>): string {
  return translate(lang, key, values);
}

type Child = Node | string | null | undefined | false;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attributes: Record<string, string | boolean | ((event: Event) => void)> = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (typeof value === "function") element.addEventListener(name, value);
    else if (value === true) element.setAttribute(name, "");
    else if (value !== false) element.setAttribute(name, value);
  }
  element.append(...children.filter((c): c is Node | string => Boolean(c)));
  return element;
}

export function button(
  label: string,
  kind: "primary" | "secondary" | "quiet",
  onClick: () => void,
  attributes: Record<string, string | boolean> = {},
): HTMLButtonElement {
  return h("button", { type: "button", class: `btn ${kind}`, ...attributes, click: onClick }, label);
}

let next = 0;

/** A labelled control with an optional hint. */
export function field(label: string, control: HTMLElement, hint?: string): HTMLDivElement {
  control.id ||= `f${++next}`;
  const help = hint ? h("p", { class: "hint", id: `${control.id}-hint` }, hint) : null;
  if (help) control.setAttribute("aria-describedby", help.id);
  return h("div", { class: "field" }, h("label", { for: control.id }, label), control, help);
}

export function fileInput(
  accept: string,
  onFiles: (files: File[]) => void,
  multiple = false,
): HTMLInputElement {
  const input = h("input", { type: "file", accept, multiple });
  input.addEventListener("change", () => {
    const files = [...(input.files ?? [])];
    if (files.length) onFiles(files);
    input.value = "";
  });
  return input;
}

export function alertBox(kind: "info" | "warn" | "bad" | "good", ...children: Child[]): HTMLDivElement {
  return h("div", { class: `alert ${kind}`, role: kind === "bad" ? "alert" : "status" }, ...children);
}

/** The message of anything thrown, also the JSON of the WebAssembly module. */
export function why(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error);
  try {
    const parsed: unknown = JSON.parse(text);
    if (parsed && typeof parsed === "object" && "message" in parsed) return String(parsed.message);
  } catch {
    // Not JSON.
  }
  return text;
}

export function save(name: string, bytes: Uint8Array | string, type = "application/octet-stream"): void {
  const url = URL.createObjectURL(new Blob([bytes as BlobPart], { type }));
  h("a", { href: url, download: name }).click();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

function applyTheme(theme: string): void {
  if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme;
  else delete document.documentElement.dataset.theme;
}

/** Draws the header and calls `draw` again when the language changes. */
export function frame(page: "sign" | "editor", draw: (main: HTMLElement) => void): void {
  const header = document.querySelector<HTMLElement>("header.top")!;
  const main = document.getElementById("main")!;
  applyTheme(stored("tegas.theme") ?? "");

  const paint = () => {
    document.documentElement.lang = lang;
    document.querySelector(".skip")!.textContent = t("skip");
    const choose = (
      label: Key,
      current: string,
      options: [string, string][],
      changed: (value: string) => void,
    ) => {
      const select = h("select", { "aria-label": t(label) });
      for (const [value, text] of options) select.append(h("option", { value }, text));
      select.value = current;
      select.addEventListener("change", () => changed(select.value));
      return select;
    };
    const link = (name: "sign" | "editor", href: string, label: Key) =>
      h("a", { href, ...(page === name ? { "aria-current": "page" } : {}) }, t(label));
    header.replaceChildren(
      h("span", { class: "brand" }, "Tegas"),
      h("nav", {}, link("sign", "./index.html", "navSign"), link("editor", "./editor.html", "navEdit")),
      h(
        "div",
        { class: "prefs" },
        choose("language", lang, [["en", "English"], ["id", "Indonesia"]], (value) => {
          lang = value as Lang;
          keep("tegas.lang", lang);
          paint();
        }),
        choose(
          "theme",
          stored("tegas.theme") ?? "",
          [["", `${t("theme")}: ${t("themeSystem")}`], ["light", t("themeLight")], ["dark", t("themeDark")]],
          (value) => {
            keep("tegas.theme", value);
            applyTheme(value);
          },
        ),
      ),
      h("p", { class: "banner" }, t("preview")),
    );
    draw(main);
  };
  paint();
}
