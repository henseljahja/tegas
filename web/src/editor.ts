/** The editor: `.tegas` text with live checks, safe fixes, preview and export. */
import list from "../../conformance/samples/samples.json";
import type { Key } from "./i18n.ts";
import { previewHost } from "./preview.ts";
import { styleView } from "./styles.ts";
import { templateTitle } from "./templates.ts";
import { alertBox, button, engineText, english, field, fileInput, frame, h, lang, save, setTitle, t, why } from "./ui.ts";
import { core, type Tegas } from "./wasm.ts";

interface Diagnostic {
  code: string;
  severity: "error" | "warning";
  line: number;
  column: number;
  fix: "safe" | "meaning";
  message: string;
}

interface Block {
  id: string;
  title: string;
  line: number;
  formats: string[];
}

interface Check {
  diagnostics: Diagnostic[];
  blocks: Block[];
  errors: number;
}

/** The sample documents of the repository, one for each type and language. */
const samples = import.meta.glob("../../conformance/samples/*.tegas", {
  query: "?raw",
  import: "default",
}) as Record<string, () => Promise<string>>;

/** Made-up files for the samples that name some, so that they start clean. */
const exampleFiles = import.meta.glob("./examples/**/*", {
  query: "?url",
  import: "default",
}) as Record<string, () => Promise<string>>;

async function examplesOf(sample: string): Promise<[string, Uint8Array][]> {
  const names = list.find((s) => s.file === sample)?.attachments ?? [];
  return Promise.all(
    names.map(async (name): Promise<[string, Uint8Array]> => {
      const answer = await fetch(await exampleFiles[`./examples/${name}`]!());
      if (!answer.ok) throw new Error(`${name}: HTTP ${answer.status}`);
      return [name, new Uint8Array(await answer.arrayBuffer())];
    }),
  );
}

const extensions: Record<string, string> = {
  md: "md",
  latex: "tex",
  csv: "csv",
  xlsx: "xlsx",
  json: "json",
  yaml: "yaml",
  toml: "toml",
  env: "env",
  properties: "properties",
  openapi: "openapi.json",
  "openapi-yaml": "openapi.yaml",
  "json-schema": "schema.json",
  proto: "proto",
  compose: "compose.yaml",
  kubernetes: "k8s.yaml",
};

const formatName: Record<string, string> = {
  md: "Markdown",
  latex: "LaTeX",
  csv: "CSV",
  xlsx: "Excel",
  json: "JSON",
  yaml: "YAML",
  toml: "TOML",
  env: "env",
  properties: "properties",
  openapi: "OpenAPI (JSON)",
  "openapi-yaml": "OpenAPI (YAML)",
  "json-schema": "JSON Schema",
  proto: "proto",
  compose: "Docker Compose",
  kubernetes: "Kubernetes",
};

const blockKind: Record<string, Key> = {
  table: "blockTable",
  record: "blockRecord",
  operation: "blockOperation",
  data: "blockData",
  document: "blockDocument",
};

const state = {
  text: "",
  saved: "",
  name: "document.tegas",
  readOnly: false,
  files: new Map<string, Uint8Array>(),
  /** The names in `files` that came with a template, not from the user. */
  examples: new Set<string>(),
  tab: "preview" as "problems" | "preview" | "style" | "export",
  /** Kept when the panel is drawn again after a check. */
  block: "",
  format: "",
};

let main: HTMLElement;

function names(): string {
  return [...state.files.keys()].join("\n");
}

async function openFile(file: File): Promise<void> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  if (/\.tegasx$/i.test(file.name)) {
    const tegas = await core();
    state.text = new TextDecoder().decode(tegas.sealed_file(bytes, "document.tegas"));
    state.files = new Map(
      (JSON.parse(tegas.open(bytes)) as { attachments: { name: string }[] }).attachments.map((a) => [
        a.name,
        tegas.sealed_file(bytes, `attachments/${a.name}`),
      ]),
    );
    state.examples.clear();
    state.readOnly = true;
    state.name = file.name.replace(/x$/i, "");
  } else {
    // An own document must not pass with a file that the user never chose.
    for (const name of state.examples) state.files.delete(name);
    state.examples.clear();
    state.text = new TextDecoder().decode(bytes);
    state.readOnly = false;
    state.name = file.name;
  }
  state.saved = state.text;
}

function mayReplace(): boolean {
  return state.readOnly || state.text === state.saved || confirm(t("discard"));
}

/** `focus` is the control to go back to when the editor is drawn again. */
function draw(tegas: Tegas, focus?: "text" | "open" | "attach"): void {
  setTitle(t("editorTitle"));
  const messages = h("p", { role: "alert" });
  const gutter = h("div", { class: "gutter", "aria-hidden": "true" });
  const beside = h("div", { class: "beside", "aria-hidden": "true" });
  const area = h("textarea", {
    "aria-label": t("source"),
    spellcheck: "false",
    autocapitalize: "off",
    autocomplete: "off",
    wrap: "off",
    readonly: state.readOnly,
  });
  area.value = state.text;
  // A file is read from its start.
  area.setSelectionRange(0, 0);
  const summary = h("p", { role: "status" });
  const panel = h("div", { role: "tabpanel", id: "panel" });
  // The focused button goes away when the fixes are in.
  let fixed = false;
  const fix = button(t("safeFix"), "secondary", () => {
    fixed = true;
    try {
      replace(tegas.format(new TextEncoder().encode(area.value)));
    } catch (error) {
      messages.replaceChildren(english(why(error)));
    }
  });
  let result: Check = { diagnostics: [], blocks: [], errors: 0 };

  /** Puts a new text in the field. The browser may drop its own undo history. */
  function replace(text: string): void {
    area.value = text;
    changed();
  }

  function goTo(line: number, column: number): void {
    const lines = area.value.split("\n");
    const start = lines.slice(0, line - 1).reduce((n, l) => n + l.length + 1, 0) + column - 1;
    area.focus();
    area.setSelectionRange(start, start);
    area.scrollTop = Math.max(0, (line - 4) * 22);
  }

  function lines(): void {
    const first = new Map<number, Diagnostic>();
    for (const d of result.diagnostics) {
      if (!first.has(d.line) || d.severity === "error") first.set(d.line, d);
    }
    const count = area.value.split("\n").length;
    const numbers: Node[] = [];
    const notes: Node[] = [];
    for (let line = 1; line <= count; line += 1) {
      const d = first.get(line);
      // A letter as well as a colour.
      const mark = d ? (d.severity === "error" ? "E " : "W ") : "";
      numbers.push(h("div", d ? { class: d.severity } : {}, mark + line));
      notes.push(h("div", d ? { class: d.severity, title: d.message, lang: "en" } : {}, d?.message ?? ""));
    }
    // Room for the horizontal scroll bar of the text.
    numbers.push(h("div", {}), h("div", {}));
    notes.push(h("div", {}), h("div", {}));
    gutter.replaceChildren(...numbers);
    beside.replaceChildren(...notes);
    // Without notes the text has the whole width.
    beside.hidden = first.size === 0;
    scroll();
  }

  function scroll(): void {
    gutter.scrollTop = beside.scrollTop = area.scrollTop;
  }

  function problems(): Node[] {
    if (!result.diagnostics.length) return [h("p", {}, t("noProblems"))];
    return [
      h(
        "ul",
        { class: "problems" },
        ...result.diagnostics.slice(0, 200).map((d) =>
          h(
            "li",
            { class: d.severity },
            h(
              "button",
              { type: "button", class: "jump", click: () => goTo(d.line, d.column) },
              h("b", {}, `${t(d.severity)} ${d.code}`),
              ` · ${t("line", { line: d.line })}: `,
              english(d.message),
            ),
          ),
        ),
      ),
      h("p", { class: "hint" }, t("englishNote")),
    ];
  }

  function preview(): Node[] {
    if (result.errors) return [h("p", {}, t("previewNeedsNoErrors"))];
    try {
      const made = new tegas.Preview();
      for (const [name, bytes] of state.files) made.attach(name, bytes.slice());
      const source = new TextEncoder().encode(area.value);
      const html = made.html(source);
      const leftOut = made.left_out(source);
      made.free();
      return [previewHost(html, t("tabPreview"), leftOut)];
    } catch (error) {
      return [alertBox("bad", h("p", {}, english(why(error))))];
    }
  }

  function exporter(): Node[] {
    if (result.errors) return [h("p", {}, t("exportNeedsNoErrors"))];
    // The ids are kept, so that a new panel can give the focus back.
    const block = h("select", { id: "export-block" });
    for (const b of result.blocks) {
      block.append(h("option", { value: b.id }, `${t(blockKind[b.id.split(":")[0]!]!)}: ${b.title}`));
    }
    if (result.blocks.some((b) => b.id === state.block)) block.value = state.block;
    const format = h("select", { id: "export-format" });
    const formats = () => {
      state.block = block.value;
      const chosen = result.blocks.find((b) => b.id === block.value)!;
      format.replaceChildren(...chosen.formats.map((f) => h("option", { value: f }, formatName[f] ?? f)));
      if (chosen.formats.includes(state.format)) format.value = state.format;
    };
    block.addEventListener("change", formats);
    format.addEventListener("change", () => (state.format = format.value));
    formats();
    const output = h("div", {});
    const run = (allow: string) => {
      output.replaceChildren();
      try {
        const source = new TextEncoder().encode(area.value);
        if (block.value === "document:") {
          const made = new tegas.Preview();
          let bytes: Uint8Array;
          try {
            for (const [name, file] of state.files) made.attach(name, file.slice());
            bytes = made.document(source, format.value);
          } finally {
            made.free();
          }
          // LaTeX with pictures is a zip.
          const zip = format.value === "latex" && bytes[0] === 0x50 && bytes[1] === 0x4b;
          save(`${state.name.replace(/\.tegas$/i, "")}.${zip ? "zip" : extensions[format.value]}`, bytes);
          return;
        }
        const bytes = tegas.export_block(source, names(), block.value, format.value, allow);
        const stem = block.value.split(":")[1]!;
        const base = block.value.startsWith("table:") ? `table-${Number(stem) + 1}` : stem;
        save(`${base}.${extensions[format.value]}`, bytes);
      } catch (error) {
        const text = why(error);
        const loss = /allow `([a-z-]+)`/.exec(text)?.[1];
        output.replaceChildren(
          alertBox("bad", h("p", {}, english(text)), h("p", { class: "hint" }, t("englishNote")), loss ? button(t("exportAnyway"), "secondary", () => run(`${allow}\n${loss}`)) : null),
        );
      }
    };
    return [field(t("block"), block), field(t("format"), format), button(t("export"), "secondary", () => run(""), { id: "export-run" }), output];
  }

  // Made when the tab is first opened, so that the pictures are loaded only then.
  let style: ReturnType<typeof styleView> | undefined;

  const order = ["problems", "preview", "style", "export"] as const;
  const labels = { problems: "tabProblems", preview: "tabPreview", style: "tabStyle", export: "tabExport" } as const;
  const tabs = order.map((name) => {
    const label: Key = labels[name];
    const tab = h("button", { type: "button", role: "tab", id: `tab-${name}`, "aria-controls": "panel" }, t(label));
    tab.addEventListener("click", () => {
      state.tab = name;
      show();
    });
    return tab;
  });
  const tablist = h("div", { class: "tabs", role: "tablist" }, ...tabs);
  tablist.addEventListener("keydown", (event) => {
    const at = order.indexOf(state.tab);
    const count = order.length;
    const to = { ArrowRight: (at + 1) % count, ArrowLeft: (at + count - 1) % count, Home: 0, End: count - 1 }[event.key];
    if (to === undefined) return;
    event.preventDefault();
    state.tab = order[to]!;
    show();
    tabs[order.indexOf(state.tab)]!.focus();
  });

  function show(): void {
    order.forEach((name, i) => {
      tabs[i]!.setAttribute("aria-selected", String(name === state.tab));
      tabs[i]!.tabIndex = name === state.tab ? 0 : -1;
    });
    panel.setAttribute("aria-labelledby", `tab-${state.tab}`);
    // The preview is made again after each change, and stays where it was read.
    const read = panel.querySelector(".preview")?.scrollTop ?? 0;
    if (state.tab === "style") {
      style ??= styleView(tegas, { text: () => area.value, replace, readOnly: state.readOnly, preview });
      // Not made again, so that the chosen card keeps the focus.
      if (style.root.parentNode !== panel) panel.replaceChildren(style.root);
      style.update();
    } else {
      panel.replaceChildren(...(state.tab === "problems" ? problems() : state.tab === "preview" ? preview() : exporter()));
      const shown = panel.querySelector(".preview");
      if (shown) shown.scrollTop = read;
    }
    // A panel of text only is still a stop for the keyboard.
    if (panel.querySelector("button, select, [tabindex]")) panel.removeAttribute("tabindex");
    else panel.tabIndex = 0;
  }

  function check(): void {
    result = JSON.parse(tegas.check(new TextEncoder().encode(area.value), names())) as Check;
    const warnings = result.diagnostics.length - result.errors;
    const counts = result.diagnostics.length
      ? t("problemCount", { errors: result.errors, warnings })
      : t("noProblems");
    // Writing the same text again would be read aloud again.
    if (summary.textContent !== counts) summary.textContent = counts;
    const count = result.diagnostics.length;
    tabs[0]!.replaceChildren(t("tabProblems"), ...(count ? [" ", h("span", { class: "count" }, String(count))] : []));
    area.lang = /^---\n(?:(?!---).*\n)*?lang:\s*([A-Za-z-]+)/.exec(area.value)?.[1] ?? "";
    const inPanel = panel !== document.activeElement && panel.contains(document.activeElement);
    const held = inPanel ? document.activeElement!.id : "";
    const onPreview = state.tab === "preview" && inPanel && document.activeElement!.classList.contains("preview");
    fix.disabled = state.readOnly || !result.diagnostics.some((d) => d.fix === "safe");
    // Filled only when there is something to fix.
    fix.classList.toggle("primary", !fix.disabled);
    fix.classList.toggle("secondary", fix.disabled);
    lines();
    style?.checked();
    show();
    const again = held ? panel.querySelector<HTMLElement>(`#${held}`) : null;
    // The preview was made again. With errors there is none, and the panel takes the focus.
    if (onPreview) (panel.querySelector<HTMLElement>(".preview") ?? panel).focus({ preventScroll: true });
    // A focus that is still in the panel is left alone.
    else if (fixed || (inPanel && !panel.contains(document.activeElement))) {
      (again ?? panel.querySelector<HTMLElement>(".jump") ?? area).focus();
    }
    fixed = false;
  }

  let timer = 0;
  function changed(): void {
    state.text = area.value;
    messages.textContent = "";
    clearTimeout(timer);
    timer = window.setTimeout(check, 250);
  }
  area.addEventListener("input", changed);
  area.addEventListener("scroll", scroll);

  const template = h("select", {});
  template.append(h("option", { value: "" }, t("chooseTemplate")));
  const titled = Object.keys(samples).map((path) => [templateTitle(path.split("/").pop()!, lang), path] as const);
  for (const [title, path] of titled.sort((a, b) => a[0].localeCompare(b[0], lang))) {
    template.append(h("option", { value: path }, title));
  }
  // A button, not the change of the list: arrow keys change a closed list.
  const load = button(t("loadTemplate"), "secondary", () => {
    const path = template.value;
    if (!path || !mayReplace()) return void (template.value = "");
    const name = path.split("/").pop()!;
    Promise.all([samples[path]!(), examplesOf(name)]).then(
      ([text, files]) => {
        Object.assign(state, { text, saved: text, readOnly: false, name });
        state.files = new Map(files);
        state.examples = new Set(state.files.keys());
        draw(tegas, "text");
      },
      (error) => messages.replaceChildren(engineText(why(error))),
    );
  });
  const open = fileInput(".tegas,.tegasx", ([file]) => {
    if (!mayReplace()) return;
    openFile(file!).then(
      () => draw(tegas, "open"),
      (error) => messages.replaceChildren(engineText(why(error))),
    );
  });
  const attach = fileInput(
    "",
    (files) => {
      void Promise.all(
        files.map(async (f) => {
          state.files.set(f.name, new Uint8Array(await f.arrayBuffer()));
          state.examples.delete(f.name);
        }),
      ).then(() => draw(tegas, "attach"));
    },
    true,
  );
  attach.disabled = state.readOnly;
  // Under the line of controls, so that a long list of names moves none of them.
  const attached = state.files.size
    ? h("p", { class: "hint", id: "attached" }, t("attached", { names: [...state.files.keys()].join(", ") }))
    : null;
  if (attached) attach.setAttribute("aria-describedby", attached.id);

  main.replaceChildren(
    h(
      "div",
      { class: "stack" },
      h("h1", {}, t("editorTitle")),
      state.readOnly ? alertBox("warn", h("p", {}, t("readOnly"))) : null,
      h(
        "div",
        { class: "toolbar" },
        h("div", { class: "pick" }, field(t("template"), template), load),
        field(t("openFile"), open),
        field(t("attachFiles"), attach),
      ),
      attached,
      h(
        "div",
        { class: "row actions-row" },
        fix,
        button(t("saveText"), "secondary", () => {
          state.saved = area.value;
          save(state.name, area.value, "text/plain");
        }),
        summary,
      ),
      state.examples.size ? h("p", { class: "hint" }, t("exampleFiles")) : null,
      messages,
      h(
        "div",
        { class: "editor-grid" },
        h("div", { class: "code" }, gutter, area, beside),
        h("div", { class: "card" }, tablist, panel),
      ),
    ),
  );
  check();
  if (focus) ({ text: area, open, attach })[focus].focus();
}

frame("editor", (element) => {
  main = element;
  void core().then(
    (tegas) => draw(tegas),
    (error) => main.replaceChildren(alertBox("bad", h("p", {}, engineText(why(error))))),
  );
});

window.addEventListener("beforeunload", (event) => {
  if (!state.readOnly && state.text !== state.saved) event.preventDefault();
});
