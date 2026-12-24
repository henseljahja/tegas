/** The signing page. */
import { loginAnswer, type LoginAnswer } from "./answer.ts";
import { inAppBrowser } from "./inapp.ts";
import { addCompany, endpoints, exchange, lists, providerOf, refreshKeys } from "./lists.ts";
import { showPdf } from "./pdfview.ts";
import { parsePerson } from "./people.ts";
import * as store from "./store.ts";
import type { Key } from "./i18n.ts";
import { alertBox, button, field, fileInput, frame, h, save, t, why } from "./ui.ts";
import { core, engine } from "./wasm.ts";

/** The compressed size of the engine that a phone downloads. */
const ENGINE_MB = "7–9";

interface PersonRow {
  email: string;
  name: string;
  provider: string;
  state: "signed" | "rejected" | "both" | "missing";
}

interface Opened {
  statement: string;
  title: string;
  version: number;
  author: PersonRow;
  signers: PersonRow[];
  broken: number;
  attachments: { name: string; size: number }[];
}

interface Report {
  "exit-code": number;
  "content-unchanged": string;
  "pdf-matches-source": string;
  "final-pdf": string;
  author: PersonRow | null;
  signers: PersonRow[];
  signed: number;
  required: number;
  missing: string[];
  problems: { code: string; result: string; message: string }[];
}

interface File_ {
  name: string;
  bytes: Uint8Array;
}

type View =
  | { kind: "home" }
  | { kind: "file"; file: File_ }
  | { kind: "done"; file: File_; reject: boolean }
  | { kind: "merged"; file: File_; leftOut: string[] }
  | { kind: "seal" };

let view: View = { kind: "home" };
/** An error to show on top of the next view. */
let notice: string | undefined;
let main: HTMLElement;

function go(next: View, error?: string): void {
  view = next;
  notice = error;
  draw();
  main.focus();
  window.scrollTo(0, 0);
}

/** Runs a slow action: the button is off, and a failure shows under it. */
async function act(
  source: HTMLButtonElement | null,
  output: HTMLElement,
  run: (progress: (text: string) => void) => Promise<void>,
): Promise<void> {
  if (source) source.disabled = true;
  const progress = (text: string) => output.replaceChildren(h("p", { role: "status" }, text));
  progress(t("working"));
  try {
    await run(progress);
  } catch (error) {
    output.replaceChildren(alertBox("bad", h("p", {}, `${t("failed")}: ${why(error)}`)));
  } finally {
    if (source) source.disabled = false;
  }
}

function withEngine(progress: (text: string) => void) {
  progress(t("engineLoading", { size: ENGINE_MB }));
  return engine();
}

const stateText: Record<PersonRow["state"], Key> = {
  signed: "signed",
  rejected: "rejected",
  both: "both",
  missing: "missing",
};

function peopleTable(author: PersonRow, signers: PersonRow[]): HTMLElement {
  const row = (p: PersonRow, role: Key) =>
    h(
      "tr",
      {},
      h("td", {}, p.name, h("small", {}, p.email)),
      h("td", {}, t(role)),
      h("td", {}, h("span", { class: `state ${p.state}` }, t(stateText[p.state]))),
    );
  return h(
    "div",
    { class: "scroll" },
    h(
      "table",
      { class: "people" },
      h("thead", {}, h("tr", {}, ...(["person", "role", "status"] as const).map((k) => h("th", { scope: "col" }, t(k))))),
      h("tbody", {}, row(author, "author"), ...signers.map((p) => row(p, "signer"))),
    ),
    h("p", { class: "hint" }, `${t("nameByAuthor")}.`),
  );
}

function list(items: string[]): HTMLElement {
  return h("ul", {}, ...items.map((i) => h("li", {}, i)));
}

async function readFiles(files: File[]): Promise<File_[]> {
  return Promise.all(files.map(async (f) => ({ name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) })));
}

async function openFile(file: File_, output: HTMLElement): Promise<void> {
  await act(null, output, async () => {
    (await core()).open(file.bytes);
    go({ kind: "file", file });
  });
}

function home(): Node[] {
  const output = h("div", {});
  const setup = h("div", { class: "stack" });
  void lists().then(({ entries, failures }) => {
    setup.append(
      ...(entries.length ? [] : [alertBox("warn", h("p", {}, t("noRegistration")))]),
      ...failures.map((f) => alertBox("warn", h("p", {}, f))),
    );
  });

  const domain = h("input", { type: "text", autocapitalize: "off", autocomplete: "off", spellcheck: "false" });
  const companyOut = h("div", {});
  const addButton = button(t("add"), "secondary", () => {
    const value = domain.value.trim().toLowerCase();
    if (!value) return domain.focus();
    void act(addButton, companyOut, async () => {
      await addCompany(value);
      go({ kind: "home" });
    });
  });

  const openInput = fileInput(".tegasx", (files) => {
    void readFiles(files).then(([file]) => openFile(file!, output));
  });
  const mergeInput = fileInput(
    ".tegasx",
    (files) => {
      void act(null, output, async () => {
        const copies = await readFiles(files);
        const tegas = await core();
        const { trusted } = await lists();
        const people = copies.flatMap((c) => {
          const o = JSON.parse(tegas.open(c.bytes)) as Opened;
          return [o.author, ...o.signers].map((p) => p.provider);
        });
        const { keys } = await refreshKeys(people);
        const merged = tegas.merge(copies.map((c) => c.bytes), trusted, keys, Date.now() / 1000);
        const name = copies[0]!.name.replace(/\.tegasx$/i, "") + ".merged.tegasx";
        go({
          kind: "merged",
          file: { name, bytes: merged.sealed },
          leftOut: JSON.parse(merged.left_out) as string[],
        });
      });
    },
    true,
  );

  return [
    h("h1", {}, t("homeTitle")),
    h("p", {}, t("homeLead")),
    setup,
    h(
      "div",
      { class: "card" },
      field(t("openSealed"), openInput),
      field(t("openMerge"), mergeInput, t("mergeHint")),
      output,
      button(t("newRound"), "secondary", () => go({ kind: "seal" })),
    ),
    h("div", { class: "card" }, field(t("addCompany"), domain, t("addCompanyHint")), addButton, companyOut),
  ];
}

function reportView(report: Report): Node[] {
  const answers: Record<string, Key> = {
    yes: "yes",
    no: "no",
    "not-checked": "notChecked",
    matches: "matches",
    "does-not-match": "doesNotMatch",
    "not-confirmed": "notConfirmed",
    "none-supplied": "noneSupplied",
  };
  const code = report["exit-code"];
  const fact = (label: Key, value: string) => [h("dt", {}, t(label)), h("dd", {}, t(answers[value] ?? "notChecked"))];
  return [
    alertBox(
      code === 0 ? "good" : code === 3 ? "warn" : "bad",
      h("p", {}, t(code === 0 ? "resultPass" : code === 3 ? "resultPartial" : "resultFail")),
    ),
    h("p", {}, h("strong", {}, t("countSigned", { signed: report.signed, required: report.required }))),
    report.missing.length ? h("p", {}, t("waitingFor", { names: report.missing.join(", ") })) : h("span", {}),
    h(
      "dl",
      { class: "facts" },
      ...fact("content", report["content-unchanged"]),
      ...fact("pdfMatches", report["pdf-matches-source"]),
      ...fact("finalPdf", report["final-pdf"]),
    ),
    ...(report.author ? [peopleTable(report.author, report.signers)] : []),
    h("p", { class: "hint" }, `${t("checked")} ${t("factsNote")}`),
    ...(report.problems.length
      ? [h("h3", {}, t("problems")), list(report.problems.map((p) => p.message.startsWith(p.code) ? p.message : `${p.code} ${p.message}`)), h("p", { class: "hint" }, t("englishNote"))]
      : []),
  ];
}

function checkCard(file: File_, opened: Opened): HTMLElement {
  const output = h("div", { class: "stack", "aria-live": "polite" });
  let finalPdf: Uint8Array | undefined;
  const pdfInput = fileInput(".pdf", (files) => void readFiles(files).then(([f]) => (finalPdf = f!.bytes)));
  // The input is cleared after reading, so the name is shown beside it.
  const chosen = h("p", { class: "hint" });
  pdfInput.addEventListener("change", () => (chosen.textContent = pdfInput.files?.[0]?.name ?? chosen.textContent), {
    capture: true,
  });

  const check = button(t("checkSignatures"), "secondary", () => {
    void act(check, output, async (progress) => {
      const tegas = await withEngine(progress);
      const { trusted } = await lists();
      const { keys, failures } = await refreshKeys([opened.author, ...opened.signers].map((p) => p.provider));
      const now = Date.now() / 1000;
      const report = JSON.parse(tegas.verify(file.bytes, trusted, keys, now, finalPdf?.slice())) as Report;
      output.replaceChildren(...failures.map((f) => alertBox("warn", h("p", {}, f))), ...reportView(report));
      const complete = report.signed === report.required && report.author?.state === "signed";
      if (complete) output.append(finalizeRow(file, trusted, keys));
    });
  });
  return h(
    "div",
    { class: "card" },
    h("h2", {}, t("checkSignatures")),
    field(t("finalPdfOptional"), pdfInput),
    chosen,
    check,
    output,
  );
}

function finalizeRow(file: File_, trusted: string, keys: string): HTMLElement {
  const attach = h("input", { type: "checkbox" });
  const output = h("div", {});
  const make = button(t("finalize"), "secondary", () => {
    void act(make, output, async (progress) => {
      const tegas = await withEngine(progress);
      const pdf = tegas.finalize(file.bytes, trusted, keys, Date.now() / 1000, attach.checked);
      const name = file.name.replace(/\.tegasx$/, "") + ".final.pdf";
      output.replaceChildren(button(t("savePdf"), "secondary", () => save(name, pdf, "application/pdf")));
    });
  });
  return h("div", {}, h("label", { class: "choice" }, attach, t("attachSealed")), h("div", {}, make), output);
}

/** The panel to sign or reject. */
function signCard(file: File_, opened: Opened): HTMLElement {
  const card = h("div", { class: "card" }, h("h2", {}, t("signTitle")));
  const open = [
    ...(opened.author.state === "missing" ? [{ person: opened.author, author: true }] : []),
    // A signer cannot sign before the author.
    ...(opened.author.state === "missing"
      ? []
      : opened.signers.filter((p) => p.state === "missing").map((person) => ({ person, author: false }))),
  ];
  if (!open.length) {
    card.append(h("p", {}, t("nothingToSign")));
    return card;
  }
  const who = h("select", {});
  open.forEach((one, i) => who.append(h("option", { value: String(i) }, `${one.person.name} <${one.person.email}>`)));
  const reason = h("textarea", { rows: "3", maxlength: "2000" });
  const reasonField = field(t("reason"), reason);
  reasonField.hidden = true;
  const radio = (value: string, label: Key) => {
    const input = h("input", { type: "radio", name: "decision", value });
    input.checked = value === "sign";
    input.addEventListener("change", () => (reasonField.hidden = value === "sign"));
    return h("label", { class: "choice" }, input, t(label));
  };
  const decision = h(
    "fieldset",
    {},
    h("legend", {}, t("decision")),
    radio("sign", "decisionSign"),
    radio("reject", "decisionReject"),
  );
  const output = h("div", { class: "stack" });
  const actions = h("div", {});

  const isReject = () => decision.querySelector<HTMLInputElement>("input[value=reject]")!.checked;
  const start = button(t("checkAndContinue"), "primary", () => {
    const { person, author } = open[Number(who.value)]!;
    const reject = isReject() && !author;
    if (reject && !reason.value.trim()) {
      output.replaceChildren(alertBox("bad", h("p", {}, t("reasonNeeded"))));
      return reason.focus();
    }
    void act(start, output, async (progress) => {
      let key: CryptoKeyPair;
      try {
        key = (await crypto.subtle.generateKey("Ed25519", false, ["sign", "verify"])) as CryptoKeyPair;
      } catch {
        throw new Error(t("oldBrowser"));
      }
      const publicKey = new Uint8Array(await crypto.subtle.exportKey("raw", key.publicKey));
      // Without the engine (a phone short of memory), `prepare` warns that the
      // PDF could not be compared, as SEAL section 5 asks.
      const tegas = await withEngine(progress).catch(() => core());
      const { trusted, entries } = await lists();
      const { keys, failures } = await refreshKeys([opened.author, ...opened.signers].map((p) => p.provider));
      // An unknown provider is not contacted. `prepare` then says what is missing.
      const known = entries.some((e) => e.issuer === person.provider);
      const found = known ? await endpoints(person.provider) : undefined;
      const redirect = location.origin + location.pathname;
      const login = tegas.prepare(
        file.bytes, trusted, keys, Date.now() / 1000, author, person.email,
        reject ? reason.value.trim() : undefined,
        publicKey, crypto.getRandomValues(new Uint8Array(96)),
        found?.authorization ?? "https://unknown.invalid/", redirect,
      );
      const warnings = [...failures, ...(JSON.parse(login.warnings) as string[])];
      const agree = h("input", { type: "checkbox" });
      const agreeOut = h("div", {});
      const host = new URL(person.provider).host;
      const goButton = button(t("logIn", { host }), "primary", () => {
        if (warnings.length && !agree.checked) {
          agreeOut.replaceChildren(alertBox("bad", h("p", {}, t("understoodNeeded"))));
          return agree.focus();
        }
        void act(goButton, agreeOut, async () => {
          const state = new URL(login.address).searchParams.get("state")!;
          await store.put(state, {
            sealed: file.bytes,
            name: file.name,
            pending: login.pending,
            key: key.privateKey,
            issuer: person.provider,
            redirect,
            reject,
            saved: Date.now(),
          });
          location.assign(login.address);
        });
      });
      // A changed choice needs a new check.
      start.hidden = true;
      output.replaceChildren(
        ...(warnings.length
          ? [
              alertBox("warn", h("p", {}, h("strong", {}, t("warnings"))), list(warnings)),
              h("label", { class: "choice" }, agree, t("understood")),
            ]
          : []),
        h("p", { class: "hint" }, t("loginNote")),
        goButton,
        agreeOut,
      );
    });
  });
  const again = () => {
    start.hidden = false;
    output.replaceChildren();
  };
  who.addEventListener("change", again);
  decision.addEventListener("change", again);
  reason.addEventListener("input", again);

  actions.append(start);
  card.append(
    h("p", {}, t("readFirst")),
    ...(opened.author.state === "missing" ? [h("p", {}, t("authorFirst"))] : []),
    field(t("signAs"), who),
    ...(open[0]!.author ? [] : [decision, reasonField]),
    actions,
    output,
  );
  return card;
}

function fileView(file: File_, tegas: Awaited<ReturnType<typeof core>>): Node[] {
  const opened = JSON.parse(tegas.open(file.bytes)) as Opened;
  const pages = h("div", { class: "pages" });
  const signedCount = opened.signers.filter((p) => p.state === "signed").length;
  const missing = opened.signers.filter((p) => p.state === "missing").map((p) => p.name);
  queueMicrotask(() => void showPdf(pages, tegas.sealed_file(file.bytes, "document.pdf")));
  return [
    h(
      "div",
      { class: "row spread" },
      h("h1", {}, opened.title),
      button(t("close"), "quiet", () => go({ kind: "home" })),
    ),
    h("p", { class: "hint" }, `${file.name} · ${t("versionLine", { version: opened.version })}`),
    h(
      "div",
      { class: "card" },
      h("h2", {}, t("people")),
      h("p", {}, h("strong", {}, t("countSigned", { signed: signedCount, required: opened.signers.length }))),
      missing.length ? h("p", {}, t("waitingFor", { names: missing.join(", ") })) : null,
      peopleTable(opened.author, opened.signers),
      h("p", { class: "hint" }, t("claims")),
      opened.broken ? alertBox("bad", h("p", {}, t("broken", { count: opened.broken }))) : null,
    ),
    h("div", { class: "card" }, h("h2", {}, t("document")), pages),
    h(
      "div",
      { class: "card" },
      h("h2", {}, t("attachments")),
      opened.attachments.length
        ? h(
            "ul",
            {},
            ...opened.attachments.map((a) =>
              h(
                "li",
                {},
                button(t("download", { name: a.name }), "quiet", () =>
                  save(a.name, tegas.sealed_file(file.bytes, `attachments/${a.name}`)),
                ),
              ),
            ),
          )
        : h("p", {}, t("noAttachments")),
      h("p", { class: "hint" }, t("attachmentHint")),
    ),
    signCard(file, opened),
    checkCard(file, opened),
  ];
}

function saveRow(file: File_): HTMLElement {
  const share = new File([file.bytes as BlobPart], file.name, { type: "application/zip" });
  return h(
    "div",
    { class: "row" },
    button(t("save"), "primary", () => save(file.name, file.bytes)),
    navigator.canShare?.({ files: [share] })
      ? button(t("share"), "secondary", () => void navigator.share({ files: [share] }).catch(() => {}))
      : null,
  );
}

function sealView(): Node[] {
  const source = h("input", { type: "file", accept: ".tegas" });
  const files = h("input", { type: "file", multiple: true });
  const author = h("input", { type: "text", autocomplete: "off" });
  const signers = h("textarea", { rows: "6", spellcheck: "false" });
  const output = h("div", {});
  const make = button(t("sealButton"), "primary", () => {
    void act(make, output, async (progress) => {
      const chosen = source.files?.[0];
      if (!chosen) throw new Error(t("chooseSource"));
      const { entries } = await lists();
      const people = [author.value, ...signers.value.split("\n").filter((l) => l.trim())].map((line) => {
        const person = parsePerson(line);
        if (!person) throw new Error(t("personWrong", { line }));
        const provider = providerOf(entries, person.email);
        if (!provider) throw new Error(t("noProvider", { email: person.email }));
        return { ...person, provider };
      });
      const attached = await readFiles([...(files.files ?? [])]);
      const tegas = await withEngine(progress);
      const sealed = tegas.seal(
        new Uint8Array(await chosen.arrayBuffer()),
        attached.map((f) => f.name),
        attached.map((f) => f.bytes),
        JSON.stringify(people),
      );
      go({ kind: "file", file: { name: chosen.name.replace(/\.tegas$/, "") + ".tegasx", bytes: sealed } });
    });
  });
  return [
    h("h1", {}, t("sealTitle")),
    h("p", {}, t("sealLead")),
    h(
      "div",
      { class: "card" },
      field(t("sealSource"), source),
      field(t("sealFiles"), files),
      field(t("sealAuthor"), author, t("personHint")),
      field(t("sealSigners"), signers, t("personHint")),
      h("div", { class: "row" }, make, button(t("back"), "quiet", () => go({ kind: "home" }))),
      output,
    ),
  ];
}

function content(tegas: Awaited<ReturnType<typeof core>>): Node[] {
  const current = view;
  switch (current.kind) {
    case "home":
      return home();
    case "seal":
      return sealView();
    case "file":
      return fileView(current.file, tegas);
    case "done":
      return [
        h("h1", {}, t(current.reject ? "rejectedTitle" : "signedTitle")),
        h(
          "div",
          { class: "card" },
          h("p", {}, t("saveNote")),
          saveRow(current.file),
          button(t("openSigned"), "quiet", () => go({ kind: "file", file: current.file })),
        ),
      ];
    case "merged": {
      const opened = JSON.parse(tegas.open(current.file.bytes)) as Opened;
      const signed = opened.signers.filter((p) => p.state === "signed").length;
      return [
        h("h1", {}, t("mergeTitle")),
        h(
          "div",
          { class: "card" },
          h("p", {}, h("strong", {}, t("countSigned", { signed, required: opened.signers.length }))),
          peopleTable(opened.author, opened.signers),
          current.leftOut.length
            ? alertBox("warn", h("p", {}, t("leftOut")), list(current.leftOut))
            : null,
          saveRow(current.file),
          button(t("openMerged"), "quiet", () => go({ kind: "file", file: current.file })),
        ),
      ];
    }
  }
}

function draw(): void {
  const shown = view;
  void core().then(
    (tegas) => {
      if (shown !== view) return;
      main.replaceChildren(
        h(
          "div",
          { class: "stack" },
          inAppBrowser(navigator.userAgent) ? alertBox("warn", h("p", {}, t("inApp"))) : null,
          notice ? alertBox("bad", h("p", {}, notice)) : null,
          ...content(tegas),
        ),
      );
      main.dataset.view = view.kind;
    },
    (error) => main.replaceChildren(alertBox("bad", h("p", {}, why(error)))),
  );
}

/** Comes back from the provider: exchange, check, sign, and forget the key. */
async function finish(answer: LoginAnswer): Promise<void> {
  const waiting = await store.take(answer.state);
  if (!waiting) return go({ kind: "home" }, t("loginLost"));
  const file = { name: waiting.name, bytes: waiting.sealed };
  if (answer.error !== null) return go({ kind: "file", file }, t("loginRefused", { code: answer.error }));
  main.replaceChildren(h("p", { role: "status" }, t("working")));
  try {
    // Signing after the login needs no PDF engine.
    const tegas = await core();
    const { trusted } = await lists();
    // This also compares `state` with the one that was sent.
    const verifier = tegas.code_verifier(waiting.pending, answer.state);
    let token = answer.idToken;
    if (token === null) {
      const found = await endpoints(waiting.issuer);
      const client = JSON.parse(waiting.pending) as { "client-id": string };
      token = await exchange(found.token ?? "", {
        grant_type: "authorization_code",
        code: answer.code ?? "",
        redirect_uri: waiting.redirect,
        client_id: client["client-id"],
        code_verifier: verifier,
      });
    }
    const opened = JSON.parse(tegas.open(waiting.sealed)) as Opened;
    const { keys } = await refreshKeys([opened.author, ...opened.signers].map((p) => p.provider));
    const signature = new Uint8Array(
      await crypto.subtle.sign("Ed25519", waiting.key, tegas.signing_bytes(waiting.pending) as BufferSource),
    );
    const sealed = tegas.complete(waiting.sealed, waiting.pending, token, signature, trusted, keys, Date.now() / 1000);
    const person = (JSON.parse(waiting.pending) as { email: string }).email.split("@")[0]!;
    const name = `${waiting.name.replace(/\.tegasx$/i, "")}.${person.replace(/[^A-Za-z0-9_-]/g, "")}.tegasx`;
    go({ kind: "done", file: { name, bytes: sealed }, reject: waiting.reject });
  } catch (error) {
    go({ kind: "file", file }, `${t("failed")}: ${why(error)}`);
  }
}

const answer = loginAnswer(location.search, location.hash);
if (answer) history.replaceState(null, "", location.pathname);

let started = false;
frame("sign", (element) => {
  main = element;
  if (started || !answer) draw();
});
started = true;
if (answer) void finish(answer);
void store.forgetOld().catch(() => {});
