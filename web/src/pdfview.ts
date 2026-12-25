/** Shows the pages of a PDF as pictures. pdf.js runs no script of a PDF here:
 * only the page content is drawn, without links, forms or actions. */
import workerAddress from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { h, t, tWhy, why } from "./ui.ts";

/** Every page gets its place first, and then `placed` is called. Pages that came
 * in one by one would move what is below them, and a tap on a button there could
 * miss it. `lang` is the language of the document, empty if it is not known. */
export async function showPdf(target: HTMLElement, bytes: Uint8Array, lang: string, placed: () => void): Promise<void> {
  const loading = h("p", { role: "status" });
  target.setAttribute("aria-busy", "true");
  target.append(loading);
  // Set after the region is on the page, so that it is read.
  loading.textContent = t("pagesLoading");
  try {
    const pdfjs = await import("pdfjs-dist/legacy/build/pdf.mjs");
    pdfjs.GlobalWorkerOptions.workerSrc = workerAddress;
    const task = pdfjs.getDocument({ data: bytes.slice(), useWasm: false });
    const document_ = await task.promise;
    const places = [];
    for (let number = 1; number <= document_.numPages; number += 1) {
      const page = await document_.getPage(number);
      const base = page.getViewport({ scale: 1 });
      const scale = (Math.min(target.clientWidth || 360, 900) / base.width) * Math.min(devicePixelRatio, 2);
      const viewport = page.getViewport({ scale });
      const canvas = h("canvas", { "aria-hidden": "true" });
      canvas.style.aspectRatio = `${Math.floor(viewport.width)} / ${Math.floor(viewport.height)}`;
      const text = h("div", { class: "sr", lang });
      const label = t("page", { page: number, pages: document_.numPages });
      places.push({ page, viewport, canvas, text, section: h("section", { "aria-label": label }, canvas, text, h("p", {}, label)) });
    }
    loading.replaceWith(...places.map((place) => place.section));
    placed();
    for (const { page, viewport, canvas, text } of places) {
      if (!target.isConnected) break;
      canvas.width = Math.floor(viewport.width);
      canvas.height = Math.floor(viewport.height);
      await page.render({ canvas, viewport }).promise;
      const content = await page.getTextContent();
      text.textContent = content.items.map((i) => ("str" in i ? i.str + (i.hasEOL ? "\n" : "") : "")).join("");
    }
    await task.destroy();
  } catch (error) {
    loading.remove();
    target.append(h("p", { role: "alert" }, tWhy("pdfFailed", why(error))));
    placed();
  }
  target.setAttribute("aria-busy", "false");
}
