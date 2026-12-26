# Tegas in the browser

One static web app with two pages, and no server of ours.

- `index.html`, the signing page: open a `.tegasx` file, read it (as pages or as text), sign or reject, merge copies, see who is missing, verify, seal and finalize.
- `editor.html`, the editor: write `.tegas` text with live checks, apply safe fixes, preview it, and export one block or the whole document.

**Signatures are previews. Do not use them for real sign-offs.**

## Build

Needs Rust (with the `wasm32-unknown-unknown` target) and Node 24.

```sh
cd web
npm ci
npm run wasm    # builds src/wasm; installs wasm-bindgen into web/.tools once
npm run build   # makes dist/app/ (the two pages) and dist/ (the web site around them); needs Rust and Python 3
npm run hashes  # prints the SHA-256 of every file of dist/app
```

The two WebAssembly modules are shipped gzip-compressed, as `.wasm.gzip` files, so that each stays under the 25 MiB that some hosts allow for one file. The page unpacks them with `DecompressionStream`. A browser without it gets a message that asks for a newer version.

## The web site

`scripts/build-site.mjs` writes it to `dist/` from the Markdown of the repository, the two home pages in `site/` and the samples (one picture of a page for each profile). A missing page, heading or link stops the build. After a change of `site/home.en.md` or of "Not proven yet" in the main README, update `site/home.id.md` and its `source-hash`; `npm test` says what it must be.

## Host it

<https://straventa.github.io/tegas/app/> is a demo, published from `main` after its checks pass. It has no login registration, it shares its host name with any other page of the organization, and GitHub Pages cannot send the headers below. Do not sign there: host your own copy.

Copy `dist/app/` to an HTTPS web host. The rest of `dist/` is the web site of the project and is not needed to sign. Signing needs HTTPS (or `localhost`).

**Give the page its own host name, with nothing else on it**, such as `https://sign.client.example/`. Do not put it under a path of a host that serves other pages, such as `https://user.pages.example/tegas/`. A browser shares its storage between all pages of one host name. Another page there could read a sealed file while its login is open and use the waiting key. It could also add a company or a provider key of its own, and then this page would show a forged login as confirmed.

**No login registration is built in.** As shipped, people can read, check and edit files, but **nobody can sign**, and the page says so. Change `tegas-settings.json` beside the page:

```json
{
  "registrations": [
    {"kind": "oidc", "issuer": "https://login.vendor.example", "client-id": "tegas-signing", "domain": "vendor.example"}
  ],
  "company-domains": ["client.example"]
}
```

- `registrations`: `kind` is `google`, `entra` or `oidc`. `entra` also needs `tenant`. `domain` is the email domain that this login may vouch for (`*` only for Google). Optional: `user-id-claim`.
- `company-domains`: the page fetches `https://DOMAIN/.well-known/tegas-company.json` ([format](../spec/SEAL.md)). That server must send `Access-Control-Allow-Origin` for your page.

A browser keeps what a company file gave the first time. A changed file is refused (S6004) until the user removes that domain on the home page and the page is loaded again.

At the provider, register an app used only for Tegas signing, with the exact address of `index.html` as people open it (such as `https://sign.client.example/`) as redirect address. Google uses the ID token flow. The others use the code flow with PKCE as a public client, so the token address must allow requests from a web page (Entra: register a single-page application).

Send these headers. The first one stops another site from showing the page in a frame. Only a header can say that, not the page itself.

```text
Content-Security-Policy: frame-ancestors 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
```

`.mjs` must be served as JavaScript. Serve the `.wasm.gzip` files as they are, with any content type: do **not** send `Content-Encoding: gzip` for them, or the browser unpacks them first and the page cannot read them. Turn on brotli or gzip for the other files. Each page also carries its own content security policy. It allows no remote script, style or font. It allows connections to any `https:` address, because providers and company files can be anywhere. You may narrow `connect-src` to yours.

Signers must trust whoever hosts the page. Published hashes help the host check its copy. They do not protect a signer from a host that changes the page.

## Cloudflare

`public/_headers` is copied to `dist/app/` and sends the headers above, HSTS and long caching of `assets/`. Only Cloudflare reads it. [`deploy/cloudflare/wrangler.jsonc`](../deploy/cloudflare/wrangler.jsonc) serves `dist/app/` alone, with no server code, on `sign.straventa.com`; change the name for your own host. No workflow deploys it. A person who holds the account builds as above and then runs:

```sh
cd deploy/cloudflare
npx wrangler@4.177.0 deploy
```

This needs Node 22.19 or newer. The version of wrangler is fixed; what it installs for itself is not locked.

Afterwards compare the served files with `npm run hashes`. Check that no setting of the zone rewrites pages or adds scripts.

## What leaves the device

Only these requests: `tegas-settings.json` from your host, company files, the discovery document and keys of providers in the trusted list, and the login itself (with the token request). No file is uploaded. No analytics.

The browser keeps the language, theme, added company domains, the entries from company files and provider keys. During a login it also keeps the file and a signing key that cannot be read out. Both are deleted when the login comes back. A login that never comes back is deleted on a later visit, after one hour.

## Test

```sh
npm test                                   # unit tests
npx playwright install chromium firefox webkit   # once
npm run e2e                                # builds, then browser tests, phone and desktop
```

`hostile.spec.ts` holds the broken files, wrong people and forged logins. `sweep.spec.ts` runs each conformance case and each sample through the built pages, in Chromium only.

The templates of the editor that name files come with made-up ones from `src/examples/`.

The browser tests run on the production build, served with the headers above, and the tests of the web site on `dist/` as GitHub Pages serves it. They save pictures in the light and the dark scheme to `screenshots/`. They use a fake provider on this computer and build the `tegas` command (needs `openssl`).

## Not proven

- No real Google, Microsoft or other registration has been tried.
- No real phone and no screen reader have been tried. The phone tests are Chromium and WebKit at 360 px.
- Firefox is tested at desktop size only, with the build that Playwright ships, not with a released Firefox.
- No outside security or accessibility review.
- Messages of the checker and of export are in English only. Results of status, verify and signing are also in Indonesian, chosen by their code. The English message follows, because it names the details. An error without a code stays in English.
- The page compares no other copy for a newer version. Use `tegas verify --newer`.
- The page takes no root certificates, so it never confirms a time stamp or a certified signature.
- The Indonesian texts have not been reviewed by a second person.
- A key that a provider has dropped before this browser first saw it cannot be used here. Verify with the command and a key list instead.
- Own profiles and themes work only in the command.
