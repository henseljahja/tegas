// Writes the web site of the project into web/dist, beside the app that Vite
// built into web/dist/app. The pages come from the Markdown of the repository.
// A missing page, heading or link stops the build. Run after `vite build`.
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, posix, relative, sep } from "node:path";
import { pathToFileURL } from "node:url";
import { Marked } from "marked";

const web = join(import.meta.dirname, "..");
const root = join(web, "..");
const out = join(web, "dist");
const SITE = "https://straventa.github.io/tegas/";
const BASE = new URL(SITE).pathname;
const REPO = "https://github.com/straventa/tegas";

const read = (path) => readFileSync(join(root, path), "utf8");

/** `file` is a whole Markdown file, `[file, ...headings]` only those parts. */
export const PAGES = [
  { url: "install/", title: "Install", lead: "Get a program of a release, or build it from source.", parts: [["README.md", "Install", "Use from other languages"]] },
  { url: "install/python/", title: "Python", parts: ["bindings/python/README.md"] },
  { url: "install/node/", title: "Node", parts: ["bindings/node/README.md"] },
  { url: "install/c/", title: "C and Java", parts: ["bindings/c/README.md"] },
  { url: "docs/quickstart/", title: "Quickstart", group: "Start", about: "The first commands, with example files.", parts: ["docs/quickstart.md"] },
  { url: "docs/export/", title: "Check, export, import", group: "Start", about: "One source, many files.", parts: [["README.md", "Check and export", "Import"]] },
  { url: "docs/sign/", title: "Sign", group: "Start", about: "Signatures are previews.", lead: "Signatures are previews.", parts: [["README.md", "Sign", "Keys and settings"]] },
  { url: "docs/guides/contract-signatures/", title: "Sign a contract", group: "Guides", about: "From a sample to a verified PDF, with two signers.", parts: ["docs/guides/contract-signatures.md"] },
  { url: "docs/guides/host-signing-page/", title: "Host the signing page", group: "Guides", about: "Your own page, with your own login.", parts: ["docs/guides/host-signing-page.md"] },
  { url: "docs/guides/invoice-to-pdf-and-excel/", title: "Invoice to PDF and Excel", group: "Guides", about: "Check, fix, export and import back.", parts: ["docs/guides/invoice-to-pdf-and-excel.md"] },
  { url: "docs/guides/check-in-github/", title: "Check in GitHub", group: "Guides", about: "Every pull request, or a hook before each commit.", parts: ["docs/guides/check-in-github.md"] },
  { url: "docs/guides/own-document-type/", title: "Your own document type", group: "Guides", about: "Write a profile and see its rules work.", parts: ["docs/guides/own-document-type.md"] },
  { url: "docs/timestamps/", title: "Time stamps", group: "Use", about: "The optional time stamp of a signature.", parts: ["docs/timestamps.md"] },
  { url: "docs/e-meterai/", title: "e-Meterai", group: "Use", about: "Not tested with a real provider.", parts: ["docs/e-meterai.md"] },
  { url: "docs/host/", title: "Host the web pages", group: "Use", about: "The signing page and the editor on your own host.", parts: ["web/README.md"] },
  { url: "docs/format/", title: "Format", group: "Reference", about: "The .tegas format.", parts: ["spec/SPEC.md"] },
  { url: "docs/rules/", title: "Rules", group: "Reference", about: "Every error and warning code.", parts: ["spec/RULES.md"] },
  { url: "docs/tree/", title: "Document tree", group: "Reference", about: "The tree a reader of the format makes.", parts: ["spec/TREE.md"] },
  { url: "docs/targets/", title: "Target files", group: "Reference", about: "What each export writes, and what it loses.", parts: ["spec/TARGETS.md"] },
  { url: "docs/sealed-files/", title: "Sealed files", group: "Reference", about: "The .tegasx file and how it is verified.", parts: ["spec/SEAL.md"] },
  { url: "docs/profiles/", title: "Profiles", group: "Reference", about: "What each kind of document must have.", parts: ["profiles/README.md"] },
  { url: "status/", title: "Status", lead: "What is tested and what is not.", parts: [["README.md", "Not proven yet"], "bench/RESULTS.md", "docs/decisions/0003-promise-after-test-1.md"] },
  { url: "contributing/", title: "Contributing", lead: "Spec first, tests with it.", parts: ["CONTRIBUTING.md", "SECURITY.md"] },
];

const escape = (text) => text.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
const unescape = (text) => text.replace(/&(amp|lt|gt|quot|#39);/g, (_, c) => ({ amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" })[c]);

/** The anchor of a heading, as GitHub makes it. `seen` numbers the repeats. */
export function slug(text, seen = new Map()) {
  const base = text.toLowerCase().replace(/[^\p{L}\p{N}\p{M}_\- ]/gu, "").replace(/ /g, "-");
  const count = seen.get(base) ?? 0;
  seen.set(base, count + 1);
  return count ? `${base}-${count}` : base;
}

/** The `## heading` part of a Markdown text, up to the next part. */
export function section(markdown, heading) {
  const lines = markdown.split("\n");
  const start = lines.indexOf(`## ${heading}`);
  if (start < 0) throw new Error(`no heading "## ${heading}"`);
  let end = start + 1;
  for (let fenced = false; end < lines.length; end++) {
    if (lines[end].startsWith("```")) fenced = !fenced;
    else if (!fenced && /^##? /.test(lines[end])) break;
  }
  return lines.slice(start, end).join("\n").trimEnd() + "\n";
}

const fileOf = (part) => (typeof part === "string" ? part : part[0]);

/** Where a path of the repository, with its anchor, is on the site. */
function addresses() {
  const map = new Map([["README.md", ""], ["profiles", "types/"], ["themes", "styles/"], ["README.md#not-proven-yet", "status/"], ["README.md#install", "install/"]]);
  for (const page of PAGES) {
    for (const part of page.parts) {
      if (typeof part === "string") map.set(part, page.url);
      else for (const heading of part.slice(1)) {
        const anchor = slug(heading);
        if (!map.has(`${part[0]}#${anchor}`)) map.set(`${part[0]}#${anchor}`, `${page.url}#${anchor}`);
      }
    }
  }
  return map;
}
const ADDRESSES = addresses();

/** A link of the file `source`, as a link of a page under `prefix`. */
export function rewrite(href, source, prefix) {
  if (/^[a-z]+:/i.test(href) || href.startsWith("#")) return href;
  const [path, anchor] = href.split("#");
  const target = posix.join(posix.dirname(source), path).replace(/\/$/, "");
  const whole = anchor ? `${target}#${anchor}` : target;
  const page = ADDRESSES.get(whole) ?? (ADDRESSES.has(target) && anchor ? `${ADDRESSES.get(target)}#${anchor}` : ADDRESSES.get(target));
  if (page !== undefined) return prefix + page || "./";
  if (!existsSync(join(root, target))) throw new Error(`${source}: no file "${href}"`);
  return `${REPO}/blob/main/${target}${anchor ? `#${anchor}` : ""}`;
}

/** Markdown as HTML. Raw HTML in it is shown as text. */
export function render(markdown, source, prefix, { seen = new Map(), demote = 0, headings = [], names = ["Code", "Table"] } = {}) {
  const marked = new Marked({
    gfm: true,
    renderer: {
      heading({ tokens, depth }) {
        const html = this.parser.parseInline(tokens);
        const id = slug(unescape(html.replace(/<[^>]*>/g, "")), seen);
        const level = Math.min(depth + demote, 6);
        headings.push({ level, id, html: html.replace(/<\/?a\b[^>]*>/g, "") });
        return `<h${level} id="${id}">${html}</h${level}>\n`;
      },
      link({ href, tokens }) {
        return `<a href="${escape(rewrite(href, source, prefix))}">${this.parser.parseInline(tokens)}</a>`;
      },
      image({ href }) {
        throw new Error(`${source}: the site shows no picture from Markdown (${href})`);
      },
      html: ({ text }) => escape(text),
    },
  });
  // Wide blocks scroll on their own, also with the keyboard. A stop needs a name.
  const [code, table] = names;
  return marked
    .parse(markdown)
    .replaceAll("<pre>", `<pre tabindex="0" role="group" aria-label="${code}">`)
    .replaceAll("<table>", `<div class="scroll" tabindex="0" role="group" aria-label="${table}"><table>`)
    .replaceAll("</table>", "</table></div>");
}

/** The `key: value` lines at the top of a home page file, and the rest. */
export function frontMatter(markdown) {
  const [, head, body] = /^---\n([\s\S]*?)\n---\n([\s\S]*)$/.exec(markdown);
  const keys = Object.fromEntries(head.split("\n").map((line) => [line.slice(0, line.indexOf(":")), line.slice(line.indexOf(":") + 2)]));
  return { keys, body };
}

/** What the Indonesian home page was translated from. */
export function homeHash() {
  return createHash("sha256")
    .update(read("web/site/home.en.md") + section(read("README.md"), "Not proven yet"))
    .digest("hex")
    .slice(0, 16);
}

/** The links of the site that lead nowhere. `files` are paths under `folder`. */
export function brokenLinks(folder, files) {
  const broken = [];
  const ids = new Map();
  const idsOf = (file) => {
    if (!ids.has(file)) ids.set(file, new Set([...readFileSync(join(folder, file), "utf8").matchAll(/\sid="([^"]*)"/g)].map((m) => m[1])));
    return ids.get(file);
  };
  for (const file of files) {
    const html = readFileSync(join(folder, file), "utf8");
    // Text between tags holds no quotes of its own: `render` escapes them.
    for (const [, raw] of html.matchAll(/<[^>]*?\s(?:href|src)="([^"]*)"/g)) {
      let link = unescape(raw);
      if (link.startsWith(SITE)) link = BASE + link.slice(SITE.length);
      if (/^[a-z]+:/i.test(link)) continue;
      const url = new URL(link, `http://site${BASE}${file}`);
      let path = decodeURIComponent(url.pathname).slice(BASE.length);
      if (path === "" || path.endsWith("/")) path += "index.html";
      const target = join(folder, path);
      const found = url.pathname.startsWith(BASE) && existsSync(target) && statSync(target).isFile();
      // The pages of the app make their own ids.
      const anchor = url.hash.slice(1);
      if (!found || (anchor && !path.startsWith("app/") && !idsOf(path).has(anchor))) broken.push(`${file}: ${link}`);
    }
  }
  return broken;
}

function write(path, content) {
  mkdirSync(dirname(join(out, path)), { recursive: true });
  writeFileSync(join(out, path), content);
}

const CSP = "default-src 'none'; style-src 'self'; img-src 'self'; font-src 'self'; base-uri 'none'; form-action 'none'";
const DEMO_CSP = CSP + "; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'";

const words = {
  en: { skip: "Skip to content", main: "Main", docs: "Docs", types: "Document types", status: "Status", styles: "Styles", editor: "Editor", sign: "Open a sealed file", other: "Bahasa Indonesia", footer: "Tegas is open source under Apache 2.0.", security: "Security", spec: "Format", notProven: "Not proven yet", edit: "Edit this page" },
  id: { skip: "Langsung ke isi", main: "Utama", docs: "Dokumentasi", types: "Jenis dokumen", status: "Status", styles: "Gaya", editor: "Editor", sign: "Buka berkas tersegel", other: "English", footer: "Tegas adalah perangkat lunak sumber terbuka berlisensi Apache 2.0.", security: "Keamanan", spec: "Format", notProven: "Belum terbukti", edit: "Ubah halaman ini" },
};

const ROLES = { table: "table", thead: "rowgroup", tbody: "rowgroup", tr: "row", th: "columnheader", td: "cell" };

/** A logo of `brand/`, in the file that fits the colour scheme of the reader. */
function logo(prefix, name, alt, width, height) {
  return [["on-light", ""], ["on-dark", "-dark"]]
    .map(([kind, file]) => `<img class="${kind}" src="${prefix}assets/${name}${file}.svg" alt="${alt}" width="${width}" height="${height}">`)
    .join("");
}

/** The Straventa line: real text, and the Straventa logo of `brand/`. It is
 * English in every language. */
const by = (prefix) => `<a class="by" href="https://straventa.com" lang="en">An open source project by ${logo(prefix, "straventa", "Straventa", 115, 24)}</a>`;

/** One whole page. `url` is its place under the site. */
function page({ url, twin, file = `${url}index.html`, lang = "en", title, description, content, prefix, source, csp = CSP, kind = "", start = "main" }) {
  const w = words[lang];
  const home = url === "" || url === "id/";
  const link = (path, label, more = "") =>
    `<a href="${prefix}${path}"${url.startsWith(path) && path && !path.startsWith("app/") ? ` aria-current="${url === path ? "page" : "true"}"` : ""}${more}>${label}</a>`;
  // The same page in the other language, where there is one.
  const pair = twin ?? (home ? (lang === "id" ? "" : "id/") : undefined);
  const otherLang = lang === "id" ? "en" : "id";
  const alternates = home
    ? `<link rel="alternate" hreflang="en" href="${SITE}">\n<link rel="alternate" hreflang="id" href="${SITE}id/">\n<link rel="alternate" hreflang="x-default" href="${SITE}">\n<meta property="og:locale:alternate" content="${lang === "id" ? "en_US" : "id_ID"}">\n`
    : "";
  write(file, `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="${csp}">
<meta name="referrer" content="no-referrer">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${escape(title)}</title>
<meta name="description" content="${escape(description)}">
<link rel="canonical" href="${SITE}${url}">
<meta property="og:type" content="website">
<meta property="og:site_name" content="Tegas">
<meta property="og:title" content="${escape(title)}">
<meta property="og:description" content="${escape(description)}">
<meta property="og:url" content="${SITE}${url}">
<meta property="og:locale" content="${lang === "id" ? "id_ID" : "en_US"}">
<meta property="og:image" content="${SITE}assets/og.png">
<meta property="og:image:width" content="1200">
<meta property="og:image:height" content="630">
<meta property="og:image:alt" content="Tegas. One checked source for every output, which people can sign. An open source project by Straventa.">
<meta name="twitter:card" content="summary_large_image">
${alternates}<link rel="icon" href="${prefix}assets/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="${prefix}assets/apple-touch-icon.png">
<link rel="stylesheet" href="${prefix}assets/site.css">
</head>
<body class="${kind}">
<a class="skip" href="#${start}">${w.skip}</a>
<header class="top">
<a class="brand" href="${prefix}${lang === "id" ? "id/" : ""}">${logo(prefix, "tegas-logo", "Tegas", 96, 28)}</a>
<nav aria-label="${w.main}">
${link("docs/", w.docs)}
${link("types/", w.types)}
${link(lang === "id" ? "id/styles/" : "styles/", w.styles)}
${link("status/", w.status)}
${link("app/editor.html", w.editor)}
${link("app/", w.sign)}
<a href="${REPO}">GitHub</a>
${pair !== undefined ? `<a href="${prefix}${pair || "./"}" lang="${otherLang}" hreflang="${otherLang}">${w.other}</a>` : `<a href="${prefix}id/" lang="id" hreflang="id">${w.other}</a>`}
</nav>
</header>
<main id="main" tabindex="-1">
${content}
</main>
<footer>
<p>${w.footer}</p>
<p><a href="${REPO}">GitHub</a> <a href="${prefix}docs/format/">${w.spec}</a> <a href="${REPO}/blob/main/SECURITY.md">${w.security}</a> <a href="${prefix}status/">${w.notProven}</a> <a href="${prefix}app/THIRD-PARTY-NOTICES.txt" lang="en">Third-party notices</a>${source ? ` <a href="${REPO}/edit/main/${source}">${w.edit}</a>` : ""}</p>
<p>${by(prefix)}</p>
</footer>
</body>
</html>
`);
}

const depth = (url) => "../".repeat(url.split("/").length - 1);

/** The list of all docs pages, grouped. */
function sidebar(url, prefix, id) {
  const groups = Map.groupBy(PAGES.filter((p) => p.group), (p) => p.group);
  return [...groups]
    .map(([group, pages]) => `<p id="${id}-${group.toLowerCase()}">${group}</p><ul aria-labelledby="${id}-${group.toLowerCase()}">${pages
      .map((p) => `<li><a href="${prefix}${p.url}"${p.url === url ? ' aria-current="page"' : ""}>${p.title}</a></li>`)
      .join("")}</ul>`)
    .join("");
}

function markdownPage(entry) {
  const prefix = depth(entry.url);
  const seen = new Map();
  const headings = [];
  // A single whole file brings its own title. Parts and several files do not.
  const own = entry.parts.length === 1 && typeof entry.parts[0] === "string";
  const body = entry.parts.map((part) => {
    const file = fileOf(part);
    const text = typeof part === "string" ? read(part) : part.slice(1).map((h) => section(read(file), h)).join("\n");
    return render(text, file, prefix, { seen, headings, demote: !own && typeof part === "string" ? 1 : 0 });
  });
  const intro = own ? "" : `<h1>${entry.title}</h1>\n${entry.lead ? `<p class="lead">${entry.lead}</p>\n` : ""}`;
  const subpages = entry.url === "install/"
    ? `<ul>${PAGES.filter((p) => p.url.startsWith("install/") && p.url !== "install/").map((p) => `<li><a href="${prefix}${p.url}">${p.title} binding</a></li>`).join("")}</ul>`
    : "";
  const docs = entry.url.startsWith("docs/");
  // A docs page starts with its list of pages, which the skip link passes.
  const article = `<article class="prose"${docs ? ' id="article" tabindex="-1"' : ""}>\n${intro}${body.join("\n")}${subpages}\n</article>`;
  const contents = headings.filter((h) => h.level === 2);
  const toc = contents.length > 2
    ? `<nav class="toc" aria-label="On this page"><p>On this page</p><ul>${contents.map((h) => `<li><a href="#${h.id}">${h.html}</a></li>`).join("")}</ul></nav>`
    : "";
  const side = docs ? `<nav class="side" aria-label="Docs">${sidebar(entry.url, prefix, "side")}</nav>\n<details class="side-small"><summary>All docs pages</summary><nav aria-label="Docs pages">${sidebar(entry.url, prefix, "small")}</nav></details>\n` : "";
  page({
    url: entry.url,
    title: `${entry.title} · Tegas`,
    description: entry.about ?? entry.lead ?? `${entry.title}: Tegas, a checked document format you can sign.`,
    content: docs ? `${side}${article}\n${toc}` : article,
    prefix,
    source: fileOf(entry.parts[0]),
    start: docs ? "article" : "main",
    kind: docs ? "docs" : entry.url === "status/" ? "plain status" : "plain",
  });
}

function docsIndex() {
  const groups = Map.groupBy(PAGES.filter((p) => p.group), (p) => p.group);
  const lists = [...groups]
    .map(([group, pages]) => `<section class="band"><h2>${group}</h2><ul class="rows">${pages
      .map((p) => `<li><a href="../${p.url}">${p.title}</a> <span>${p.about}</span></li>`)
      .join("")}</ul></section>`)
    .join("\n");
  page({
    url: "docs/",
    title: "Docs · Tegas",
    description: "How to check, export and sign Tegas documents, and the format itself.",
    content: `<h1>Docs</h1>\n<p class="lead">From the first command to the format itself. The <a href="../install/">install page</a> comes first.</p>\n${lists}`,
    prefix: "../",
    kind: "plain",
  });
}

/** The front matter and the checked table of the example on a home page. */
export function exampleSource(keys, total, lang) {
  const w = (name) => keys[`word-${name}`];
  return `---
format: 1
profile: record@1.0
title: ${w("title")}
lang: ${lang}
date: 2026-12-01
owner: Budi Contoh
status: proposed
---

## ${w("costs")} {#context}

| ${w("item")} {text} | ${w("amount")} {money sum} |
|---|---|
| ${w("setup")} | IDR 1000000 |
| ${w("testing")} | IDR 500000 |
| [${w("total")}]{total} | IDR ${total} |

## ${w("decision")} {#decision}

${w("decision-text")}

## ${w("after")} {#consequences}

${w("after-text")}
`;
}

/** The table of a source, with its line numbers, its type tags and
 * the total marked. The line numbers are the ones the checker names. */
function shownSource(source, total) {
  const lines = source.split("\n");
  const first = lines.findIndex((l) => l.startsWith("|"));
  const table = lines.slice(first, first + lines.slice(first).findIndex((l) => !l.startsWith("|")));
  // From the heading of the table.
  return lines
    .slice(first - 2, first + table.length)
    .map((line, row) => {
      const html = escape(line)
        .replace(/\{[^}\n]*\}/g, '<span class="tag">$&</span>')
        .replace(`IDR ${total}`, `IDR <mark data-amount>${total}</mark>`);
      return `<span class="line" data-n="${first + row - 1}">${html}</span>`;
    })
    .join("\n");
}

async function checker(name) {
  const module = await import(pathToFileURL(join(web, "src/wasm", name, `${name}.js`)).href);
  module.initSync({ module: readFileSync(join(web, "src/wasm", name, `${name}_bg.wasm`)) });
  return module;
}

async function demo(keys, lang, prefix, core, engine, pdfjs) {
  const right = "1500000";
  const bytes = (text) => new TextEncoder().encode(text);
  const standard = (total) => core.format(bytes(exampleSource(keys, total, lang)));
  const diagnose = (total) => JSON.parse(core.check(bytes(standard(total)), ""));
  // Both states of the example come from the real checker.
  const good = diagnose(right);
  if (good.diagnostics.length) throw new Error(`the example is not clean: ${JSON.stringify(good.diagnostics)}`);
  const wrong = diagnose("1600000").diagnostics;
  if (wrong[0]?.code !== "T1602") throw new Error(`the wrong example gives no T1602: ${JSON.stringify(wrong)}`);
  const message = wrong.map((d) => `quote.tegas:${d.line}:${d.column}: ${d.severity} ${d.code}: ${d.message}`).join("\n");
  // The page says that a wrong file gives no document. The engine must agree.
  try {
    await draw(bytes(standard("1600000")), [], [], engine, pdfjs, 2);
    throw new Error("the engine made a document from the wrong example");
  } catch (error) {
    // The engine throws its answer as text, not as an Error.
    if (!String(error).includes("T1602")) throw error;
  }
  const made = await draw(bytes(standard(right)), [], [], engine, pdfjs, 2, true);
  const file = `assets/example-${lang}.png`;
  write(file, made.png);
  const data = Object.entries({
    source: standard(right).replace(`IDR ${right}`, "IDR {amount}"),
    ...Object.fromEntries(["ok", "bad", "wait", "old", "failed", "break", "fix"].map((k) => [k, keys[`demo-${k}`]])),
  }).map(([k, v]) => `data-${k}="${escape(v).replaceAll("\n", "&#10;")}"`).join(" ");
  return `<section id="demo" class="demo" aria-labelledby="demo-title" ${data}>
<div class="demo-bar">
<h2 id="demo-title">${escape(keys.demo)}</h2>
<label for="amount">${escape(keys["demo-amount"])}</label>
<input id="amount" inputmode="numeric" autocomplete="off" maxlength="12" value="${right}" disabled>
<button type="button" disabled>${escape(keys["demo-break"])}</button>
</div>
<div class="panes">
<figure class="source">
<figcaption>${escape(keys["demo-source"])}</figcaption>
<pre tabindex="0" role="group" aria-label="${escape(keys["demo-source"])}"><code>${shownSource(standard(right), right)}</code></pre>
</figure>
<figure class="document">
<figcaption>${escape(keys["demo-document"])}</figcaption>
<a class="made" href="${prefix}${file}"><img src="${prefix}${file}" width="${made.width}" height="${made.height}" alt="${escape(made.text)}"></a>
<p class="none" hidden>${escape(keys["demo-none"])}</p>
</figure>
</div>
<div class="answer" role="status">
<p class="verdict">${escape(keys["demo-ok"])}</p>
<pre class="result" lang="en"></pre>
</div>
<noscript><p>${escape(keys["demo-noscript"])}</p><pre lang="en" tabindex="0">${escape(message)}</pre></noscript>
</section>`;
}

async function homePage(lang, core, engine, pdfjs, pictures) {
  const url = lang === "id" ? "id/" : "";
  const prefix = depth(url);
  const source = `web/site/home.${lang}.md`;
  const { keys, body } = frontMatter(read(source));
  const seen = new Map();
  const bands = body
    .split(/^(?=## )/m)
    .filter((part) => part.trim())
    .map((part, index) => {
      let html = render(part, source, prefix, { seen, names: lang === "id" ? ["Kode", "Tabel"] : undefined });
      // The first part is about the outputs: show some after its table.
      if (index === 0) html = html.replace("</table></div>", `$&${shownPages(keys, prefix, pictures)}`);
      // The Indonesian home page leads to the Indonesian page of styles.
      html = html.replaceAll(`href="${prefix}styles/"`, `href="${prefix}${url}styles/"`);
      return `<section class="band">\n${html}</section>`;
    })
    .join("\n")
    // A phone shows a signer on two lines, and Safari then forgets that this is
    // a table unless the roles are written out.
    .replace(/<(table|thead|tbody|tr|th|td)>/g, (_, tag) => `<${tag} role="${ROLES[tag]}">`);
  // A narrow screen shows the lead after the example, so that the example is
  // on the first screen.
  const lead = (kind, more = "") => `<p class="lead ${kind}">${escape(keys.lead)}${more}</p>`;
  const open = `<a href="${prefix}app/">${escape(keys.open)}</a>`;
  const hero = `<div class="hero">
<h1>${escape(keys.headline)}</h1>
<div>
${lead("wide")}
<p class="actions"><a class="btn primary" href="${prefix}app/editor.html">${escape(keys.try)}</a> <a class="btn" href="${prefix}install/">${escape(keys.install)}</a> ${open}</p>
</div>
</div>
<p class="notice">${escape(keys.status)}${keys["docs-language"] ? ` ${escape(keys["docs-language"])}` : ""} <a href="${prefix}status/">${escape(keys["status-link"])}</a></p>`;
  page({
    url,
    lang,
    title: keys.title,
    description: keys.description,
    content: `${hero}\n${await demo(keys, lang, prefix, core, engine, pdfjs)}\n${lead("narrow", ` ${open}`)}\n${bands}\n<script type="module" src="${prefix}assets/demo.js"></script>`,
    prefix,
    source,
    csp: DEMO_CSP,
    kind: "home",
  });
}

/** The part of a drawn page that holds its text, without the page footer. */
function trimmed(document, canvas) {
  const { width, height } = canvas;
  const { data } = canvas.getContext("2d").getImageData(0, 0, width, Math.round(height * 0.9));
  let [left, top, right, bottom] = [width, height, 0, 0];
  for (let i = 0; i < data.length; i += 4) {
    if (data[i] > 250 && data[i + 1] > 250 && data[i + 2] > 250) continue;
    const [x, y] = [(i / 4) % width, Math.floor(i / 4 / width)];
    [left, top, right, bottom] = [Math.min(left, x), Math.min(top, y), Math.max(right, x), Math.max(bottom, y)];
  }
  const margin = Math.round(width * 0.04);
  [left, top] = [left - margin, top - margin];
  const size = [right + margin - left, bottom + margin - top];
  const part = document.canvasFactory.create(...size).canvas;
  part.getContext("2d").drawImage(canvas, left, top, ...size, 0, 0, ...size);
  return part;
}

/** The first page of a source, as the PDF engine draws it, and its text. */
async function draw(source, names, files, engine, pdfjs, scale, trim = false) {
  const person = (name) => ({ name, email: `${name.toLowerCase()}@client.example`, provider: "https://login.client.example" });
  const sealed = engine.seal(source, names, files, JSON.stringify([person("Hana"), person("Budi")]));
  const task = pdfjs.getDocument({ data: engine.sealed_file(sealed, "document.pdf") });
  const document = await task.promise;
  const first = await document.getPage(1);
  const viewport = first.getViewport({ scale });
  let { canvas } = document.canvasFactory.create(Math.round(viewport.width), Math.round(viewport.height));
  await first.render({ canvas, viewport }).promise;
  if (trim) canvas = trimmed(document, canvas);
  const png = canvas.toBuffer("image/png");
  const text = (await first.getTextContent()).items.map((item) => item.str).filter((str) => str.trim()).join(" ");
  await task.destroy();
  return { png, text, width: canvas.width, height: canvas.height };
}

/** One card for each profile of the repository, so a new one appears by itself.
 * Gives the pictures, so that other pages can show them. */
async function gallery(engine, pdfjs) {
  const samples = JSON.parse(read("conformance/samples/samples.json"));
  const pictures = new Map();
  const cards = [];
  for (const file of readdirSync(join(root, "profiles")).filter((n) => n.endsWith(".json")).sort()) {
    const profile = JSON.parse(read(`profiles/${file}`));
    const id = file.slice(0, -".json".length);
    const own = samples.filter((s) => s.profile === id);
    const sample = own.find((s) => s.language === "en") ?? own[0];
    if (!sample) throw new Error(`profile ${id} has no sample in conformance/samples/samples.json`);
    const names = sample.attachments ?? [];
    const files = names.map((name) => new Uint8Array(readFileSync(join(web, "src/examples", name))));
    const source = new Uint8Array(readFileSync(join(root, "conformance/samples", sample.file)));
    // An A4 page is 595 points wide: this is about 960 pixels.
    const { png, width, height } = await draw(source, names, files, engine, pdfjs, 1.6);
    write(`assets/types/${id}.png`, png);
    pictures.set(id, { title: profile.title, width, height });
    cards.push(`<li>
<a href="../assets/types/${id}.png"><img src="../assets/types/${id}.png" width="${width}" height="${height}" loading="lazy" alt="First page of the sample ${escape(profile.title)}"></a>
<h2 id="${profile.name}">${escape(profile.title)}</h2>
<p><code class="tag">${id}</code></p>
<p><a href="${REPO}/blob/main/conformance/samples/${sample.file}">Read the source of this sample</a></p>
</li>`);
  }
  page({
    url: "types/",
    title: "Document types · Tegas",
    description: "The kinds of document Tegas has a profile for, each with the first page of a sample.",
    content: `<h1>Document types</h1>
<p class="lead">A <a href="../docs/profiles/">profile</a> says what one kind of document must have. Each picture is the first page of a sample from the repository, drawn by the same PDF engine as the command. Select a picture to see it at full size. Names and values are made up. Load a sample as a template in the <a href="../app/editor.html">editor</a>.</p>
<ul class="gallery">\n${cards.join("\n")}\n</ul>`,
    prefix: "../",
    source: "conformance/samples/samples.json",
    kind: "plain",
  });
  return pictures;
}

/** One card for each style, with the pictures that the editor shows and the
 * same names, in both languages. */
async function stylesPage(lang) {
  const { translate } = await import("../src/i18n.ts");
  const url = lang === "id" ? "id/styles/" : "styles/";
  const prefix = depth(url);
  const words = {
    en: {
      title: "Styles",
      lead: "A style changes how a document looks. The words stay the same. Each picture is the first page of one sample, drawn by the same PDF engine as the command. Names and values are made up.",
      how: `Name a style in the front matter, such as <code>theme: formal@1.0</code>, or choose it in the Style tab of the <a href="${prefix}app/editor.html">editor</a>. <code>tegas themes</code> lists them. PDF shows all of a style. HTML and Word show it in a simpler way.`,
      alt: "First page of the sample in the style",
    },
    id: {
      title: "Gaya",
      lead: "Gaya mengubah tampilan dokumen. Isinya tetap sama. Setiap gambar adalah halaman pertama satu contoh, digambar oleh mesin PDF yang sama dengan perintahnya. Nama dan nilainya rekaan.",
      how: `Tulis gaya di bagian awal dokumen, misalnya <code>theme: formal@1.0</code>, atau pilih di tab Gaya pada <a href="${prefix}app/editor.html">editor</a>. <code>tegas themes</code> menampilkan daftarnya. PDF menampilkan gaya secara penuh. HTML dan Word menampilkannya lebih sederhana.`,
      alt: "Halaman pertama contoh dengan gaya",
    },
  }[lang];
  const ids = read("themes/SHA256SUMS").trim().split("\n").map((line) => line.split("  ")[1].replace(".json", ""));
  // The default style first, the others by name, as in the editor.
  const named = (id) => translate(lang, `styleName_${id.split("@")[0]}`);
  ids.sort((a, b) => Number(b.startsWith("straventa@")) - Number(a.startsWith("straventa@")) || named(a).localeCompare(named(b), lang));
  const cards = ids.map((id) => {
    const slug = id.split("@")[0];
    const name = escape(translate(lang, `styleName_${slug}`));
    return `<li>
<img src="${prefix}assets/styles/${slug}.png" width="240" height="339" loading="lazy" alt="${words.alt} ${name}">
<h2 id="${slug}">${name}</h2>
<p>${escape(translate(lang, `styleFor_${slug}`))}</p>
<p><code class="tag">${id}</code></p>
</li>`;
  });
  page({
    url,
    lang,
    twin: lang === "id" ? "styles/" : "id/styles/",
    title: `${words.title} · Tegas`,
    description: words.lead,
    content: `<h1>${words.title}</h1>\n<p class="lead">${words.lead}</p>\n<p>${words.how}</p>\n<ul class="gallery styles">\n${cards.join("\n")}\n</ul>`,
    prefix,
    source: "web/scripts/build-site.mjs",
    kind: "plain",
  });
}

/** A few real pages, for the home page. */
function shownPages(keys, prefix, pictures) {
  const items = ["contract@1.0", "minutes@1.0", "uat@1.0"].map((id) => {
    const found = pictures.get(id);
    if (!found) throw new Error(`no picture of ${id}`);
    const { title, width, height } = found;
    const file = `${prefix}assets/types/${id}.png`;
    return `<li><a href="${file}"><img src="${file}" width="${width}" height="${height}" loading="lazy" alt="${escape(`${keys["picture-alt"]}: ${title}`)}"></a></li>`;
  });
  return `<ul class="shown">${items.join("")}</ul>`;
}

function assets() {
  const copy = (from, to) => {
    mkdirSync(dirname(join(out, to)), { recursive: true });
    copyFileSync(join(root, from), join(out, to));
  };
  // The fonts of the app, as their packages declare them.
  const faces = ["newsreader", "hanken-grotesk", "jetbrains-mono"].map((name) => {
    const folder = `web/node_modules/@fontsource-variable/${name}`;
    const css = read(`${folder}/index.css`);
    for (const [, file] of css.matchAll(/url\(\.\/files\/([^)]+)\)/g)) copy(`${folder}/files/${file}`, `assets/fonts/${file}`);
    // The licence of a font goes where the font goes.
    copy(`${folder}/LICENSE`, `assets/fonts/LICENSE-${name}.txt`);
    // The app can be hosted alone, and it holds the fonts too.
    copy(`${folder}/LICENSE`, `app/assets/LICENSE-${name}.txt`);
    return css.replaceAll("./files/", "fonts/");
  });
  write("assets/site.css", faces.join("") + read("web/src/tokens.css") + read("web/site/site.css"));
  for (const file of readdirSync(join(root, "brand"))) copy(`brand/${file}`, `assets/${file}`);
  for (const file of readdirSync(join(web, "public/styles")).filter((n) => n.endsWith(".png"))) copy(`web/public/styles/${file}`, `assets/styles/${file}`);
  copy("web/site/og.png", "assets/og.png");
  copy("web/site/demo.js", "assets/demo.js");
  copy("web/src/unpack.js", "assets/unpack.js");
  copy("web/src/wasm/core/core.js", "assets/core.js");
  copy("web/src/wasm/core/core_bg.wasm.gzip", "assets/core_bg.wasm.gzip");
}

async function build() {
  if (!existsSync(join(out, "app/index.html"))) throw new Error("no app in dist/app: run vite build first");
  assets();
  const core = await checker("core");
  const engine = await checker("engine");
  const pdfjs = await import("pdfjs-dist/legacy/build/pdf.mjs");
  const pictures = await gallery(engine, pdfjs);
  for (const lang of ["en", "id"]) await homePage(lang, core, engine, pdfjs, pictures);
  for (const lang of ["en", "id"]) await stylesPage(lang);
  for (const entry of PAGES) markdownPage(entry);
  docsIndex();
  page({
    url: "404.html",
    file: "404.html",
    title: "Page not found · Tegas",
    description: "There is no page at this address.",
    content: `<h1>Page not found</h1>\n<p class="lead">There is no page at this address.</p>\n<p><a class="btn primary" href="${BASE}">Go to the home page</a></p>`,
    prefix: BASE,
    kind: "plain",
  });
  // The editor had this address before the site did.
  write("editor.html", `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta http-equiv="refresh" content="0; url=./app/editor.html">
<meta name="robots" content="noindex">
<title>Tegas editor</title>
<link rel="canonical" href="${SITE}app/editor.html">
</head>
<body><p>The editor is at <a href="./app/editor.html">app/editor.html</a>.</p></body>
</html>
`);
  const urls = ["", "id/", "styles/", "id/styles/", "docs/", "types/", ...PAGES.map((p) => p.url)];
  write("sitemap.xml", `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${urls.map((u) => `<url><loc>${SITE}${u}</loc></url>`).join("\n")}
</urlset>
`);
  const pages = [...urls.map((u) => `${u}index.html`), "404.html", "editor.html"];
  const broken = brokenLinks(out, pages);
  if (broken.length) throw new Error(`broken links:\n${broken.join("\n")}`);
  console.log(`site: ${pages.length} pages in ${relative(web, out).split(sep).join("/")}`);
}

if (import.meta.main) await build();
