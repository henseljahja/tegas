# Host the signing page for your company

You put the signing page on your own host and tell it which login your people use. It takes 10 to 15 minutes, without the first build and the waiting for DNS.

**Signatures are previews. Do not use them for real sign-offs.**

Install Tegas first: see [Install](../../README.md#install).

You also need a web host that serves HTTPS and can send headers, and the right to register an app at your login provider. The examples use `client.example` as your company and `sign.client.example` as the page.

## 1. Build the files

Build the page in your clone of Tegas. [Web pages](../../web/README.md#build) lists what you need. Run this in the folder of your clone:

```sh skip
cd web
npm ci
npm run wasm
npm run build
npm run --silent hashes > hashes.txt
cd ..
```

The page is the folder `web/dist/app/`. Keep `web/hashes.txt` to compare your host's copy later.

## 2. Pick a host name

Give the page its own host name, with nothing else on it, such as `https://sign.client.example/`. [Host it](../../web/README.md#host-it) says why.

## 3. Register a login

At your provider, register an app used only for Tegas signing. Set the redirect address to the exact address that people open, such as `https://sign.client.example/`. Note the issuer address and the client ID. You need no client secret.

[Host it](../../web/README.md#host-it) says which login flow Google, Microsoft Entra and other providers need. For people who also sign with the command, add the redirect address of [Sign](../../README.md#sign).

## 4. Write `tegas-settings.json`

The file lies beside `index.html`. Name your domain in `company-domains` and leave `registrations` empty. The page then takes your login from your company file (step 5), the same file that others use. Start in the folder of your clone and change the domain to yours:

```sh
mkdir my-page
cd my-page
cat > tegas-settings.json <<'END'
{
  "registrations": [],
  "company-domains": ["client.example"]
}
END
python3 -m json.tool tegas-settings.json > /dev/null && echo "The JSON is well formed."
```

```text
The JSON is well formed.
```

Put the file into the built page. A new `npm run build` replaces it with an empty one, so copy it again after each build.

```sh skip
cp tegas-settings.json ../web/dist/app/
```

Do not also list your own domain under `registrations`: the page reads the registrations first and then refuses your company file (S6004).

People with an email at another domain can sign on your page only if it trusts a login for that domain too. Add the domain to `company-domains` if it has a company file that your page may read, else add a [registration](../../web/README.md#host-it). Either way, the app at their provider must allow your page as a redirect address.

## 5. Publish the company file

The company file holds your login. Your page reads it, and others find it by your domain. It is served at `https://client.example/.well-known/tegas-company.json`. [Company file](../../spec/SEAL.md#72-the-company-file) defines it. Change the domain, the issuer and the client ID to yours. `kind` is `google`, `entra` or `oidc`. `entra` also needs the `tenant`, and its `user-id-claim` is `oid`.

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

Upload the file. The server must send it over HTTPS, without a redirect, and with `Access-Control-Allow-Origin: https://sign.client.example`. To let the signing pages of other companies read it too, send `*` there.

## 6. Upload the page and set the headers

Copy everything in `web/dist/app/` of your clone to the host. Then set up the server as [Host it](../../web/README.md#host-it) says:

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

Fetch your company file as a signer would.

If you did [Sign a contract](contract-signatures.md) with the same domain, your trusted list already has an entry for it, and the command is refused (S6004). Then remove that entry first with `tegas trust remove client.example`, or keep it and try with a list in another folder: `TEGAS_HOME="$PWD/other-list" tegas trust add client.example`.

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
4. Do one test round with a made-up document: [sign a contract](contract-signatures.md#the-same-in-the-web-pages), with addresses at your own domain for the author and both signers. Only this shows that the login works.

If you change the company file later, browsers that saw the old one refuse it (S6004) until the user removes your domain on the home page and loads the page again.

## What was not tested

No real Google, Microsoft or other registration has been tried with Tegas. The login is tested only against a test provider. Test your own provider with step 7 before you rely on it.
