/** The editor: `.tegas` text with live checks, safe fixes, preview and export. */
import type { Key } from "./i18n.ts";
import { alertBox, button, field, fileInput, frame, h, save, t, why } from "./ui.ts";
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

const extensions: Record<string, string> = {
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
};

const state = {
  text: "",
  saved: "",
  name: "document.tegas",
  readOnly: false,
  files: new Map<string, Uint8Array>(),
  tab: "problems" as "problems" | "preview" | "export",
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
    state.readOnly = true;
    state.name = file.name.replace(/x$/i, "");
  } else {
    state.text = new TextDecoder().decode(bytes);
    state.readOnly = false;
    state.name = file.name;
  }
  state.saved = state.text;
}

function mayReplace(): boolean {
  return state.readOnly || state.text === state.saved || confirm(t("discard"));
}

function draw(tegas: Tegas): void {
  main.classList.add("wide");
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
  const summary = h("p", { role: "status" });
  const panel = h("div", { role: "tabpanel", id: "panel" });
  const fix = button(t("safeFix"), "primary", () => {
    try {
      replace(tegas.format(new TextEncoder().encode(area.value)));
    } catch (error) {
      messages.textContent = why(error);
    }
  });
  let result: Check = { diagnostics: [], blocks: [], errors: 0 };

  /** Keeps the change in the undo history of the text field where possible. */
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
      notes.push(h("div", d ? { class: d.severity, title: d.message } : {}, d?.message ?? ""));
    }
    // Room for the horizontal scroll bar of the text.
    numbers.push(h("div", {}), h("div", {}));
    notes.push(h("div", {}), h("div", {}));
    gutter.replaceChildren(...numbers);
    beside.replaceChildren(...notes);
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
              ` · ${t("line", { line: d.line })}: ${d.message}`,
            ),
            d.fix === "safe" && !state.readOnly
              ? button(t("safeFixLine"), "quiet", () => fix.click(), {
                  "aria-label": `${t("safeFixLine")} ${d.code} ${t("line", { line: d.line })}`,
                })
              : null,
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
      const html = made.html(new TextEncoder().encode(area.value));
      made.free();
      // Parsed apart from the page: nothing in it can run. Its style goes in as
      // a constructed sheet, which the security policy of the page allows.
      const parsed = new DOMParser().parseFromString(html, "text/html");
      const css = [...parsed.querySelectorAll("style")].map((s) => s.textContent).join("\n");
      const faces = css.match(/@font-face\s*\{[^}]*\}/g) ?? [];
      const fonts = new CSSStyleSheet();
      fonts.replaceSync(faces.join("\n"));
      document.adoptedStyleSheets = [fonts];
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(css.replace(/@font-face\s*\{[^}]*\}/g, "").replace(/(^|[},\s])(:root|html|body)(?=[\s,{])/g, "$1:host"));
      const host = h("div", { class: "preview", tabindex: "0", role: "region", "aria-label": t("tabPreview") });
      const shadow = host.attachShadow({ mode: "open" });
      shadow.adoptedStyleSheets = [sheet];
      shadow.append(...parsed.body.childNodes);
      return [host];
    } catch (error) {
      return [alertBox("bad", h("p", {}, why(error)))];
    }
  }

  function exporter(): Node[] {
    if (result.errors) return [h("p", {}, t("exportNeedsNoErrors"))];
    if (!result.blocks.length) return [h("p", {}, t("nothingToExport"))];
    const block = h("select", {});
    for (const b of result.blocks) {
      block.append(h("option", { value: b.id }, `${t(blockKind[b.id.split(":")[0]!]!)}: ${b.title}`));
    }
    if (result.blocks.some((b) => b.id === state.block)) block.value = state.block;
    const format = h("select", {});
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
        const bytes = tegas.export_block(
          new TextEncoder().encode(area.value), names(), block.value, format.value, allow,
        );
        const stem = block.value.split(":")[1]!;
        const base = block.value.startsWith("table:") ? `table-${Number(stem) + 1}` : stem;
        save(`${base}.${extensions[format.value]}`, bytes);
      } catch (error) {
        const text = why(error);
        const loss = /allow `([a-z-]+)`/.exec(text)?.[1];
        output.replaceChildren(
          alertBox("bad", h("p", {}, text), loss ? button(t("exportAnyway"), "secondary", () => run(`${allow}\n${loss}`)) : null),
        );
      }
    };
    return [field(t("block"), block), field(t("format"), format), button(t("export"), "secondary", () => run("")), output];
  }

  const tabs = (["problems", "preview", "export"] as const).map((name) => {
    const label: Key = name === "problems" ? "tabProblems" : name === "preview" ? "tabPreview" : "tabExport";
    const tab = h("button", { type: "button", role: "tab", id: `tab-${name}`, "aria-controls": "panel" }, t(label));
    tab.addEventListener("click", () => {
      state.tab = name;
      show();
    });
    return tab;
  });
  const order = ["problems", "preview", "export"] as const;
  const tablist = h("div", { class: "tabs", role: "tablist" }, ...tabs);
  tablist.addEventListener("keydown", (event) => {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    state.tab = order[(order.indexOf(state.tab) + step + 3) % 3]!;
    show();
    tabs[order.indexOf(state.tab)]!.focus();
  });

  function show(): void {
    order.forEach((name, i) => {
      tabs[i]!.setAttribute("aria-selected", String(name === state.tab));
      tabs[i]!.tabIndex = name === state.tab ? 0 : -1;
    });
    panel.setAttribute("aria-labelledby", `tab-${state.tab}`);
    panel.replaceChildren(...(state.tab === "problems" ? problems() : state.tab === "preview" ? preview() : exporter()));
  }

  function check(): void {
    result = JSON.parse(tegas.check(new TextEncoder().encode(area.value), names())) as Check;
    const warnings = result.diagnostics.length - result.errors;
    summary.textContent = result.diagnostics.length
      ? t("problemCount", { errors: result.errors, warnings })
      : t("noProblems");
    fix.disabled = state.readOnly || !result.diagnostics.some((d) => d.fix === "safe");
    lines();
    show();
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
  for (const path of Object.keys(samples)) {
    template.append(h("option", { value: path }, path.split("/").pop()!.replace(".tegas", "")));
  }
  template.addEventListener("change", () => {
    const path = template.value;
    if (!path || !mayReplace()) return void (template.value = "");
    void samples[path]!().then((text) => {
      Object.assign(state, { text, saved: text, readOnly: false, name: path.split("/").pop()! });
      state.files.clear();
      draw(tegas);
    });
  });
  const open = fileInput(".tegas,.tegasx", ([file]) => {
    if (!mayReplace()) return;
    openFile(file!).then(
      () => draw(tegas),
      (error) => (messages.textContent = why(error)),
    );
  });
  const attach = fileInput(
    "",
    (files) => {
      void Promise.all(files.map(async (f) => state.files.set(f.name, new Uint8Array(await f.arrayBuffer())))).then(() =>
        draw(tegas),
      );
    },
    true,
  );
  attach.disabled = state.readOnly;

  main.replaceChildren(
    h(
      "div",
      { class: "stack" },
      h("h1", {}, t("editorTitle")),
      state.readOnly ? alertBox("warn", h("p", {}, t("readOnly"))) : null,
      h(
        "div",
        { class: "row" },
        field(t("template"), template),
        field(t("openFile"), open),
        field(t("attachFiles"), attach, state.files.size ? t("attached", { names: [...state.files.keys()].join(", ") }) : undefined),
      ),
      h(
        "div",
        { class: "row" },
        fix,
        button(t("saveText"), "secondary", () => {
          state.saved = area.value;
          save(state.name, area.value, "text/plain");
        }),
        summary,
      ),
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
}

frame("editor", (element) => {
  main = element;
  void core().then(draw, (error) => main.replaceChildren(alertBox("bad", h("p", {}, why(error)))));
});

window.addEventListener("beforeunload", (event) => {
  if (!state.readOnly && state.text !== state.saved) event.preventDefault();
});
