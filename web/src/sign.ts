/** The signing page. */
import { loginAnswer, type LoginAnswer } from "./answer.ts";
import { inAppBrowser } from "./inapp.ts";
import {
  addCompany, addedDomains, endpoints, exchange, lists, providerOf, refreshKeys, removeCompany, type Trusted,
} from "./lists.ts";
import { showPdf } from "./pdfview.ts";
import { parsePerson } from "./people.ts";
import { previewHost } from "./preview.ts";
import * as store from "./store.ts";
import { sourceId, vouchedId } from "./codes.ts";
import type { Key } from "./i18n.ts";
import {
  alertBox, button, engineText, field, fileInput, frame, h, invalid, lang, outputArea, Say, save, setTitle, t, why, type Run,
} from "./ui.ts";
import { core, engine } from "./wasm.ts";

/** The compressed size of the engine that a phone downloads. */
const ENGINE_MB = "7–9";

interface PersonRow {
  email: string;
  name: string;
  provider: string;
  state: "signed" | "rejected" | "both" | "missing";
}

/** A person in the answer of `verify`. */
interface Checked extends PersonRow {
  reason: string | null;
  login: "confirmed" | "not-confirmed" | null;
  time: string | null;
  registration: string | null;
  "vouched-by": string | null;
  source: string | null;
  "key-source": string | null;
  timestamp: { state: string; time: string } | null;
}

/** The states of the profile, the rules and the theme of a sealed file. */
interface Form {
  profile: { id: string; state: string; rules: string };
  theme: { id: string; state: string };
}

interface Opened extends Form {
  lang: string | null;
  statement: string;
  title: string;
  version: number;
  author: PersonRow;
  signers: PersonRow[];
  broken: number;
  attachments: { name: string; size: number }[];
}

interface Report extends Form {
  "exit-code": number;
  "content-unchanged": string;
  "pdf-matches-source": string;
  "final-pdf": string;
  author: Checked | null;
  signers: Checked[];
  signed: number;
  required: number;
  missing: string[];
  "logins-confirmed": number;
  logins: number;
  certified: string;
  "newer-version": string;
  "unused-attachments": string[];
  problems: { code: string; result: string; file: string | null; message: string }[];
}

interface File_ {
  name: string;
  bytes: Uint8Array;
}

type View =
  | { kind: "home" }
  | { kind: "file"; file: File_ }
  | { kind: "done"; file: File_; reject: boolean }
  | { kind: "merged"; file: File_; leftOut: string[]; checked: boolean; failures: Node[] }
  | { kind: "seal" };

let view: View = { kind: "home" };
interface Notice {
  kind: "bad" | "good";
  content: Node | string;
}

/** What to show on top of the next view. */
let notice: Notice | undefined;
let main: HTMLElement;
/** Set when the view changes, not when it is only drawn again. */
let moveFocus = false;

function go(next: View, message?: Notice): void {
  view = next;
  notice = message;
  moveFocus = true;
  draw();
  window.scrollTo(0, 0);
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

function peopleTable(author: PersonRow | Checked, signers: (PersonRow | Checked)[], lang = ""): HTMLElement {
  const details = (p: PersonRow | Checked): (Node | null)[] => {
    if (!("login" in p)) return [];
    const small = (text: string) => h("small", {}, text);
    if (p.login === "not-confirmed") return [small(t("unconfirmed"))];
    if (p.login === null) return [];
    return [
      small(t("loginDetail", { source: sourceText(p.source!), vouched: vouchedText(p["vouched-by"]!) })),
      small(t("registration", { id: p.registration! })),
      small(t("keyFrom", { source: keyText(p["key-source"]!) })),
      p.time === null ? null : small(t("tokenTime", { time: p.time })),
      small(
        p.timestamp === null
          ? t("stampNone")
          : t(p.timestamp.state === "confirmed" ? "stampConfirmed" : "stampOpen", { time: p.timestamp.time }),
      ),
    ];
  };
  // A phone shows a row on two lines, and Safari then forgets that this is a
  // table unless the roles are written out.
  const cell = { role: "cell" };
  const row = (p: PersonRow | Checked, role: Key) =>
    h(
      "tr",
      { role: "row" },
      h("td", cell, p.name, h("small", {}, p.email), ...details(p)),
      h("td", cell, t(role)),
      h(
        "td",
        cell,
        h("span", { class: `state ${p.state}` }, t(stateText[p.state])),
        "reason" in p && p.reason ? h("small", { class: "reason", lang }, p.reason) : null,
      ),
    );
  return h(
    "div",
    { class: "scroll" },
    h(
      "table",
      { class: "people", role: "table" },
      h("thead", { role: "rowgroup" }, h("tr", { role: "row" }, ...(["person", "role", "status"] as const).map((k) => h("th", { scope: "col", role: "columnheader" }, t(k))))),
      h("tbody", { role: "rowgroup" }, row(author, "author"), ...signers.map((p) => row(p, "signer"))),
    ),
    h("p", { class: "hint" }, `${t("nameByAuthor")}.`),
  );
}

/** Where the entry of a login came from, in the words of the trusted list. */
function sourceText(source: string): string {
  // The engine says so for an entry that the settings of this page registered.
  if (source === "added by hand") return t("fromSettings");
  return lang === "id" ? sourceId(source) : source;
}

/** Where the verifier got the key of a login. */
function keyText(source: string): string {
  if (source === "provider") return t("keyProvider");
  if (source === "published") return t("keyPublished");
  return source.startsWith("company:") ? t("keyCompany", { domain: source.slice("company:".length) }) : source;
}

function vouchedText(by: string): string {
  return lang === "id" ? vouchedId(by) : by;
}

/** The profile and the theme that the author sealed with, and their states. */
function formFacts(form: Form): Node[] {
  const state = (value: string) => t(value as Key);
  const fact = (label: Key, value: string) => [h("dt", {}, t(label)), h("dd", {}, value)];
  return [
    h(
      "dl",
      { class: "facts" },
      ...fact("profile", `${form.profile.id}: ${state(form.profile.state)}`),
      ...fact("rules", form.profile.rules === "not-checked" ? t("notChecked") : state(form.profile.rules)),
      ...fact("docTheme", `${form.theme.id}: ${state(form.theme.state)}`),
    ),
    ...(form.profile.state === "custom"
      ? [alertBox("warn", h("p", {}, t("customProfile", { id: form.profile.id })))]
      : []),
  ];
}

function list(items: (Node | string)[]): HTMLElement {
  return h("ul", {}, ...items.map((i) => h("li", {}, i)));
}

async function readFiles(files: File[]): Promise<File_[]> {
  return Promise.all(files.map(async (f) => ({ name: f.name, bytes: new Uint8Array(await f.arrayBuffer()) })));
}

async function openFile(file: File_, run: Run): Promise<void> {
  (await core()).open(file.bytes);
  if (run.current()) go({ kind: "file", file });
}

/** The logins that this browser trusts, with a button to forget those that
 * came from a company file. */
function trustedList(entries: Trusted[]): Node[] {
  const remove = (domain: string) =>
    button(t("remove", { domain }), "quiet", () => {
      removeCompany(domain);
      go({ kind: "home" }, { kind: "good", content: t("removed", { domain }) });
    });
  const rows = entries.flatMap((entry) =>
    entry.domains.map((domain) => {
      const company = entry.source.kind === "company-file";
      return h(
        "li",
        {},
        `${domain}: ${entry.issuer} (${t(company ? "fromCompany" : "fromSettings")}) `,
        company ? remove(domain) : null,
      );
    }),
  );
  const loaded = new Set(entries.flatMap((e) => e.domains));
  for (const domain of addedDomains().filter((d) => !loaded.has(d))) {
    rows.push(h("li", {}, `${domain}: ${t("notLoaded")} `, remove(domain)));
  }
  if (!rows.length) return [];
  const id = "trusted-title";
  return [h("h2", { id }, t("trustedTitle")), h("ul", { class: "trusted", "aria-labelledby": id }, ...rows)];
}

function home(): Node[] {
  const output = outputArea();
  const setup = h("div", { class: "stack" });
  const trusted = h("div", {});
  void lists().then(({ entries, shown, failures }) => {
    setup.append(
      ...(entries.length ? [] : [alertBox("warn", h("p", {}, t("noRegistration")))]),
      ...failures.map((f) => alertBox("bad", h("p", {}, f))),
    );
    trusted.append(...trustedList(shown));
  });

  const domain = h("input", { type: "text", autocapitalize: "off", autocomplete: "off", spellcheck: "false" });
  const addButton = button(t("add"), "secondary", () => {
    const value = domain.value.trim().toLowerCase();
    if (!value) return domain.focus();
    void companyOut.act(async () => {
      // The domain becomes part of an address.
      if (!/^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(value)) throw new Say(t("domainWrong"), domain);
      try {
        await addCompany(value);
      } catch (error) {
        throw new Say(engineText(why(error)), domain);
      }
      go({ kind: "home" }, { kind: "good", content: t("companyAdded", { domain: value }) });
    });
  });
  const companyOut = outputArea(addButton);

  const openInput = fileInput(".tegasx", (files) => {
    void output.act(async (run) => {
      const [file] = await readFiles(files);
      await openFile(file!, run);
    });
  });
  openInput.className = "main";
  const mergeInput = fileInput(
    ".tegasx",
    (files) => {
      void output.act(async (run) => {
        const copies = await readFiles(files);
        const tegas = await core();
        const { trusted, failures: listFailures } = await lists();
        const people = copies.flatMap((c) => {
          const o = JSON.parse(tegas.open(c.bytes)) as Opened;
          return [o.author, ...o.signers].map((p) => p.provider);
        });
        const { keys, failures } = await refreshKeys(people);
        const merged = tegas.merge(copies.map((c) => c.bytes), trusted, keys, Date.now() / 1000);
        const name = copies[0]!.name.replace(/\.tegasx$/i, "") + ".merged.tegasx";
        if (!run.current()) return;
        go({
          kind: "merged",
          file: { name, bytes: merged.sealed },
          leftOut: JSON.parse(merged.left_out) as string[],
          checked: merged.logins_checked,
          failures: [...listFailures, ...failures],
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
      output.root,
      button(t("newRound"), "secondary", () => {
        sealForm = undefined;
        go({ kind: "seal" });
      }),
    ),
    h(
      "div",
      { class: "card" },
      field(t("addCompany"), domain, t("addCompanyHint")),
      addButton,
      companyOut.root,
      trusted,
    ),
  ];
}

/** The answer about the author that was asked for. A name in a file is only a
 * claim, so it matches only with a confirmed login. */
function expectedAuthor(report: Report, expected: string | undefined): string {
  if (expected === undefined) return t("noneExpected");
  if (!report.author) return t("notChecked");
  if (report.problems.some((p) => p.code === "S3011")) return t("doesNotMatch");
  return t(report.author.login === "confirmed" ? "matches" : "notConfirmed");
}

function reportView(report: Report, finalName: string | undefined, expected: string | undefined, language: string): Node[] {
  const answers: Record<string, Key> = {
    yes: "yes",
    no: "no",
    "not-checked": "notChecked",
    matches: "matches",
    "does-not-match": "doesNotMatch",
    "not-confirmed": "notConfirmed",
    "none-supplied": "noneSupplied",
  };
  const certified: Record<string, Key> = {
    no: "noneFound",
    confirmed: "confirmed",
    "not-confirmed": "notConfirmed",
    "none-supplied": "noFinalPdf",
  };
  const code = report["exit-code"];
  const row = (label: Key, value: string) => [h("dt", {}, t(label)), h("dd", {}, value)];
  const fact = (label: Key, value: string) => row(label, t(answers[value] ?? "notChecked"));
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
      ...row("loginsConfirmed", t("ofCount", { count: report["logins-confirmed"], total: report.logins })),
      ...row("expectedAuthor", expectedAuthor(report, expected)),
      // The page takes no other copy, so it never compared one.
      ...row(
        "newerVersion",
        t(report["newer-version"] === "none-supplied" ? "newerNotChecked" : "notConfirmed"),
      ),
      ...row("certified", t(certified[report.certified] ?? "notChecked")),
    ),
    ...(finalName === undefined ? [] : [h("p", {}, t("checkedPdf", { name: finalName }))]),
    ...(report["unused-attachments"].length
      ? [h("p", {}, t("unused", { names: report["unused-attachments"].join(", ") }))]
      : []),
    // A file that cannot be read has no profile.
    ...(report.author ? [...formFacts(report), peopleTable(report.author, report.signers, language)] : []),
    h("p", { class: "hint" }, `${t("checked")} ${t("factsNote")}`),
    ...(report.problems.length
      ? [
          h("h3", {}, t("problems")),
          list(
            report.problems.map((p) => {
              const file = p.file === null ? "" : `${p.file}: `;
              return engineText(`${p.code} ${file}${p.message}`, p.code);
            }),
          ),
        ]
      : []),
  ];
}

function checkCard(file: File_, opened: Opened): HTMLElement {
  // The read of the chosen file, so that a check can wait for it.
  let finalPdf: Promise<File_> | undefined;
  const check = button(t("checkSignatures"), "secondary", () => {
    void output.act(async (run) => {
      const supplied = await finalPdf;
      const expected = author.value.trim() || undefined;
      const tegas = await withEngine(run.progress);
      const { trusted } = await lists();
      const { keys, failures } = await refreshKeys([opened.author, ...opened.signers].map((p) => p.provider));
      const now = Date.now() / 1000;
      const report = JSON.parse(tegas.verify(file.bytes, trusted, keys, now, supplied?.bytes.slice(), expected)) as Report;
      if (!run.current()) return;
      const complete = report.signed === report.required && report.author?.state === "signed";
      const shown = reportView(report, supplied?.name, expected, opened.lang ?? "") as HTMLElement[];
      run.show(
        ...failures.map((f) => alertBox("warn", h("p", {}, f))),
        ...shown,
        complete ? finalizeRow(file, trusted, keys) : null,
      );
      shown[0]!.tabIndex = -1;
      shown[0]!.focus();
    });
  });
  const output = outputArea(check);
  // The input is cleared after reading, so the name is shown beside it.
  const chosen = h("p", { class: "hint" });
  const pdfInput = fileInput(".pdf", (files) => {
    // An earlier answer was not about this file.
    output.reset();
    chosen.textContent = "";
    const read = readFiles(files).then(([f]) => f!);
    finalPdf = read;
    // The name stands there only with its bytes, and only for the last choice.
    // A file that cannot be read is reported by the check.
    read.then(
      (f) => {
        if (finalPdf === read) chosen.textContent = f.name;
      },
      () => {},
    );
  });
  const author = h("input", { type: "email", autocomplete: "off", spellcheck: "false" });
  author.addEventListener("input", output.reset);
  return h(
    "div",
    { class: "card" },
    h("h2", {}, t("checkSignatures")),
    field(t("expectAuthor"), author, t("expectAuthorHint")),
    field(t("finalPdfOptional"), pdfInput),
    chosen,
    check,
    output.root,
  );
}

function finalizeRow(file: File_, trusted: string, keys: string): HTMLElement {
  const attach = h("input", { type: "checkbox" });
  const make = button(t("finalize"), "secondary", () => {
    void output.act(async (run) => {
      const tegas = await withEngine(run.progress);
      const pdf = tegas.finalize(file.bytes, trusted, keys, Date.now() / 1000, attach.checked);
      const name = file.name.replace(/\.tegasx$/, "") + ".final.pdf";
      if (!run.current()) return;
      const saveButton = button(t("savePdf"), "secondary", () => save(name, pdf, "application/pdf"));
      run.show(saveButton);
      saveButton.focus();
    });
  });
  const output = outputArea(make);
  // The made PDF no longer fits the box.
  attach.addEventListener("change", output.reset);
  return h("div", {}, h("label", { class: "choice" }, attach, t("attachSealed")), h("div", {}, make), output.root);
}

/** What was typed in the sign panel, kept when the page is drawn again. */
let draft: { statement: string; who: number; reject: boolean; reason: string } | undefined;

/** The panel to sign or reject. */
function signCard(file: File_, opened: Opened): HTMLElement {
  // Nobody can sign before the author. A claim in someone's name stops nobody:
  // anyone can make one, and `prepare` looks at confirmed logins (SEAL 5).
  const people = [
    { person: opened.author, author: true },
    ...(opened.author.state === "missing" ? [] : opened.signers.map((person) => ({ person, author: false }))),
  ];
  const waiting = people.findIndex((one) => one.person.state === "missing");
  if (draft?.statement !== opened.statement) {
    draft = { statement: opened.statement, who: Math.max(waiting, 0), reject: false, reason: "" };
  }
  const kept = draft;
  const who = h("select", {});
  people.forEach(({ person }, i) => {
    const claim = person.state === "missing" ? "" : `, ${t("claimed", { state: t(stateText[person.state]) })}`;
    who.append(h("option", { value: String(i) }, `${person.name} <${person.email}>${claim}`));
  });
  who.value = String(kept.who);
  const reason = h("textarea", { rows: "3", maxlength: "2000", required: true });
  reason.value = kept.reason;
  const reasonField = field(t("reason"), reason);
  const radio = (value: string, label: Key) => {
    const input = h("input", { type: "radio", name: "decision", value });
    input.checked = (value === "reject") === kept.reject;
    return h("label", { class: "choice" }, input, t(label));
  };
  const decision = h(
    "fieldset",
    {},
    h("legend", {}, t("decision")),
    radio("sign", "decisionSign"),
    radio("reject", "decisionReject"),
  );
  const rejectBox = decision.querySelector<HTMLInputElement>("input[value=reject]")!;
  /** An author cannot reject. */
  const fields = () => {
    const author = people[Number(who.value)]!.author;
    decision.hidden = author;
    reasonField.hidden = author || !rejectBox.checked;
  };
  fields();

  const start = button(t("checkAndContinue"), "primary", () => {
    const { person, author } = people[Number(who.value)]!;
    const reject = rejectBox.checked && !author;
    if (reject && !reason.value.trim()) {
      const box = alertBox("bad", h("p", {}, t("reasonNeeded")));
      output.show(box);
      return invalid(reason, box);
    }
    const given = reject ? reason.value.trim() : undefined;
    void output.act(async (run) => {
      let key: CryptoKeyPair;
      try {
        key = (await crypto.subtle.generateKey("Ed25519", false, ["sign", "verify"])) as CryptoKeyPair;
      } catch {
        throw new Say(t("oldBrowser"));
      }
      const publicKey = new Uint8Array(await crypto.subtle.exportKey("raw", key.publicKey));
      // Without the engine (a phone short of memory), `prepare` warns that the
      // PDF could not be compared, as SEAL section 5 asks.
      const tegas = await withEngine(run.progress).catch(() => core());
      const { trusted, entries } = await lists();
      const { keys, failures } = await refreshKeys([opened.author, ...opened.signers].map((p) => p.provider));
      // An unknown provider is not contacted. `prepare` then says what is missing.
      const known = entries.some((e) => e.issuer === person.provider);
      const found = known ? await endpoints(person.provider) : undefined;
      const redirect = location.origin + location.pathname;
      // The choice changed while this run was waiting.
      if (!run.current()) return;
      const login = tegas.prepare(
        file.bytes, trusted, keys, Date.now() / 1000, author, person.email, given,
        publicKey, crypto.getRandomValues(new Uint8Array(96)),
        found?.authorization ?? "https://unknown.invalid/", redirect,
      );
      // What the key will sign, not what the controls say.
      const record = JSON.parse(login.record) as { role: Key; decision: string; reason: string | null };
      const warnings = [...failures, ...(JSON.parse(login.warnings) as string[]).map((w) => engineText(w))];
      const agree = h("input", { type: "checkbox", required: true });
      const host = new URL(person.provider).host;
      const goButton = button(t("logIn", { host }), "primary", () => {
        if (warnings.length && !agree.checked) {
          const box = alertBox("bad", h("p", {}, t("understoodNeeded")));
          agreeOut.show(box);
          return invalid(agree, box);
        }
        void agreeOut.act(async () => {
          const state = new URL(login.address).searchParams.get("state")!;
          await store.put(state, {
            sealed: file.bytes,
            name: file.name,
            pending: login.pending,
            key: key.privateKey,
            issuer: person.provider,
            redirect,
            reject: record.decision === "reject",
            saved: Date.now(),
          });
          location.assign(login.address);
        });
      });
      const agreeOut = outputArea(goButton);
      const fact = (label: Key, value: string) => [h("dt", {}, t(label)), h("dd", {}, value)];
      const heading = h(
        "h3",
        { id: "before-login", tabindex: "-1" },
        t(warnings.length ? "warnings" : "beforeLogin"),
      );
      // A changed choice needs a new check.
      start.hidden = true;
      run.show(
        h(
          "div",
          { class: "stack", role: "group", "aria-labelledby": heading.id },
          heading,
          h(
            "dl",
            { class: "facts" },
            ...fact("person", `${person.name} <${person.email}>`),
            ...fact("role", t(record.role)),
            ...fact("decision", t(record.decision === "reject" ? "decisionReject" : "decisionSign")),
          ),
          record.reason === null
            ? null
            : h("p", { class: "reason" }, `${t("reason")}: `, h("span", { lang: opened.lang ?? "" }, record.reason)),
          ...formFacts(opened),
          warnings.length ? alertBox("warn", list(warnings)) : null,
          warnings.length ? h("label", { class: "choice" }, agree, t("understood")) : null,
          h("p", { class: "hint" }, t("loginNote")),
          goButton,
          agreeOut.root,
        ),
      );
      heading.focus();
    });
  });
  const output = outputArea(start);
  const again = () => {
    Object.assign(kept, { who: Number(who.value), reject: rejectBox.checked, reason: reason.value });
    fields();
    start.hidden = false;
    output.reset();
  };
  who.addEventListener("change", again);
  decision.addEventListener("change", again);
  reason.addEventListener("input", again);

  return h(
    "div",
    { class: "card" },
    h("h2", {}, t("signTitle")),
    h("p", {}, t("readFirst")),
    opened.author.state === "missing" ? h("p", {}, t("authorFirst")) : null,
    waiting < 0 ? h("p", {}, `${t("nothingToSign")} ${t("claimsCanSign")}`) : null,
    field(t("signAs"), who),
    decision,
    reasonField,
    h("div", {}, start),
    output.root,
  );
}

/** The document as headings, lists and tables, for those who cannot see the
 * pages. */
function textView(file: File_): Node[] {
  let shown = false;
  const toggle = button(
    t("readText"),
    "secondary",
    () => {
      shown = !shown;
      toggle.setAttribute("aria-expanded", String(shown));
      if (!shown) return output.reset();
      void output.act(async (run) => {
        const module = await core();
        const html = module.text_view(file.bytes);
        const view = previewHost(html, t("textView"), module.text_view_left_out(file.bytes));
        run.show(h("p", { class: "hint" }, t("textNote")), view);
      });
    },
    { "aria-expanded": "false" },
  );
  const output = outputArea(toggle);
  return [toggle, output.root];
}

function fileView(file: File_, tegas: Awaited<ReturnType<typeof core>>): Node[] {
  const opened = JSON.parse(tegas.open(file.bytes)) as Opened;
  const pages = h("div", { class: "pages" });
  const signedCount = opened.signers.filter((p) => p.state === "signed").length;
  const missing = opened.signers.filter((p) => p.state === "missing").map((p) => p.name);
  // What stands below the pages is shown when the pages have their place, so
  // that no button moves away from a tap.
  const below = h("div", { class: "stack", hidden: true });
  const show = () => showPdf(pages, tegas.sealed_file(file.bytes, "document.pdf"), opened.lang ?? "", () => (below.hidden = false));
  queueMicrotask(() => void show());
  below.append(
    h(
      "div",
      { class: "card" },
      h("h2", {}, t("attachments")),
      opened.attachments.length
        ? h(
            "ul",
            { class: "files" },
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
  );
  return [
    h(
      "div",
      { class: "row spread" },
      h("h1", opened.lang ? { lang: opened.lang } : {}, opened.title),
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
    h("div", { class: "card" }, h("h2", {}, t("document")), ...textView(file), pages),
    below,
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

/** The fields of a new signing round. The same elements are used again when the
 * page is drawn again, so nothing that was typed or chosen is lost. */
let sealForm: ReturnType<typeof newSealForm> | undefined;

function newSealForm() {
  return {
    source: h("input", { type: "file", accept: ".tegas", required: true }),
    files: h("input", { type: "file", multiple: true }),
    author: h("input", { type: "text", autocomplete: "off", required: true }),
    signers: h("textarea", { rows: "6", spellcheck: "false", required: true }),
  };
}

function sealView(): Node[] {
  const { source, files, author, signers } = (sealForm ??= newSealForm());
  const make = button(t("sealButton"), "primary", () => {
    void output.act(async (run) => {
      const chosen = source.files?.[0];
      if (!chosen) throw new Say(t("chooseSource"), source);
      const { entries } = await lists();
      const lines = [
        { line: author.value, from: author },
        ...signers.value.split("\n").filter((l) => l.trim()).map((line) => ({ line, from: signers })),
      ];
      const people = lines.map(({ line, from }) => {
        const person = parsePerson(line);
        if (!person) throw new Say(t("personWrong", { line }), from);
        const provider = providerOf(entries, person.email);
        if (!provider) throw new Say(t("noProvider", { email: person.email }), from);
        return { ...person, provider };
      });
      const attached = await readFiles([...(files.files ?? [])]);
      const tegas = await withEngine(run.progress);
      const sealed = tegas.seal(
        new Uint8Array(await chosen.arrayBuffer()),
        attached.map((f) => f.name),
        attached.map((f) => f.bytes),
        JSON.stringify(people),
      );
      if (!run.current()) return;
      go({ kind: "file", file: { name: chosen.name.replace(/\.tegas$/, "") + ".tegasx", bytes: sealed } });
    });
  });
  const output = outputArea(make);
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
      output.root,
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
          ...current.failures.map((f) => alertBox("warn", h("p", {}, f))),
          peopleTable(opened.author, opened.signers),
          h("p", { class: "hint" }, t(current.checked ? "checked" : "claims")),
          current.leftOut.length
            ? alertBox("warn", h("p", {}, t("leftOut")), list(current.leftOut.map((p) => engineText(p))))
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
          notice ? alertBox(notice.kind, h("p", { class: "notice" }, notice.content)) : null,
          ...content(tegas),
        ),
      );
      main.dataset.view = view.kind;
      const heading = main.querySelector("h1")!;
      setTitle(heading.textContent ?? "");
      if (moveFocus) {
        moveFocus = false;
        // A message is read before the heading.
        const target = main.querySelector<HTMLElement>(".notice") ?? heading;
        target.tabIndex = -1;
        target.focus();
      }
    },
    (error) => main.replaceChildren(alertBox("bad", h("p", {}, engineText(why(error))))),
  );
}

/** Comes back from the provider: exchange, check, sign, and forget the key. */
async function finish(answer: LoginAnswer): Promise<void> {
  const waiting = await store.take(answer.state);
  if (!waiting) return go({ kind: "home" }, { kind: "bad", content: t("loginLost") });
  const file = { name: waiting.name, bytes: waiting.sealed };
  if (answer.error !== null) {
    return go({ kind: "file", file }, { kind: "bad", content: t("loginRefused", { code: answer.error }) });
  }
  const status = h("p", { role: "status" });
  main.replaceChildren(status);
  status.textContent = t("working");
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
    go({ kind: "file", file }, { kind: "bad", content: h("span", {}, `${t("failed")}: `, engineText(why(error))) });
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
