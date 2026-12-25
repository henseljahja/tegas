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

async function check() {
  const value = amount.value;
  for (const place of demo.querySelectorAll("[data-amount]")) place.textContent = value;
  toggle.textContent = value === right ? text.break : text.fix;
  verdict.textContent = text.wait;
  result.textContent = "";
  try {
    const core = await load();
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
    verdict.textContent = errors > 0 ? text.bad : text.ok;
    result.textContent = diagnostics
      .map((d) => `quote.tegas:${d.line}:${d.column}: ${d.severity} ${d.code}: ${d.message}`)
      .join("\n");
  } catch (error) {
    verdict.textContent = text.failed;
    result.textContent = error.message;
    demo.classList.add("wrong");
  }
}

amount.disabled = toggle.disabled = false;
amount.addEventListener("input", check);
toggle.addEventListener("click", () => {
  amount.value = amount.value === right ? "1600000" : right;
  check();
});
demo.addEventListener("focusin", () => load().catch(() => {}), { once: true });
