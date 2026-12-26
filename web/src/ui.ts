/** The frame of both pages and small helpers. No HTML text is ever built from
 * data: elements are made one by one, and text goes in as text. */
import "@fontsource-variable/newsreader";
import "@fontsource-variable/hanken-grotesk";
import "@fontsource-variable/jetbrains-mono";
import byDark from "../../brand/straventa-dark.svg";
import byLight from "../../brand/straventa.svg";
import logoDark from "../../brand/tegas-logo-dark.svg";
import logoLight from "../../brand/tegas-logo.svg";
import "./tokens.css";
import "./app.css";
import { codeId, codeOf } from "./codes.ts";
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

/** A message that is already in the language of the page. `field` is the control
 * that it is about. */
export class Say extends Error {
  content: Node | string;
  field: HTMLElement | undefined;
  constructor(content: Node | string, field?: HTMLElement) {
    super();
    this.content = content;
    this.field = field;
  }
}

/** Text of the engine, which is English only. */
export function english(text: string): HTMLSpanElement {
  return h("span", { lang: "en" }, text);
}

/** An engine message. In Indonesian a message with a known code is translated,
 * and the English one, which names the details, follows. */
export function engineText(message: string, code = codeOf(message)): HTMLSpanElement {
  if (message === t("noAnswer")) return h("span", {}, message);
  const known = lang === "id" && code !== undefined ? codeId[code] : undefined;
  if (known === undefined) return english(message);
  return h("span", {}, `${code} ${known}`, h("small", { class: "detail" }, `${t("detail")}: `, english(message)));
}

/** A text of the page with an engine message in its `{why}` place. */
export function tWhy(key: Key, message: string, values: Record<string, string> = {}): HTMLSpanElement {
  const [before, after] = t(key, { ...values, why: "\u0000" }).split("\u0000");
  return h("span", {}, before, engineText(message), after);
}

/** Ties an error to its field, until the field changes. */
export function invalid(control: HTMLElement, message: HTMLElement): void {
  const described = control.getAttribute("aria-describedby");
  message.id ||= `f${++next}`;
  control.setAttribute("aria-invalid", "true");
  control.setAttribute("aria-describedby", described ? `${described} ${message.id}` : message.id);
  const clear = () => {
    control.removeAttribute("aria-invalid");
    if (described) control.setAttribute("aria-describedby", described);
    else control.removeAttribute("aria-describedby");
  };
  control.addEventListener("input", clear, { once: true });
  control.addEventListener("change", clear, { once: true });
  control.focus();
}

/** One run of a slow action. */
export interface Run {
  /** False once the inputs changed. The run then has nothing to say. */
  current(): boolean;
  progress(text: string): void;
  show(...nodes: (Node | null)[]): void;
}

/** The place for the answer of an action of `source`. The status line is there
 * before it gets text, so that a screen reader reads it. The button stays in the
 * focus order while its action runs. */
export function outputArea(source?: HTMLButtonElement) {
  const status = h("p", { role: "status", class: "status" });
  const body = h("div", { class: "stack" });
  let number = 0;
  let busy = false;
  const rest = () => {
    busy = false;
    status.textContent = "";
    source?.removeAttribute("aria-disabled");
  };
  const show = (...nodes: (Node | null)[]) => {
    status.textContent = "";
    body.replaceChildren(...nodes.filter((n): n is Node => n !== null));
  };
  /** Drops the answer and any run that is still going. */
  const reset = () => {
    number += 1;
    rest();
    body.replaceChildren();
  };
  const fail = (error: unknown) => {
    const message = error instanceof Say ? error.content : engineText(why(error));
    const box = alertBox("bad", h("p", {}, `${t("failed")}: `, message));
    show(box);
    if (error instanceof Say && error.field) invalid(error.field, box);
  };
  const act = async (task: (run: Run) => Promise<void>): Promise<void> => {
    if (busy) return;
    reset();
    busy = true;
    source?.setAttribute("aria-disabled", "true");
    const mine = number;
    const current = () => mine === number;
    status.textContent = t("working");
    try {
      await task({
        current,
        progress: (text) => {
          if (current()) status.textContent = text;
        },
        show: (...nodes) => {
          if (current()) show(...nodes);
        },
      });
    } catch (error) {
      if (current()) fail(error);
    } finally {
      if (current()) rest();
    }
  };
  return { root: h("div", { class: "output" }, status, body), act, show, fail, reset };
}

export function alertBox(kind: "info" | "warn" | "bad" | "good", ...children: Child[]): HTMLDivElement {
  return h("div", { class: `alert ${kind}`, role: kind === "bad" ? "alert" : "status" }, ...children);
}

/** What Chrome, Firefox and Safari say when a request or a module gets no answer. */
const NO_ANSWER = /failed to fetch|network ?error|load failed|dynamically imported module|importing a module/i;

/** The message of anything thrown, also the JSON of the WebAssembly module. */
export function why(error: unknown): string {
  if (error instanceof TypeError && NO_ANSWER.test(error.message)) return t("noAnswer");
  if (error instanceof DOMException && error.name === "TimeoutError") return t("noAnswer");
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

/** Names the page in the tab and in the list of a screen reader. */
export function setTitle(heading: string): void {
  document.title = `${heading} · Tegas`;
}

function applyTheme(theme: string): void {
  if (theme === "light" || theme === "dark") document.documentElement.dataset.theme = theme;
  else delete document.documentElement.dataset.theme;
}

/** A logo of `brand/`, in the file that fits the theme of the page. */
function logo(light: string, dark: string, alt: string, width: number, height: number): HTMLImageElement[] {
  const size = { alt, width: String(width), height: String(height) };
  return [h("img", { class: "on-light", src: light, ...size }), h("img", { class: "on-dark", src: dark, ...size })];
}

/** Draws the header and calls `draw` again when the language changes. */
export function frame(page: "sign" | "editor", draw: (main: HTMLElement) => void): void {
  const header = document.querySelector<HTMLElement>("header.top")!;
  const main = document.getElementById("main")!;
  applyTheme(stored("tegas.theme") ?? "");
  // The line is English in both languages.
  const by = logo(byLight, byDark, "Straventa", 115, 24);
  // The app can be hosted alone, so the address of the project site is whole.
  const site = h("a", { class: "site" });
  const notices = h("a", { href: "THIRD-PARTY-NOTICES.txt", lang: "en" }, "Third-party notices");
  main.after(h("footer", {}, h("p", {}, site, " ", notices), h("a", { class: "by", href: "https://straventa.com", lang: "en" }, "An open source project by ", ...by)));

  const paint = () => {
    document.documentElement.lang = lang;
    document.querySelector(".skip")!.textContent = t("skip");
    site.textContent = t("website");
    site.href = `https://straventa.github.io/tegas/${lang === "id" ? "id/" : ""}`;
    const choose = (
      label: Key,
      current: string,
      options: [string, string][],
      changed: (value: string) => void,
    ) => {
      const select = h("select", { "aria-label": t(label), "data-pref": label });
      // Each language is named in itself.
      const own = label === "language";
      for (const [value, text] of options) select.append(h("option", { value, ...(own ? { lang: value } : {}) }, text));
      select.value = current;
      select.addEventListener("change", () => changed(select.value));
      return select;
    };
    const link = (name: "sign" | "editor", href: string, label: Key) =>
      h("a", { href, ...(page === name ? { "aria-current": "page" } : {}) }, t(label));
    // The header is made again, so the focus is given back.
    const focused = header.querySelector<HTMLElement>("select:focus")?.dataset.pref;
    header.replaceChildren(
      h("span", { class: "brand" }, ...logo(logoLight, logoDark, "Tegas", 96, 28)),
      h("nav", {}, link("sign", "./", "navSign"), link("editor", "./editor.html", "navEdit")),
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
    if (focused) header.querySelector<HTMLElement>(`[data-pref="${focused}"]`)!.focus();
    draw(main);
  };
  paint();
}
