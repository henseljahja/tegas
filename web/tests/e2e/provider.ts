/** A fake OpenID provider over HTTPS on this computer. It logs in whoever the
 * `login_hint` names. Only for tests. */
import { execFileSync } from "node:child_process";
import { createHash, generateKeyPairSync, randomBytes, sign } from "node:crypto";
import { readFileSync } from "node:fs";
import { createServer, type Server } from "node:https";
import type { AddressInfo } from "node:net";
import { join } from "node:path";

export const APP = "tegas-test-app";

const b64 = (data: string | Buffer) => Buffer.from(data).toString("base64url");

export interface Provider {
  issuer: string;
  /** The certificate, for the command. */
  ca: string;
  token(issuer: string, email: string, nonce: string): string;
  discovery(issuer: string): string;
  keys: string;
  stop(): Promise<void>;
}

export async function startProvider(folder: string): Promise<Provider> {
  const ca = join(folder, "cert.pem");
  execFileSync("openssl", [
    "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1", "-nodes",
    "-keyout", join(folder, "key.pem"), "-out", ca, "-days", "2", "-subj", "/CN=localhost",
    "-addext", "subjectAltName=DNS:localhost", "-addext", "basicConstraints=critical,CA:FALSE",
  ], { stdio: "pipe" });
  const pair = generateKeyPairSync("ec", { namedCurve: "P-256" });
  const jwk = pair.publicKey.export({ format: "jwk" });
  const keys = JSON.stringify({ keys: [{ ...jwk, kid: "test-1", use: "sig", alg: "ES256" }] });
  const grants = new Map<string, { token: string; challenge: string; redirect: string }>();
  let issuer = "";

  const token = (from: string, email: string, nonce: string) => {
    const iat = Math.floor(Date.now() / 1000);
    const claims = {
      iss: from, aud: APP, nonce, sub: email, email, email_verified: true,
      ...(from === "https://accounts.google.com" ? { hd: email.split("@")[1] } : {}),
      iat, exp: iat + 3600,
    };
    const signed = `${b64(JSON.stringify({ alg: "ES256", kid: "test-1" }))}.${b64(JSON.stringify(claims))}`;
    const signature = sign("sha256", Buffer.from(signed), { key: pair.privateKey, dsaEncoding: "ieee-p1363" });
    return `${signed}.${b64(signature)}`;
  };
  const discovery = (from: string) =>
    JSON.stringify({
      issuer: from,
      authorization_endpoint: `${from}/auth`,
      token_endpoint: `${from}/token`,
      jwks_uri: `${from}/keys`,
    });

  const server: Server = createServer(
    { key: readFileSync(join(folder, "key.pem")), cert: readFileSync(ca) },
    (request, response) => {
      const url = new URL(request.url ?? "/", issuer);
      let body = "";
      request.on("data", (chunk) => (body += chunk));
      request.on("end", () => {
        const answer = (status: number, text: string, headers: Record<string, string> = {}) => {
          response.writeHead(status, {
            "content-type": "application/json",
            "access-control-allow-origin": "*",
            ...headers,
          });
          response.end(text);
        };
        if (url.pathname === "/.well-known/openid-configuration") return answer(200, discovery(issuer));
        if (url.pathname === "/keys") return answer(200, keys);
        if (url.pathname === "/auth") {
          const ask = url.searchParams;
          const redirect = ask.get("redirect_uri")!;
          const code = randomBytes(16).toString("hex");
          grants.set(code, {
            token: token(issuer, ask.get("login_hint")!, ask.get("nonce")!),
            challenge: ask.get("code_challenge")!,
            redirect,
          });
          const back = new URL(redirect);
          back.searchParams.set("code", code);
          back.searchParams.set("state", ask.get("state")!);
          return answer(302, "", { location: back.href });
        }
        if (url.pathname === "/token" && request.method === "POST") {
          const form = new URLSearchParams(body);
          const grant = grants.get(form.get("code")!);
          grants.delete(form.get("code")!);
          const proof = createHash("sha256").update(form.get("code_verifier") ?? "").digest("base64url");
          if (grant && grant.challenge === proof && grant.redirect === form.get("redirect_uri") && form.get("client_id") === APP) {
            return answer(200, JSON.stringify({ id_token: grant.token }));
          }
          return answer(400, '{"error":"invalid_grant"}');
        }
        answer(404, "{}");
      });
    },
  );
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  issuer = `https://localhost:${(server.address() as AddressInfo).port}`;
  return {
    issuer,
    ca,
    token,
    discovery,
    keys,
    stop: () => new Promise<void>((done) => server.close(() => done())),
  };
}
