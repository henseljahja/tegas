/** The answer of a login provider in the address of the page. */
export interface LoginAnswer {
  state: string;
  code: string | null;
  idToken: string | null;
  error: string | null;
}

/** `search` is the part from `?`, `hash` the part from `#`. */
export function loginAnswer(search: string, hash: string): LoginAnswer | null {
  for (const part of [hash.slice(1), search.slice(1)]) {
    const values = new URLSearchParams(part);
    const state = values.get("state");
    if (state === null) continue;
    return {
      state,
      code: values.get("code"),
      idToken: values.get("id_token"),
      // Only a short, plain code is shown.
      error: values.get("error")?.replace(/[^A-Za-z0-9_]/g, "").slice(0, 60) ?? null,
    };
  }
  return null;
}
