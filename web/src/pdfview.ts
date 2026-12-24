/** Shows the pages of a PDF as pictures. pdf.js runs no script of a PDF here:
 * only the page content is drawn, without links, forms or actions. */
import workerAddress from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?url";
import { h, t, tWhy, why } from "./ui.ts";

/** `lang` is the language of the document, empty if it is not known. */
export async function showPdf(target: HTMLElement, bytes: Uint8Array, lang: string): Promise<void> {
  try {
    const pdfjs = await import("pdfjs-dist/legacy/build/pdf.mjs");
    pdfjs.GlobalWorkerOptions.workerSrc = workerAddress;
    const task = pdfjs.getDocument({ data: bytes.slice(), useWasm: false });
    const document_ = await task.promise;
    for (let number = 1; number <= document_.numPages; number += 1) {
      if (!target.isConnected) break;
      const page = await document_.getPage(number);
      const base = page.getViewport({ scale: 1 });
      const scale = (Math.min(target.clientWidth || 360, 900) / base.width) * Math.min(devicePixelRatio, 2);
      const viewport = page.getViewport({ scale });
      const canvas = h("canvas", { "aria-hidden": "true" });
      canvas.width = Math.floor(viewport.width);
      canvas.height = Math.floor(viewport.height);
      await page.render({ canvas, viewport }).promise;
      const content = await page.getTextContent();
      const text = content.items.map((i) => ("str" in i ? i.str + (i.hasEOL ? "\n" : "") : "")).join("");
      const label = t("page", { page: number, pages: document_.numPages });
      target.append(
        h("section", { "aria-label": label }, canvas, h("div", { class: "sr", lang }, text), h("p", {}, label)),
      );
    }
    await task.destroy();
  } catch (error) {
    target.append(h("p", { role: "alert" }, tWhy("pdfFailed", why(error))));
  }
}
