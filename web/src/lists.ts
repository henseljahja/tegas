/** The trusted list and the provider keys of this page. The only network calls
 * of Tegas are here and in the login: company files and provider keys. */
import { core } from "./wasm.ts";
import { keep, stored, t, why } from "./ui.ts";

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

export interface Lists {
  /** The trusted list in its JSON form. Empty if there is no entry. */
  trusted: string;
  entries: Entry[];
  /** What could not be loaded, to show. */
  failures: string[];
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

async function companyFile(list: string, domain: string): Promise<string> {
  const tegas = await core();
  const file = await fetchBytes(tegas.company_file_address(domain));
  return tegas.trust_company(list, domain, file, Date.now() / 1000);
}

async function build(): Promise<Lists> {
  const tegas = await core();
  const failures: string[] = [];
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
    failures.push(t("settingsFailed", { why: why(error) }));
  }
  for (const one of registrations) {
    const claim = one["user-id-claim"] ?? (one.kind === "entra" ? "oid" : "sub");
    try {
      trusted = tegas.trust_register(
        trusted, one.kind, one.issuer, one.tenant ?? undefined, one["client-id"], one.domain, claim,
      );
    } catch (error) {
      failures.push(t("settingsFailed", { why: why(error) }));
    }
  }
  for (const domain of new Set([...domains, ...addedDomains()])) {
    try {
      trusted = await companyFile(trusted, domain);
    } catch (error) {
      failures.push(t("companyFailed", { domain, why: why(error) }));
    }
  }
  const entries = JSON.parse(tegas.trust_entries(trusted)) as Entry[];
  return { trusted, entries, failures };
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
export async function refreshKeys(issuers: string[]): Promise<{ keys: string; failures: string[] }> {
  const tegas = await core();
  const known = new Set((await lists()).entries.map((e) => e.issuer));
  let keys = stored("tegas.keys") ?? "";
  const failures: string[] = [];
  for (const issuer of new Set(issuers.filter((i) => known.has(i)))) {
    try {
      const found = await endpoints(issuer);
      const set = await fetchBytes(found.keys);
      keys = tegas.keys_observe(keys, issuer, set, Date.now() / 1000);
    } catch (error) {
      failures.push(t("keysFailed", { issuer, why: why(error) }));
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
