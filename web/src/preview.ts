/** The HTML of `Preview` as a part of the page. It is parsed apart from the page,
 * so nothing in it can run. */
import { alertBox, h, t } from "./ui.ts";

/** The fonts the small module leaves out of its HTML, and the licence of each,
 * which goes where its font goes. */
const fontFiles = import.meta.glob(
  "../../themes/fonts/{STIXTwoText,STIXTwoText-Italic,ArchivoNarrow,ArchivoNarrow-Italic,AtkinsonHyperlegibleNext,AtkinsonHyperlegibleNext-Italic}.ttf",
  { query: "?url", import: "default", eager: true },
) as Record<string, string>;
import.meta.glob("../../themes/fonts/OFL-{STIXTwoText,ArchivoNarrow,AtkinsonHyperlegibleNext}.txt", {
  query: "?url",
  import: "default",
  eager: true,
});

const loaded = new Map<string, Promise<void>>();

/** Fetches a family once, and only when a preview needs it. */
function loadFont(name: string): Promise<void> {
  let wait = loaded.get(name);
  if (!wait) {
    const stem = `../../themes/fonts/${name.replaceAll(" ", "")}`;
    wait = Promise.all(
      [["", "normal"], ["-Italic", "italic"]].map(async ([suffix, style]) => {
        const url = fontFiles[`${stem}${suffix}.ttf`];
        if (!url) throw new Error(`no file of the font ${name}`);
        const face = new FontFace(name, `url("${url}")`, { style: style!, weight: "100 800" });
        document.fonts.add(await face.load());
      }),
    ).then(() => undefined);
    // A failed fetch is tried again with the next preview.
    wait.catch(() => loaded.delete(name));
    loaded.set(name, wait);
  }
  return wait;
}

/** The HTML without its styles, and the styles. The parser never sees a style, so
 * the security policy of the page has nothing to refuse. The text of a document
 * is escaped, so only the engine writes this tag. */
export function takeStyles(html: string): { body: string; css: string } {
  const styles: string[] = [];
  const body = html.replace(/<style>([\s\S]*?)<\/style>/g, (_, css: string) => {
    styles.push(css);
    return "";
  });
  return { body, css: styles.join("\n") };
}

/** The style goes in as a constructed sheet, which the security policy of the
 * page allows. The language of the document is kept. `leftOut` names the fonts
 * the HTML does not carry, one on each line. */
export function previewHost(html: string, label: string, leftOut = ""): HTMLDivElement {
  const { body, css } = takeStyles(html);
  const parsed = new DOMParser().parseFromString(body, "text/html");
  const faces = css.match(/@font-face\s*\{[^}]*\}/g) ?? [];
  const fonts = new CSSStyleSheet();
  fonts.replaceSync(faces.join("\n"));
  document.adoptedStyleSheets = [fonts];
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(css.replace(/@font-face\s*\{[^}]*\}/g, "").replace(/(^|[},\s])(:root|html|body)(?=[\s,{])/g, "$1:host"));
  const host = h("div", {
    class: "preview",
    tabindex: "0",
    role: "region",
    "aria-label": label,
    lang: parsed.documentElement.lang,
  });
  const shadow = host.attachShadow({ mode: "open" });
  shadow.adoptedStyleSheets = [sheet];
  shadow.append(...parsed.body.childNodes);
  // Never another font in silence.
  for (const name of leftOut.split("\n").filter(Boolean)) {
    loadFont(name).catch(() => host.before(alertBox("warn", h("p", {}, t("styleFontMissing", { name })))));
  }
  return host;
}
