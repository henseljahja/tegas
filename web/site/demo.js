// The one script of the site: it runs the real checker on the example of the
// home page. The checker is loaded when the example is first touched.
import { unpack } from "./unpack.js";

const demo = document.getElementById("demo");
const text = demo.dataset;
const amount = demo.querySelector("input");
const toggle = demo.querySelector("button");
const result = demo.querySelector(".result");
const verdict = demo.querySelector(".verdict");
const right = amount.defaultValue;

let checker;
function load() {
  checker ??= import("./core.js")
    .then(async (core) => {
      const wasm = new URL("./core_bg.wasm.gzip", import.meta.url).href;
      await core.default({ module_or_path: await unpack(wasm, text.old) });
      return core;
    })
    .catch((error) => {
      checker = undefined;
      throw error;
    });
  return checker;
}

/** The answer is a live region, so the same text is not written twice. */
function write(place, words) {
  if (place.textContent !== words) place.textContent = words;
}

function show() {
  const value = amount.value;
  for (const place of demo.querySelectorAll("[data-amount]")) place.textContent = value;
  toggle.textContent = value === right ? text.break : text.fix;
}

let ready = false;
async function check() {
  const value = amount.value;
  // Only the first check waits, for the download.
  if (!ready) write(verdict, text.wait);
  try {
    const core = await load();
    ready = true;
    if (value !== amount.value) return;
    const encode = (source) => new TextEncoder().encode(source);
    let source = text.source.replace("{amount}", () => value);
    try {
      // The standard form, as a saved file has it: the columns stay lined up.
      source = core.format(encode(source));
    } catch {
      // The check names the syntax error.
    }
    const { diagnostics, errors } = JSON.parse(core.check(encode(source), ""));
    demo.classList.toggle("wrong", errors > 0);
    write(verdict, errors > 0 ? text.bad : text.ok);
    // The checker speaks English on both pages.
    result.lang = "en";
    write(result, diagnostics
      .map((d) => `quote.tegas:${d.line}:${d.column}: ${d.severity} ${d.code}: ${d.message}`)
      .join("\n"));
  } catch (error) {
    write(verdict, text.failed);
    // The message about an old browser is in the language of the page.
    result.lang = error.message === text.old ? document.documentElement.lang : "en";
    write(result, error.message);
    demo.classList.add("wrong");
  }
}

amount.disabled = toggle.disabled = false;
let timer;
amount.addEventListener("input", () => {
  show();
  clearTimeout(timer);
  timer = setTimeout(check, 250);
});
toggle.addEventListener("click", () => {
  amount.value = amount.value === right ? "1600000" : right;
  show();
  clearTimeout(timer);
  check();
});
demo.addEventListener("focusin", () => load().catch(() => {}), { once: true });
