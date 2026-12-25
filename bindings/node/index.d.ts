/** Signatures are previews. Do not use them for real sign-offs. */

type Content = string | Uint8Array;
type Files = Record<string, Content>;

export class TegasError extends Error {}

export interface Diagnostic {
  code: string;
  severity: "error" | "warning";
  line: number;
  column: number;
  fix: "safe" | "meaning";
  message: string;
}

/** `exit-code`: 0 all is right, 1 errors, 3 `verify` could not check something. */
export type Answer<T> = T & { "exit-code": 0 | 1 | 3 };

export function check(
  document: Content,
  options?: { attachments?: Files; baseline?: Content; profiles?: Files },
): Answer<{
  errors: number;
  warnings: number;
  profile: { name: string; released: boolean } | null;
  diagnostics: Diagnostic[];
  note: string | null;
}>;

export function checkAgainst(
  schema: Content,
  record: string,
  name: string,
  data: Content,
  options?: { profiles?: Files },
): Answer<{
  /** Empty when the schema has errors: then the file was not checked. */
  diagnostics: Diagnostic[];
  "schema-diagnostics": Diagnostic[];
}>;

export function fmt(document: Content): Answer<{
  changed: boolean;
  refused: boolean;
  diagnostics: Diagnostic[];
  text: string | null;
}>;

export function tree(
  document: Content,
  options?: { positions?: boolean; profiles?: Files },
): Answer<{ tree: unknown; diagnostics: Diagnostic[] }>;

declare function exportTo(
  document: Content,
  to: string,
  options?: {
    attachments?: Files;
    baseline?: Content;
    profiles?: Files;
    themes?: Files;
    section?: string[];
    record?: string;
    allow?: string[];
    tablesOnly?: boolean;
    embedSource?: boolean;
  },
): Answer<{
  output: Buffer | null;
  diagnostics: Diagnostic[];
  /** `latex`: the pictures that must be beside the file. */
  files?: { name: string; data: Buffer }[];
}>;
export { exportTo as export };

export function importFile(
  name: string,
  content: Content,
  options?: { title?: string; useSource?: boolean; themes?: Files },
): Answer<{
  draft: Buffer;
  guesses: Record<string, unknown>[];
  dropped: string[];
  source: "none" | "match" | "differs" | "unreadable";
  notes: string[];
  files: { name: string; data: Buffer }[];
}>;

export function verify(
  sealed: Uint8Array,
  options?: {
    finalPdf?: Uint8Array;
    trusted?: Content;
    keys?: Content;
    newer?: Files;
    expectAuthor?: string;
    requireProfile?: string;
    roots?: { timestamp?: Uint8Array[]; "e-meterai"?: Uint8Array[]; certified?: Uint8Array[] };
    now?: number;
  },
): Answer<Record<string, unknown>>;
