/** The HTML of `Preview` as a part of the page. It is parsed apart from the page,
 * so nothing in it can run. */
import { h } from "./ui.ts";

/** The style goes in as a constructed sheet, which the security policy of the
 * page allows. The language of the document is kept. */
export function previewHost(html: string, label: string): HTMLDivElement {
  const parsed = new DOMParser().parseFromString(html, "text/html");
  const css = [...parsed.querySelectorAll("style")].map((s) => s.textContent).join("\n");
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
  return host;
}
