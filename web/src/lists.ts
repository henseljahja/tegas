/** The trusted list and the provider keys of this page. The only network calls
 * of Tegas are here and in the login: company files and provider keys. */
import { core, type Tegas } from "./wasm.ts";
import { keep, stored, tWhy, why } from "./ui.ts";

interface Registration {
  kind: string;
  issuer: string;
  tenant?: string | null;
  "client-id": string;
  domain: string;
  "user-id-claim"?: string;
}

export interface Entry {
  issuer: string;
  domains: string[];
}

/** An entry in the JSON of a trusted list (SEAL 7.1). */
export interface Trusted {
  issuer: string;
  "client-ids": string[];
  domains: string[];
  source: { kind: string; address: string | null };
}

export interface Lists {
  /** The trusted list in its JSON form. Empty if there is no entry. */
  trusted: string;
  entries: Entry[];
  /** The entries of `trusted`, to show. */
  shown: Trusted[];
  /** What could not be loaded, to show. */
  failures: Node[];
}

async function fetchBytes(address: string, init: RequestInit = {}): Promise<Uint8Array> {
  const answer = await fetch(address, {
    credentials: "omit",
    redirect: "error",
    referrerPolicy: "no-referrer",
    cache: "no-store",
    signal: AbortSignal.timeout(20_000),
    ...init,
  });
  if (!answer.ok) throw new Error(`HTTP ${answer.status}`);
  return new Uint8Array(await answer.arrayBuffer());
}

export function addedDomains(): string[] {
  return (stored("tegas.domains") ?? "").split("\n").filter(Boolean);
}

let loaded: Promise<Lists> | undefined;

/** The entries that a company file gave, for each domain. They are kept, so
 * that a changed file is a conflict (SEAL 7.2) and not a new truth. */
const PINS = "tegas.pins";

function pins(): Record<string, Trusted[]> {
  try {
    return JSON.parse(stored(PINS) ?? "{}") as Record<string, Trusted[]>;
  } catch {
    return {};
  }
}

function entriesOf(list: string): Trusted[] {
  return list ? (JSON.parse(list) as { entries: Trusted[] }).entries : [];
}

/** The list with the kept entries of a domain. */
function withPinned(tegas: Tegas, list: string, pinned: Trusted[]): string {
  const next = JSON.stringify({ "trusted-list-version": 1, entries: [...entriesOf(list), ...pinned] });
  tegas.trust_entries(next); // Throws if the module does not accept the list.
  return next;
}

/** Fetches the file of `domain`, adds it to `list` and keeps its entries. */
async function companyFile(list: string, domain: string): Promise<string> {
  const tegas = await core();
  const address = tegas.company_file_address(domain);
  const file = await fetchBytes(address);
  let next: string;
  try {
    next = tegas.trust_company(list, domain, file, Date.now() / 1000);
  } catch (error) {
    const old = entriesOf(list).filter((e) => e.source.address === address);
    if (!old.length || !String(error).startsWith('{"code":"S6004"')) throw error;
    // Show what was trusted and what the file says now.
    const now = entriesOf(tegas.trust_company("", domain, file, Date.now() / 1000));
    const name = (entries: Trusted[]) => entries.map((e) => `${e.issuer} (${e["client-ids"].join(", ")})`).join("; ");
    throw new Changed(`${why(error)} [S6004]`, name(old), name(now));
  }
  const mine = entriesOf(next).filter((e) => e.source.address === address);
  keep(PINS, JSON.stringify({ ...pins(), [domain]: mine }));
  return next;
}

class Changed extends Error {
  old: string;
  now: string;
  constructor(message: string, old: string, now: string) {
    super(message);
    this.old = old;
    this.now = now;
  }
}

async function build(): Promise<Lists> {
  const tegas = await core();
  const failures: Node[] = [];
  let trusted = "";
  let registrations: Registration[] = [];
  let domains: string[] = [];
  try {
    const settings = JSON.parse(new TextDecoder().decode(await fetchBytes("./tegas-settings.json"))) as {
      registrations?: Registration[];
      "company-domains"?: string[];
    };
    registrations = settings.registrations ?? [];
    domains = settings["company-domains"] ?? [];
  } catch (error) {
    failures.push(tWhy("settingsFailed", why(error)));
  }
  for (const one of registrations) {
    const claim = one["user-id-claim"] ?? (one.kind === "entra" ? "oid" : "sub");
    try {
      trusted = tegas.trust_register(
        trusted, one.kind, one.issuer, one.tenant ?? undefined, one["client-id"], one.domain, claim,
      );
    } catch (error) {
      failures.push(tWhy("settingsFailed", why(error)));
    }
  }
  for (const domain of new Set([...domains, ...addedDomains()])) {
    try {
      trusted = withPinned(tegas, trusted, pins()[domain] ?? []);
      trusted = await companyFile(trusted, domain);
    } catch (error) {
      failures.push(
        error instanceof Changed
          ? tWhy("companyChanged", error.message, { domain, old: error.old, now: error.now })
          : tWhy("companyFailed", why(error), { domain }),
      );
    }
  }
  const entries = JSON.parse(tegas.trust_entries(trusted)) as Entry[];
  return { trusted, entries, shown: entriesOf(trusted), failures };
}

export function lists(): Promise<Lists> {
  return (loaded ??= build());
}

/** Fetches the company file of a domain that the user typed. */
export async function addCompany(domain: string): Promise<void> {
  await companyFile((await lists()).trusted, domain);
  keep("tegas.domains", [...new Set([...addedDomains(), domain])].join("\n"));
  loaded = undefined;
}

/** Forgets a domain that the user added, and what its company file gave. */
export function removeCompany(domain: string): void {
  keep("tegas.domains", addedDomains().filter((d) => d !== domain).join("\n"));
  const kept = pins();
  delete kept[domain];
  keep(PINS, JSON.stringify(kept));
  loaded = undefined;
}

/** The entry of a person: the one at their provider that covers their domain. */
export function providerOf(entries: Entry[], email: string): string | undefined {
  const domain = email.slice(email.lastIndexOf("@") + 1).toLowerCase();
  return (
    entries.find((e) => e.domains.includes(domain)) ?? entries.find((e) => e.domains.includes("*"))
  )?.issuer;
}

export interface Endpoints {
  authorization: string;
  token: string | null;
  keys: string;
}

export async function endpoints(issuer: string): Promise<Endpoints> {
  const tegas = await core();
  const document = await fetchBytes(tegas.discovery_address(issuer));
  return JSON.parse(tegas.discovery(issuer, document)) as Endpoints;
}

/** Looks at the keys of those providers that the trusted list knows, and keeps
 * them, so that a later check still has a key that the provider has dropped. */
export async function refreshKeys(issuers: string[]): Promise<{ keys: string; failures: Node[] }> {
  const tegas = await core();
  const known = new Set((await lists()).entries.map((e) => e.issuer));
  let keys = stored("tegas.keys") ?? "";
  const failures: Node[] = [];
  for (const issuer of new Set(issuers.filter((i) => known.has(i)))) {
    try {
      const found = await endpoints(issuer);
      const set = await fetchBytes(found.keys);
      keys = tegas.keys_observe(keys, issuer, set, Date.now() / 1000);
    } catch (error) {
      failures.push(tWhy("keysFailed", why(error), { issuer }));
    }
  }
  keep("tegas.keys", keys);
  return { keys, failures };
}

/** The exchange of the code flow with PKCE, without a secret. */
export async function exchange(
  tokenAddress: string,
  form: Record<string, string>,
): Promise<string> {
  const answer = await fetchBytes(tokenAddress, {
    method: "POST",
    body: new URLSearchParams(form),
  });
  const parsed = JSON.parse(new TextDecoder().decode(answer)) as { id_token?: unknown };
  if (typeof parsed.id_token !== "string") throw new Error("no id_token in the answer");
  return parsed.id_token;
}
