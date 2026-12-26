# Host the signing page for your company

You put the signing page on your own host and tell it which login your people use. It takes 10 to 15 minutes, without the first build and the waiting for DNS.

**Signatures are previews. Do not use them for real sign-offs.**

Install Tegas first: see [Install](../../README.md#install).

You also need a web host that serves HTTPS and can send headers, and the right to register an app at your login provider. The examples use `client.example` as your company and `sign.client.example` as the page.

## 1. Build the files

Build the page in your clone of Tegas. [Web pages](../../web/README.md#build) lists what you need.

```sh skip
cd web
npm ci
npm run wasm
npm run build
npm run hashes > hashes.txt
```

The page is the folder `web/dist/app/`. Keep `hashes.txt` to compare your host's copy later.

## 2. Pick a host name

Give the page its own host name, with nothing else on it, such as `https://sign.client.example/`. [Host it](../../web/README.md#host-it) says why.

## 3. Register a login

At your provider, register an app used only for Tegas signing. Set the redirect address to the exact address that people open, such as `https://sign.client.example/`. Note the issuer address and the client ID. You need no client secret.

[Host it](../../web/README.md#host-it) says which login flow Google, Microsoft Entra and other providers need. For people who also sign with the command, add the redirect address of [Sign](../../README.md#sign).

## 4. Write `tegas-settings.json`

The file lies beside `index.html`. This writes it for one registration. Change the issuer, the client ID and the domain to yours, then put the file into `web/dist/app/`.

```sh
mkdir my-page
cd my-page
cat > tegas-settings.json <<'END'
{
  "registrations": [
    {"kind": "oidc", "issuer": "https://login.client.example", "client-id": "tegas-signing", "domain": "client.example"}
  ],
  "company-domains": ["client.example"]
}
END
python3 -m json.tool tegas-settings.json > /dev/null && echo "The JSON is well formed."
```

```text
The JSON is well formed.
```

`kind` is `google`, `entra` or `oidc`. `entra` also needs `tenant`.

## 5. Publish the company file

The company file lets others find your login by your domain. It is served at `https://client.example/.well-known/tegas-company.json`. [Company file](../../spec/SEAL.md#72-the-company-file) defines it.

```sh
cat > tegas-company.json <<'END'
{
  "company-file-version": 1,
  "domain": "client.example",
  "name": "Client",
  "providers": [
    {"kind": "oidc", "issuer": "https://login.client.example", "tenant": null, "client-ids": ["tegas-signing"], "user-id-claim": "sub"}
  ],
  "signing-page": "https://sign.client.example/"
}
END
tegas trust import tegas-company.json --domain client.example
```

The command reads the file and adds nothing yet. It ends with status 1:

```text
Fingerprint of this file: 57fa145c6582fd730bc492e6bd06299d1a1fa493274d0b9355fc7945c70c6159
Nothing was added. Ask client.example for its fingerprint by phone or in person, then run this again with --fingerprint.
```

So the file is well formed. A mistake gives a message with a code, such as S6002 for another domain. Your fingerprint differs from this one when your file differs.

Upload the file. The server must send it over HTTPS, without a redirect, and with `Access-Control-Allow-Origin: https://sign.client.example`.

## 6. Upload the page and set the headers

Copy everything in `web/dist/app/` to the host. Then set up the server as [Host it](../../web/README.md#host-it) says:

- send the three headers that it lists,
- serve `.mjs` as JavaScript,
- send the `.wasm.gzip` files as they are, without `Content-Encoding: gzip`.

On Cloudflare, see [Cloudflare](../../web/README.md#cloudflare).

## 7. Check that it works

Look at the headers:

```sh skip
curl -sI https://sign.client.example/ | grep -i -E 'frame-ancestors|nosniff|no-referrer'
```

Expected:

```text
Content-Security-Policy: frame-ancestors 'none'
X-Content-Type-Options: nosniff
Referrer-Policy: no-referrer
```

Fetch your company file as a signer would:

```sh skip
tegas trust add client.example
```

Expected:

```text
Added to your trusted list.
```

Then open `https://sign.client.example/`:

1. The page lists your company under **Logins that this browser trusts**.
2. It does not say "No login registration is set up on this page."
3. No message says that the settings or the company file could not be used.
4. Do one test round with a made-up document: [sign a contract](contract-signatures.md#the-same-in-the-web-pages). Only this shows that the login works.

If you change the company file later, browsers that saw the old one refuse it (S6004) until the user removes your domain on the home page and loads the page again.

## What was not tested

No real Google, Microsoft or other registration has been tried with Tegas. The login is tested only against a test provider. Test your own provider with step 7 before you rely on it.
