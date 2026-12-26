# Sealed files and signatures, version 1 preview

This page says how a Tegas document is sealed, signed, merged, finalized and verified. It is written so that a stranger can build a verifier from this page and [`SPEC.md`](SPEC.md) alone. Test files are in [`../conformance/seal`](../conformance/seal).

**Every signature made under this page is a preview.** The version text is `1-preview`, and it is inside the signed bytes. Do not use these files for real sign-offs. No lawyer, outside security reviewer or independent verifier has checked this yet. These are uncertified signatures. Nothing here says that a signature is legally valid.

The container is a zip file ending in `.tegasx`. Whether it stays a zip is open, see [decision 0002](../docs/decisions/0002-container.md).

"Sealed" and "signed" are never something a document says about itself. They are worked out from valid signatures.

## 1. Words and notation

| Word | Meaning |
|---|---|
| statement | The file `statement.json`. It names every other file by its hash. Everyone signs the same statement |
| record | The small JSON text that one signature covers |
| login | An OpenID Connect ID token, and what ties it to one signature |
| provider | An OpenID Connect provider, named by its exact issuer address |
| registration | The client ID of one app at one provider |
| entry | One line of the trusted list: which registrations count, and for which email domains |
| engine | The part of Tegas that makes PDFs. Its version is `int "." int "." int`, each below 4294967296 |

- **SHA-256** values are written as 64 lower-case hex digits.
- **base64** is RFC 4648 section 4 with padding. **base64url** is section 5 without padding. In both, unused bits are zero, and there are no spaces or line breaks. Other spellings are refused.
- **Times** are whole seconds in UTC, written `2026-12-24T10:00:00Z`. In tokens they are Unix seconds.
- **Clock margin** is 600 seconds. **Key margin** is 86400 seconds.
- `int`, `slug`, `text` and `email` are defined in SPEC sections 3 and 7.
- **Safe text** is not empty, is in NFC (of Unicode 16.0, as in SPEC section 3; a program with older tables may differ for newer characters, and says so), has no space at its start or end, and has no character from the hidden list of SPEC section 3. A tab and a line feed are not allowed either.

### 1.1 Strict JSON

Every JSON file on this page is UTF-8 without a byte order mark. No member is repeated, unknown or missing. A member that may be empty is written as `null`. There are no numbers except integers from 0 to 9007199254740991, without sign, exponent or leading zero.

`statement.json`, the record and the signature files also have only **one spelling**: the members in the order shown here, no spaces or line breaks between them, no text after the closing brace, and in strings only these escapes: `\"`, `\\`, `\n`, `\r`, `\t` and `\u00xx` in lower case for the other characters below U+0020. `/` and characters above U+007F are not escaped. In JavaScript `JSON.stringify` gives this form for the text allowed here. In Python it is `json.dumps(x, separators=(",", ":"), ensure_ascii=False)`. A verifier writes the value again and compares the bytes. The examples below have line breaks only to be readable.

The other files (company file, trusted list, key list) may have spaces and any member order.

Documents from providers (tokens, discovery documents and key sets) are not ours. Unknown members are ignored there, but a repeated member is still an error.

## 2. The container

A `.tegasx` file is a zip file with a closed shape:

| Order | Name | Holds |
|---|---|---|
| 1 | `statement.json` | what everyone signs |
| 2 | `document.tegas` | the source |
| 3 | `document.pdf` | the exact PDF that signers read |
| 4 | `profile/NAME@VERSION.json` | the profile, exactly one |
| 5 | `theme/NAME@VERSION.json` | the theme, exactly one |
| 6 | `attachments/PATH` | attached files, sorted by the bytes of the name. `PATH` has the grammar of the type `evidence` (SPEC 7.6) |
| 7 | `signatures/HASH.json` | signatures, sorted. `HASH` is the SHA-256 of the file's own bytes |

### 2.1 Exact zip bytes

Files are stored, not compressed. So no file can grow when it is opened, and any program can write the same bytes. All numbers are little-endian.

The file is: for each entry a local header, its name and its bytes. Then one central header with the name for each entry, in the same order. Then the end record. There is nothing before, between or after them.

| Local header | Bytes | Value |
|---|---|---|
| signature | 4 | `50 4b 03 04` |
| version needed | 2 | 20 |
| flags | 2 | 0 |
| method | 2 | 0 (stored) |
| time, date | 2 + 2 | 0, 33 (1980-01-01) |
| CRC-32 | 4 | of the bytes |
| compressed size, size | 4 + 4 | both the number of bytes |
| name length, extra length | 2 + 2 | length, 0 |

| Central header | Bytes | Value |
|---|---|---|
| signature | 4 | `50 4b 01 02` |
| version made by, version needed | 2 + 2 | 20, 20 |
| flags, method, time, date, CRC-32, sizes, name length, extra length | 24 | as in the local header |
| comment length, disk, internal attributes | 2 + 2 + 2 | 0 |
| external attributes | 4 | 0 |
| offset of the local header | 4 | offset |

| End record | Bytes | Value |
|---|---|---|
| signature | 4 | `50 4b 05 06` |
| this disk, disk of the directory | 2 + 2 | 0 |
| entries on this disk, entries | 2 + 2 | both the number of entries |
| size and offset of the directory | 4 + 4 | exact |
| comment length | 2 | 0 |

Because of this shape a file cannot hold links, folders, encrypted entries, comments, extra fields, data descriptors or zip64 parts.

### 2.2 Reading it

Read the end record from the last 22 bytes. Then read the central directory, and check each local header against it. Refuse:

- a file that does not start with a local header or does not end with an end record, anything cut off, or a signature that is not there (S1002)
- any other value in a field, or headers that disagree (S1003)
- bytes that belong to nothing (S1004)
- a name that is not in the table above. That covers `..`, absolute paths, backslashes, folders and every unknown file (S1005)
- two names that are equal, also when they differ only in ASCII case (S1006)
- another order (S1007), a wrong CRC-32 (S1008), or a missing file from rows 1 to 5 (S1009)
- anything over a limit of section 14 (S1001). Check the sizes before reading the bytes

A signature file whose name has the right shape but does not match its bytes is not a reason to stop. It is a broken signature (S4002).

If a file breaks several of these, any of the fitting codes is right. After a code from S1001 to S1009 nothing else is checked. The same holds for S2001 to S2004.

## 3. The statement

```json
{
  "statement-version": "1-preview",
  "algorithms": {"hash": "SHA-256", "signature": "Ed25519", "envelope": "DSSEv1", "tokens": ["RS256", "ES256"]},
  "files": [
    {"name": "document.tegas", "size": 1234, "sha256": "..."},
    {"name": "document.pdf", "size": 45678, "sha256": "..."},
    {"name": "profile/uat@1.0.json", "size": 2345, "sha256": "..."},
    {"name": "theme/straventa@1.0.json", "size": 3456, "sha256": "..."},
    {"name": "attachments/uat-01.png", "size": 5678, "sha256": "..."}
  ],
  "profile": "uat@1.0",
  "theme": "straventa@1.0",
  "title": "Payment page UAT",
  "document-version": 1,
  "previous": null,
  "author": {"email": "hana@vendor.example", "provider": "https://accounts.google.com", "user-id": null, "name": "Hana"},
  "signers": [
    {"email": "budi@client.example", "provider": "https://login.client.example", "user-id": null, "name": "Budi"}
  ],
  "engine": "0.1.0"
}
```

| Member | Rule |
|---|---|
| `statement-version` | `1-preview`. Any other text is S2002, and nothing else is read |
| `algorithms` | Exactly the value above. The version fixes it. It is written out so that a reader can see it. Another value is S2002 |
| `files` | Every file except `statement.json` and those in `signatures/`, in the order of the container, each once. A name that rows 2 to 6 of section 2 do not allow is S2003. So is another order or a name twice |
| `profile`, `theme` | The names in the file names of rows 4 and 5. `profile` is the one in the front matter. `theme` is the one in the front matter, or `straventa@1.0` if there is none |
| `title` | The `title` of the front matter, exactly |
| `document-version` | An integer from 1 |
| `previous` | The SHA-256 of the statement of the version before, or `null`. It is `null` exactly when `document-version` is 1 |
| `author`, `signers` | People, see below. 1 to 100 signers |
| `engine` | The engine version that made `document.pdf` |

Unless a table says so, texts in the statement are compared exactly.

A person has four members:

| Member | Rule |
|---|---|
| `email` | type `email`, at most 254 characters |
| `provider` | The exact issuer address. It starts with `https://`, has a host in lower case, at most 200 characters, and no `?`, `#`, `@`, space or backslash |
| `user-id` | `null`, or the permanent user ID at that provider: 1 to 200 characters from U+0021 to U+007E |
| `name` | Safe text, at most 200 characters. No login proves it. Always show it as "name entered by the author" |

No two signers have the same email, and no two have the same `provider` and `user-id` (S2004). **Emails are compared without looking at the case of ASCII letters**, here and everywhere on this page. The author may also be a signer. Then that person signs twice, once in each role.

Which code, the first that fits:

1. `statement-version` is a text, and it is not `1-preview` or `algorithms` is there with another value: S2002.
2. Wrong JSON, a member that is missing, unknown or repeated, a value of the wrong JSON type (such as `"document-version": true`), or another spelling: S2001.
3. A value of the right type that breaks a rule: S2003.
4. S2004.

Nothing else is checked after any of these.

S2005 is given once if `profile` or `theme` is not the name in the file name of row 4 or 5, and once if `title`, `profile` or `theme` differ from the document. Both can be there. The other checks go on, with the profile and the theme that the file holds.

The hash covers the exact bytes of each file. A file that is not in `files` is S1010. A file that is listed but not there, or has another size or hash, is S1011.

There is no signing order. Each person signs alone, so nothing could prove one.

## 4. The signature

### 4.1 The record

```json
{"record-version": "1-preview", "statement": "<SHA-256 of statement.json>", "role": "signer", "decision": "sign", "reason": null}
```

- `role` is `author` or `signer`. `decision` is `sign` or `reject`.
- `reason` is `null` for `sign`. For `reject` it is the full reason: safe text of at most 2000 characters, where line feeds are allowed inside.
- An author cannot reject.

Any other record is S4003. A record for another statement is S4004.

### 4.2 DSSE bytes

The record is signed with the [DSSE](https://github.com/secure-systems-lab/dsse) envelope, version 1:

```text
type    = "application/vnd.tegas.signature.v1-preview+json"
body    = the bytes of the record
PAE     = "DSSEv1" SP len(type) SP type SP len(body) SP body
sig     = Ed25519(throwaway key, PAE)
```

`len` is the number of bytes in decimal. `SP` is one space. Ed25519 is RFC 8032 without a context. A verifier must refuse a public key of small order, a signature whose `R` is of small order, and an `S` that is not in its lowest form.

### 4.3 The signature file

```json
{
  "envelope": {
    "payloadType": "application/vnd.tegas.signature.v1-preview+json",
    "payload": "<base64 of the record>",
    "signatures": [{"sig": "<base64 of 64 bytes>"}]
  },
  "login": {
    "public-key": "<base64 of 32 bytes>",
    "salt": "<base64 of 32 bytes>",
    "token": "<the ID token as the provider sent it>"
  },
  "timestamp": null
}
```

There is exactly one signature in the envelope, and no `keyid`. `timestamp` is `null` or the base64 of an RFC 3161 token (section 9) of at most 65536 bytes. Wrong JSON, sizes or base64 is S4001.

### 4.4 The login nonce

The nonce ties the login to this key and this record. `len8(x)` is the number of bytes of `x` as 8 bytes, big-endian.

```text
frame(label, a, b, ...) = len8(label) label len8(a) a len8(b) b ...
nonce = base64url(SHA-256(frame("tegas-login-v1-preview", public key, salt, record)))
```

- `public key` is the 32 bytes of the throwaway Ed25519 key. `salt` is 32 random bytes, new for each signature. `record` is the bytes of the record.
- The nonce has 43 characters. The token's `nonce` must be equal to it (S4006).
- The label keeps this hash apart from every other use of SHA-256 on this page. The lengths make sure that no two different inputs give the same bytes.

Worked examples are in `conformance/seal/parts.json`.

### 4.5 Broken signature files

A signature file with S4001 to S4008, S5001 or S5002 is **broken**: it is reported and never counted, and the others are still checked. A file with a broken signature never gives exit code 0.

A signature that is not broken, but whose login is not confirmed (S5003 to S5016), is **unconfirmed**. The checks above need no secret of the person or the provider: anyone can make a key, a nonce and a token that names somebody else, with junk as the provider's signature. So an unconfirmed signature is only a claim. `verify` reports it and never counts it. Broken and unconfirmed are not the same: an unconfirmed one can become confirmed with another trusted list or a newer key list.

## 5. Signing

The program that signs does this, in this order:

1. Read the file and check it as `verify` does. Refuse if the content changed, the structure is wrong, the PDF does not match, the profile rules fail, or a signature is broken. A signer is also refused if the author has not signed (S4010). Missing and unconfirmed signatures do not block. If the author's login is not confirmed, or the PDF could not be compared, warn first. Warn of each attachment that the document does not name (S4015): the signature covers it, and a person who reads only the PDF may not know of it. Show the names of all attachments before the person decides.
2. Refuse if this person already made a decision in this role with a confirmed login (S4014). An unconfirmed signature in their name does not stop them.
3. Let the person read `document.pdf` and choose to sign or to reject.
4. Take 32 random bytes for each of: the throwaway key, the salt, `state`, and the PKCE code verifier. Build the record and the nonce. The throwaway key may instead be made and held by the platform, so that no program can read it, such as a non-extractable WebCrypto Ed25519 key.
5. Send the person to the provider (section 5.1).
6. Check the token as in section 6, and also that the present time is not later than `exp` plus the clock margin, and that `iat` is not earlier than the start of the login minus the clock margin (S5012). A token that is not confirmed is not used.
7. Sign, delete the throwaway key, and write the signature file.

Sealing is the same, with the role `author`, as the first signature in the file. `seal` makes the PDF itself from the source. It never takes a PDF from outside.

The PDF depends only on the source, the profile, the theme and the attachments, never on the time. If the engine needs a date, for the sealed PDF or the signature page, it is 1980-01-01T00:00:00Z. If it needs a name for the document, that is the SHA-256 of the source, in hex.

A document can be sealed only if it is in its standard form: no error, and no warning from T1002 to T1201 (S3001).

### 5.1 The login request

| Parameter | Google | All others |
|---|---|---|
| `response_type` | `id_token` | `code` |
| `scope` | `openid email` | `openid email`. For Entra `openid email profile`, because Entra leaves out `oid` without `profile` |
| `nonce` | section 4.4 | section 4.4 |
| `state` | base64url of 32 random bytes | same |
| `login_hint` | the email in the statement | same |
| `prompt` | `select_account` | Entra `select_account`, others `login` |
| `code_challenge`, `code_challenge_method` | not used | base64url of the SHA-256 of the verifier, `S256` |
| `client_id`, `redirect_uri` | from the entry and the app | same |

Google's ID-token login is a full-page redirect. The answer comes back behind `#` in the address. Google's code flow needs a client secret, and a web page cannot hide one. The others use the code flow with PKCE as a public client, without a secret. The program must compare `state` in the answer with its own.

The endpoints come from the discovery document at `ISSUER/.well-known/openid-configuration`, where a `/` at the end of the issuer is not doubled. Its `issuer` must be exactly the issuer, and its addresses must start with `https://` (S6008).

The registration must be used for Tegas signing and nothing else. The token travels inside the sealed file, so a copied token must open nothing.

## 6. Checking a login

A login is **confirmed** only if every step passes. The first step that fails gives the code. There is no "maybe": a login that cannot be checked is not confirmed.

1. **Shape.** The token has three parts in base64url. The first two are JSON objects. At most 16384 characters (S5001).
2. **Algorithm.** `alg` is `RS256` or `ES256`. `none`, `HS256` and every other name are refused. A header with `crit` is refused. If there is a `typ`, it is `JWT` in any case. Keys or addresses in the header (`jwk`, `jku`, `x5c`, `x5u`) are never used (S5002).
3. **Person.** Find the person in the statement for the role in the record: `iss` equals the person's `provider`, and `email` equals the person's email. If the token has no email, `sub` or `oid` equals the person's `user-id`. A token has an email if the member `email` is there, whatever its value: one that is not a text, such as `null`, names nobody. No such person is S4007. Google may write its issuer without `https://`. For Google only, both spellings are the same.
4. **Nonce** (S4006). Steps 1 to 4 need no trusted list, so `merge` and `status` can do them.
5. **Entry.** Look in the trusted list of the person who verifies, never in the sealed file:
   - an entry with this issuer, else S5003
   - which covers the domain of the person's email, else S5005
   - and holds the registration, else S5006. `aud` is a text, or a list with one text. If there is an `azp`, it must be a registration of the entry too.
6. **Key.** Find the key by issuer and `kid` in the verifier's own key list (section 8), else S5007. A record from a company counts only for addresses at the domain of that company, and never for Google. For others it is as if it were not there. The key's type must fit `alg`: an RSA key for RS256, a P-256 key for ES256 (S5009). Then check the token's signature (S5010). An ES256 signature is the 64 bytes of `r` and `s`.
7. **Time.** `iat`, `exp` and, if it is there, `nbf` are whole numbers from 0 to 9007199254740991. `exp` is later than `iat` by at most 86400 seconds. `nbf` is at most the clock margin after `iat`. `iat` is at most the clock margin after the present time (S5012). `iat` is inside the time of the key, in one of the records that count (S5011).
   **The signing time is `iat`. A token is judged at that time. It does not matter that `exp` has passed when someone verifies.**
8. **Person again**, by the kind of the entry, below, in this order: the tenant (S5008), the user ID (S5015), an email that is not the one in the statement (S5015), a missing email that must be there (S5016), `email_verified` and `xms_edov` (S5013), and `hd` (S5014).

| | `google` | `entra` | `oidc` (Okta, Keycloak and any other) |
|---|---|---|---|
| Issuer | `https://accounts.google.com` | `https://login.microsoftonline.com/TENANT/v2.0` | any |
| Organisation | `hd`, see below | `tid` equals the entry's `tenant` (S5008) | the issuer itself |
| User ID field | `sub` | `oid` | `sub`, unless the entry names another |
| `email` | must be there (S5016) | may be missing if the statement has a `user-id`. Otherwise step 3 has failed | same as `entra` |
| `email_verified` | must be true (S5013) | Entra does not send it. If it or `xms_edov` is there, it must be true (S5013) | must be true if there is an `email` (S5013) |

- If the statement has a `user-id`, the user ID field must be exactly equal to it (S5015).
- If the token has an `email`, it must be equal to the one in the statement (S5015).
- "True" is the JSON value `true`, or the text `"true"`, which some providers send. For `entra`, `1` and `"1"` are true as well.
- **Google outside Gmail.** For an address at `gmail.com` or `googlemail.com`, Google itself runs the mailbox. For every other address, `hd` must be there and be equal to the domain of the email. Otherwise the message is "email not confirmed by its domain" (S5014). A person with an address in a second domain of the same organisation is refused too, because `hd` holds only the main domain.
- Without a `user-id`, a verifier says for `entra` and `oidc` that the company's admin vouches for the address.
- The tenant `9188040d-6c67-4c5b-b112-36a304b66dad` is for personal Microsoft accounts. It is never allowed. Only the worldwide Microsoft cloud is supported so far.

## 7. The trusted list and company files

### 7.1 The trusted list

It belongs to the person who verifies.

```json
{
  "trusted-list-version": 1,
  "entries": [
    {
      "kind": "oidc",
      "issuer": "https://login.client.example",
      "tenant": null,
      "client-ids": ["tegas-signing"],
      "domains": ["client.example"],
      "user-id-claim": "sub",
      "source": {
        "kind": "company-file",
        "address": "https://client.example/.well-known/tegas-company.json",
        "sha256": "...",
        "added": "2026-12-24T10:00:00Z"
      }
    }
  ]
}
```

| Member | Rule |
|---|---|
| `kind` | `google`, `entra` or `oidc`. Google's issuer is always `google`. Microsoft's host is always `entra` |
| `issuer` | As for `provider` in section 3 |
| `tenant` | For `entra` the tenant ID, a GUID in lower case, equal to the one in the issuer. Else `null` |
| `client-ids` | The accepted registrations: 1 to 20, each 1 to 200 characters from U+0021 to U+007E. In a built-in entry the list may be empty. Then no login is confirmed by it |
| `domains` | The email domains it may vouch for, in lower case. `["*"]` is allowed only for `google`, because `hd` proves the domain of each address |
| `user-id-claim` | `sub` for `google`, `oid` for `entra`, else a name of 1 to 64 characters from letters, digits, `_`, `-`, `.`, `:` and `/` |
| `source` | Where the entry came from. `kind` is `built-in`, `company-file` (fetched), `imported` (company file confirmed by its fingerprint) or `user` (typed in). `verify` prints it |

`address` and `sha256` are `null` for `built-in` and `user`. The version is the number 1, not `true`. An entry with the tenant of personal accounts (section 6) is wrong. Wrong lists are S6005.

The project's list has one entry for Google with `domains` `["*"]`. **It holds no registration yet**, because the owner has not made one. Until then a login with Google is confirmed only through an entry that the user adds.

### 7.2 The company file

```json
{
  "company-file-version": 1,
  "domain": "client.example",
  "name": "Client",
  "providers": [
    {"kind": "oidc", "issuer": "https://login.client.example", "tenant": null, "client-ids": ["tegas-signing"], "user-id-claim": "sub"}
  ],
  "signing-page": "https://sign.client.example/"
}
```

- `domain` is at least two labels in lower case, as the host of an email. `name` is safe text. `providers` has 1 to 10 entries with the rules of 7.1. `signing-page` is `null` or an `https://` address without `#`. At most 65536 bytes. Wrong files are S6001.
- **The address is fixed:** `https://DOMAIN/.well-known/tegas-company.json`. Fetch it over HTTPS with normal certificate checks. Do not follow a redirect. The program compares `domain` with the domain that it asked (S6002).
- **A company file is trusted only for its own domain.** The entries made from it have `domains` = [`domain`]. Subdomains are not covered. A company with a second mail domain puts a file there too.
- Offline, a person may import the file. The program shows its fingerprint, the SHA-256 of its bytes. The person compares it with the company another way and gives it back. A different fingerprint is S6009.
- A program never takes a company file from inside a sealed file.
- **Public mail domains** are refused, also when typed in by the user for a kind other than `google` (S6003): `126.com`, `163.com`, `aol.com`, `fastmail.com`, `gmail.com`, `gmx.com`, `gmx.de`, `gmx.net`, `googlemail.com`, `hey.com`, `hotmail.co.id`, `hotmail.com`, `icloud.com`, `live.com`, `mac.com`, `mail.com`, `mail.ru`, `me.com`, `msn.com`, `outlook.co.id`, `outlook.com`, `pm.me`, `proton.me`, `protonmail.com`, `qq.com`, `rocketmail.com`, `tutanota.com`, `web.de`, `yahoo.co.id`, `yahoo.co.uk`, `yahoo.com`, `yandex.com`, `yandex.ru`, `ymail.com`, `zoho.com`. The list can never be complete.
- **Conflicts** are refused (S6004): the list already has entries for this domain from another file or from the user, or an entry with the same issuer and another `kind`, `tenant` or `user-id-claim`. The same file again changes nothing. To take a new file, the user removes the old entries first.

## 8. Provider keys

Providers change their keys, some every few weeks. To verify a file later, the verifier needs the old key and a reason to trust it. A key inside a sealed file is never used, because a forger could put their own there.

The **key list** belongs to the person who verifies. It is collected over time by a program, by a company, or by the project as a published file.

```json
{
  "key-list-version": 1,
  "keys": [
    {
      "issuer": "https://login.client.example",
      "kid": "k1",
      "alg": "RS256",
      "n": "<base64url>",
      "e": "AQAB",
      "first-seen": "2026-12-01T00:00:00Z",
      "last-seen": "2026-12-24T00:00:00Z",
      "not-seen-at": null,
      "gone-at": null,
      "source": "provider"
    }
  ]
}
```

- An RS256 key has `n` and `e`. An ES256 key has `x` and `y`, 32 bytes each, in place of them. `n` has 2048 to 4096 bits and no zero byte at its start. `e` is 65537. A point must be on the curve.
- `kid` has 1 to 200 characters from U+0021 to U+007E.
- `source` is `provider` (this program fetched it from the provider), `published` (from a list of the project) or `company:DOMAIN` (from the list of the company with that mail domain). `verify` prints it for each login.
- `first-seen` is not after `last-seen`. `not-seen-at`, if not `null`, is before `first-seen`, and `gone-at`, if not `null`, is after `last-seen`. An equal time is not enough.
- The version is the number 1, not `true`.
- For one issuer and `kid` there is at most one record that is not from a company, and at most one from each company. The same record twice is S6006.
- A `kid` stands for one key of an issuer. Two different keys under one `kid` are refused (S6007) in the records that are not from a company, taken together with a new key set, and in the records of any one company.
- A company record never stands against a record that is not from a company, or against the record of another company. Both are kept. To check a login, if there is a record that is not from a company, its key is the key of that `kid`, and a company record with another key is not used. A program says which company records differ, so that the person can remove them. Otherwise any company that the person added first could block the keys of another company's provider.
- Wrong lists are S6006.

**Collecting.** Fetch the key set from the `jwks_uri` of the discovery document over HTTPS, at time *t*. Use only keys with a `kid`, of type RSA, or EC with the curve P-256, that fit the rules above, and whose `use` is `sig` and whose `alg` fits, if they are there. Count the others and say so. The last look at an issuer is the latest time in its keys. A look earlier than that is refused. Records from companies are not looked at and not changed here.

- A new key: `first-seen` and `last-seen` are *t*. `not-seen-at` is the last look, or `null` if there was none.
- A known key: `last-seen` is *t* and `gone-at` is `null`.
- A key of this issuer that is not in the set: `gone-at` is *t*, if it was `null`.

**The time of a key** starts at `not-seen-at`, or has no start if that is `null`. It ends at `gone-at`, or at `last-seen` if that is `null`. The key margin is added on both sides. A signature outside it is S5011. So a list that was not updated for longer than the margin cannot confirm newer signatures. Update it first.

**Joining another list.** The person says where the list comes from. What the list says about itself does not count.

| Origin | Which keys | `source` in the result |
|---|---|---|
| own | all | stays |
| published by the project | all | `published`. A record `company:DOMAIN` stays one |
| a company, by its mail domain | only keys of an issuer for which the trusted list has entries, all of them for this domain alone, and never Google. If the list holds any other key, all of it is refused (S6010) | `company:DOMAIN` |

A company can speak only for itself. Without this rule its list could hold a made-up key for Google or for the provider of another company, and then forge every login there. For the same reason its records stay apart from those of the provider: they never change the times of a key that the program saw itself. The domain rule of section 6 still holds if a second company with the same provider is added later. A person can remove all records of one company.

Records with the same issuer, `kid` and company, or both not from a company, are joined. Take the earliest `first-seen` and the latest `last-seen`. `not-seen-at` is the latest one that is before the new `first-seen`, else `null`. `gone-at` is the earliest one that is after the new `last-seen`, else `null`. `source` stays that of the first list. Two different keys within such a group are S6007, and then nothing is joined.

**What this does not solve.** A list cannot cover keys from before collecting began. And if an old key leaks, someone could make a token with a past date. Only a time stamp (section 9) stops that.

## 9. Time stamp, optional

A time stamp authority can confirm that a signature was there at some time. It is taken right after signing, before the file is shared, because it changes the name of the signature file.

```text
stamped hash = SHA-256(frame("tegas-timestamp-v1-preview", sig, token))
```

`sig` is the 64 signature bytes and `token` the ASCII bytes of the ID token. The request is an RFC 3161 `TimeStampReq` with version 1, SHA-256, `certReq` true, and nothing else. `timestamp` holds the `TimeStampToken` in DER.

- The token is CMS `SignedData` with one signer and `TSTInfo` content. The hash algorithm is SHA-256 and the hash is the stamped hash. The time is from the clock margin before `iat` to 86400 seconds after it. The signed attributes hold the content type, the message digest and `signingCertificateV2` or, only if that is absent, `signingCertificate`, and all fit. The second names the certificate by its SHA-1 hash; RFC 5816 section 2.2.1 allows both, and large authorities still send it. The signature is right. Every value that these rules read is DER, and so are the tag and length of each value that they skip. What is inside the CRLs, the unsigned attributes and the `SET` of digest algorithms is not read and need not be DER. `TSTInfo` has version 1, the hash algorithm of its imprint has no parameters other than NULL, and its time is a `GeneralizedTime`. Nothing follows the token, and nothing follows `TSTInfo` in the content. Nothing of `TSTInfo` behind the time is read. `SignerInfo` has version 1 and names the certificate by its issuer and serial number. The version of `SignedData` is a whole number that is not judged. The values of the CMS have the form of section 12.3, and the certificate of the signer is among those of the token. Otherwise the signature file is broken (S4008).
- The certificate has the extended key usage `timeStamping` alone, marked critical, and leads to a root that **the verifier supplied**, at the time of the stamp. If not, also when the usage is missing, not critical or has more in it, the time stamp is "not confirmed" (S4009, exit code 3). The signature still counts.

A root certificate is one X.509 version 3 certificate in DER that can be read (section 12.3), with a key that section 12.3 allows. Another file, such as PEM text, is refused when it is given (S6011), and never left out without a word. The signature of a root is not checked, so it may be of any algorithm, also RSASSA-PSS. Section 12.3 lists the algorithms for certificates. Revocation is not checked. Verify says so.

## 10. Merge, status and complete

- `merge` takes copies with the same bytes of `statement.json`, and so the same statement hash (S8001). All other files must be unchanged in each copy.
- The result holds every distinct signature file, by its hash. Merging in any order gives the same bytes.
- Broken signature files (section 4.5), and so those of people who are not named, are left out. The program lists each one with its code.
- If the person gives a trusted list and a key list, unconfirmed signatures are left out and listed too. This also works with one copy, to clean a file that holds forged signatures. Look at the list: an old key list also leaves out good signatures. Without the lists they are all kept.
- `status`, and `merge` without the lists, count every signature that is not broken. These are claims. The program must say that logins were not checked and that anyone can make such a signature.

`verify` counts only signatures with a confirmed login. For each signer:

| State | When |
|---|---|
| `signed` | at least one counted signature with `sign`, and none with `reject` |
| `rejected` | at least one with `reject`, and none with `sign` |
| `both` | both kinds. Both are kept |
| `missing` | none |

"N of M signed" counts the state `signed`. A copy is **complete** if the author has signed and every signer has the state `signed`. If one person has several signatures with the same decision, show the one with the earliest `iat`, then the one with the smallest file name.

Any change to the content makes a new version with its own statement, and everyone signs again.

## 11. The final PDF

`finalize` takes a sealed file for which `verify` finds no failure and answers that the PDF matches its source (S7001). Adding the page means reading `document.pdf`, and a program reads only a PDF that it has just made again itself. So a file sealed by another engine version is finalized with that version. It adds a signature page behind the sealed PDF and does not make the signed pages again.

```text
final = document.pdf  marker  added part
marker = LF "%tegas-final 1-preview engine=" ENGINE " attach=" ("no" / "yes") LF
```

- The final PDF starts with the exact bytes of `document.pdf`. The marker is a PDF comment. The added part is a PDF incremental update, made by the engine named in the marker.
- The signature page shows: the title, the statement hash, the engine version, the author and each signer with name ("entered by the author"), email, provider, decision and time ("time in the login token"). It also has the sentences below.
- The page depends only on the sealed file. The engine must give the same bytes for the same input.
- There is no page for a file in which not everybody signed, because the page says "Signed" for each signer.
- These sentences are on the page. They are part of the bytes that `verify` compares, so they are **fixed for each engine version**. Another text needs a new engine version:

```text
Preview signatures. Do not use them for real sign-offs.
PDF readers do not show these signatures. This PDF is a reading copy. The sealed file is the record.
To check it, run: tegas verify final.pdf report.tegasx
```

- The sealed file is not attached. With `attach=yes` it is, with its exact bytes. The final PDF then holds emails, attachments and login tokens.
- The final PDF is a reading copy. The sealed file is the record.

## 12. Verify

### 12.1 What it checks

1. The container and the hashes (sections 2, 3).
2. The document, with the rules of its own `format` number, the profile in the file and the names of the attachments. An error is S3001, and so is a warning from T1002 to T1201. There is no code for "the document rules were not checked". A program that cannot check them sets `profile.rules` to `not-checked` and never exits with 0.
3. The profile and the theme. A program knows the names, versions and hashes of the released ones. They are in [`../profiles/SHA256SUMS`](../profiles/SHA256SUMS) and [`../themes/SHA256SUMS`](../themes/SHA256SUMS), one line for each: the SHA-256 of the file's bytes, two spaces, and `NAME@VERSION.json`.

The first row that fits gives the state.

| Name and version | State |
|---|---|
| any name, with a theme whose `theme-format` is higher than the program knows | `unknown`, S3005, exit code 3 |
| known, and the bytes have the known hash | `released` |
| known, but another hash | `wrong`, S3002 or S3004 |
| a released name, with a version higher than all that are known | `unknown`, S3003 or S3005, exit code 3 |
| a released name, with any other version | `wrong`, S3002 or S3004. It is made up |
| another name | `custom` |

   A theme file has a higher `theme-format` if all of this is true: it has at most 65536 bytes; it is JSON in UTF-8 without a byte order mark, with no member twice and nested at most 64 levels; its root is an object; and its `theme-format` is written with digits only, of any length, and is not `0` or `1`. So a theme with a released name and `theme-format` 2 is `unknown`, not a changed copy.

   A profile that cannot be read is one that breaks a rule of SPEC section 14, such as a member that is missing, wrong or unknown (14.1). It is `wrong` (S3002), unless it is `unknown`. A theme that breaks SPEC section 15 is `wrong`, unless it is `unknown`. For an `unknown` profile the rules are "not checked" if the program cannot read it.
4. The PDF. If the engine version is the program's own, make the PDF again and compare all bytes (S3006). If the engine fails, it is S3009 and the answer is "not checked", because nothing was compared. If step 2 or 3 found that the document, the profile or the theme cannot be used, the PDF is "not checked" (S3007). A higher version is "not checked" (S3007), and the program asks for an update. A lower version that was released is "not checked", and the program names the git tag to build it from (S3007). A lower version that never was released is S3008. A program without an engine says "not checked".

   The released engine versions are: `0.1.1`, `0.2.0`.

   Each earlier engine version has a git tag `engine-VERSION`. The present one gets its tag when the next one is added.
5. Every signature (sections 4, 6, 9), then the count of the confirmed ones (section 10). A time stamp of an unconfirmed signature is not judged further than section 4.5. A missing signer is S4011, a missing author S4010, a rejection S4012, both decisions S4013.
6. What the user asked for: the author's email (S3011), the profile (S3010). `--require-profile` is met only by that name in the state `released`, or `custom` if the name is not a released one.
7. The final PDF, if there is one (12.2).

`iat`, the token's own time, is called "time in the login token", never "signing time proven".

**Newer versions.** The user may supply other sealed files. A file is **linked** if its `previous` is this statement hash, or that of another linked file. So version 3 is linked if version 2 is supplied too. The first rule that fits gives the answer:

1. `supplied`: a linked file has unchanged content, the same author email and provider, and a confirmed author signature. The files between need not be signed, because the hash names them.
2. `not-confirmed`: a file cannot be read, or a linked file does not pass rule 1, or a file that is not linked names the same author and a higher `document-version`.
3. `none-supplied`: all else.

For each file of rule 2 there is a note with its name and the reason, also when the answer is `supplied`. If the sealed file itself cannot be read and others were supplied, the answer is `not-confirmed`. This never changes the exit code. Never say "this is the latest version".

### 12.2 The final PDF

If the sealed file itself cannot be read (S1001 to S1009, S2001 to S2004), nothing is compared with it: the answer is `not-checked`, with no code for the final PDF. A final PDF of more than 209715200 bytes is `does-not-match` (S1001) and is not read further. Else the first rule that fits gives the answer:

1. It does not start with the bytes of `document.pdf`: `does-not-match` (S7002).
2. No right marker follows: `does-not-match` (S7003).
3. The sealed file could not have been finalized: `does-not-match` (S7002). That is so if a signature is broken, if the author or a signer does not have the state `signed` when unconfirmed signatures are counted too, or if there is any failure from S1001 to S3008. Do not make the page then: it would say that people signed who did not.
4. The engine in the marker is not the program's own: as in 12.1 step 4, with S7004 for "not checked" and S3008 for a made-up version.
5. The PDF in the sealed file does not match its source in step 4 of 12.1, for whatever reason: `not-checked` (S7004). Do not make the page: that would read a PDF that anyone can have put there. PDF signatures are still looked for, as in step 4.
6. Make the final PDF again from the sealed file. If the engine fails: `not-checked` (S3009). If it is equal: `matches`, or `not-confirmed` if there is an unconfirmed signature, because the page may name its person. If the given file starts with it and goes on, something was added after finalizing (below). Else `does-not-match` (S7002). The page lists the signatures in the sealed file, so a merge after finalizing also gives S7002. Finalize again.

If something was added, the state is `not-confirmed` and the answer is: "changed after finalizing, final PDF pages not confirmed, rely on the sealed file" (S7005, exit code 3). This stays so even when a stamp is confirmed, because an added part can also change how a page looks, and this version does not check that.

In steps 4 and 5 the end of the finalized part is not known. So PDF signatures are looked for in everything after the marker. With `attach=yes`, the first place that holds the exact bytes of the sealed file is skipped, because an attachment in it may itself be a signed PDF. The engine should compress the sealed file, or embed its exact bytes.

### 12.3 PDF signatures in the added part

A program looks for the name `/ByteRange` in the added bytes. As in every PDF name, each character may also be written as `#` and two hex digits, such as `/Byte#52ange`. The text must be `[0 B C D]` with `<` hex `>` from B to C, and the range must fit in the file. B is not before the end of the marker. The hex, without zero bytes behind the DER value, is a CMS `SignedData` of content type `data`, with no content inside it: the signature is detached.

| Kind | How it is recognised |
|---|---|
| `e-meterai` | `meterai` or `peruri` is in the names of the signing certificate or its issuer, in any case |
| `certified` | `psre`, `root ca indonesia`, `kominfo` or `komdigi` is in the names of one of its certificates |
| `other` | the rest, and everything that cannot be read |

These words are only a guess at what a signature claims to be. They give no trust. They have not been compared with real stamps.

**This search can miss a signature**, for example one inside a compressed part, and anyone can put the word "meterai" in their own certificate, which turns S7006 into S7007. So exit code 3 with S7005 does not mean that the final PDF holds no foreign signature, and `certified` = `no` means only that none was found. Rely on the sealed file.

| State | When |
|---|---|
| `confirmed` | The message digest, the signature and the chain are right, and the chain ends at a root for this kind that **the verifier supplied** |
| `not-confirmed` | It cannot be checked: no root was supplied, another root, or an algorithm or form that this page does not list |
| `broken` | The digest or the signature is wrong, or the signed `contentType` attribute is missing or is not the content type |

- An `e-meterai` that is `confirmed` is allowed. If it is `not-confirmed`, that is S7007 with exit code 3.
- A `certified` signature is allowed only for the released profile `contract@1.0`, and is reported as information. If it is `not-confirmed`, that is S7007.
- Every `broken` one, every `other` one, and `certified` for another profile is S7006 with exit code 1.
- The key usage of the signing certificate, if it has one, allows `digitalSignature` or `nonRepudiation`. Else the signature is at most `not-confirmed`.
- A signed attribute that is there twice, or does not have exactly one value, counts as missing.
- The message digest uses the digest algorithm of `SignerInfo`. The signature uses the key and hash that its `signatureAlgorithm` names: `sha256WithRSAEncryption`, `sha384WithRSAEncryption`, `sha512WithRSAEncryption`, `ecdsa-with-SHA256`, `ecdsa-with-SHA384`, `ecdsa-with-SHA512`, or `rsaEncryption`, which takes the hash of the digest algorithm. The two hashes may differ. An `AlgorithmIdentifier` with parameters other than NULL, as RSASSA-PSS has, makes the signature one that cannot be read. So an RSASSA-PSS signature with its usual parameters is `other`: its state is `not-confirmed`, but it is S7006 with exit code 1, also when the stamp is genuine.
- Algorithms: RSA PKCS #1 v1.5 with 2048 to 4096 bits, the exponent 65537 and SHA-256, SHA-384 or SHA-512, ECDSA P-256 with SHA-256, and ECDSA P-384 with SHA-384 or SHA-512. Any other pair of key and hash is not listed: nothing is checked, so it is `not-confirmed`, not `broken`. An EC key is an uncompressed point; a certificate with a compressed one cannot be used. DER only. Chains of at most 6 certificates, the signing certificate and the root among them. These rules hold for certificates too: a link is checked with the algorithm that the `signatureAlgorithm` of the certificate names, and the key of the issuer must be of its kind. So a link signed with SHA-1 or MD5, one that names only `rsaEncryption`, and one that names ECDSA for an RSA key, is no link. Each must be valid at the time in question, and each issuer must be a CA that may sign certificates. A CA with a path length limit in its basic constraints has at most that many CA certificates between it and the signing certificate. The only extensions that may be critical are basic constraints, key usage, extended key usage, certificate policies and subject alternative name. The time in question is the signed `signingTime`. If that is missing or cannot be read, it is the present time, and `time` is `null`. Revocation is not checked.
- A certificate **cannot be read** if its X.509 structure is wrong: it is not a version 3 certificate in DER with a serial number, one algorithm identifier named inside and outside, two names, two times, a key and, if it has any, extensions that each have an identifier, maybe the critical flag, and a value, none of them twice. The values of extensions are not part of this. Only basic constraints, key usage and extended key usage are ever read, and a value of these that cannot be read allows nothing: the certificate is no CA, may not sign, or is not for time stamps.
- A certificate whose `signatureAlgorithm` is not listed above, or has parameters other than NULL, is read like any other. So a certificate that its CA signed with RSASSA-PSS still gives the names, the kind and the check of the digest and the signature. The link to its issuer cannot be checked, so it leads to no root: the signature is `not-confirmed`, never `broken` for this reason, and a time stamp is "not confirmed" (S4009).
- Of the certificates in a token or a PDF signature, one that cannot be read is left out, and at most 20 of the others are used. One whose key cannot be used issues nothing. The chain is built from the signing certificate upwards: the first supplied root that issued the last certificate and is valid at the time in question ends it, else the first embedded certificate that did and is valid. A supplied root that is not valid then is skipped, so the order of the roots does not matter. No certificate is used twice, and there is no going back.
- A PDF signature whose signing certificate is absent, or was left out, is still read. `subject` and `issuer` are `null`, `time` and `covers-whole-file` are filled in, and the kind comes from the certificates that are there, so it is never `e-meterai`. The digest and the `contentType` attribute are checked: it is `broken` if they are wrong, else `not-confirmed`.
- In `ContentInfo`, `SignedData`, `SignerInfos`, `SignerInfo`, the signer's issuer and serial number and the content, each value has the tag that RFC 5652 gives it, and there is no other value. Else the signature cannot be read.
- `SignerInfo` has version 1 and names the certificate by its issuer and serial number, as in section 9. A signature that cannot be read is `other` and `not-confirmed`: `subject`, `issuer` and `time` are `null`, and `covers-whole-file` is false.
- `subject` and `issuer` are the texts of all parts of the name, in their order, joined by a comma and a space. Each is cut after 200 characters, and a character of the hidden list of SPEC section 3, a tab or a line feed is shown as `?`.

### 12.4 Output

Separate answers, never one green tick. JSON:

| Member | Value |
|---|---|
| `verify-version` | `1-preview` |
| `status` | `preview` |
| `exit-code` | see 12.5 |
| `complete` | true or false |
| `content-unchanged` | `yes`, `no`. `no` if the container or the statement cannot be read (S1001 to S1009, S2001 to S2004), if a file differs from the statement (S1010, S1011), or if the profile or theme in the zip is not the one that the statement names (S2005). Else `yes`, also when another code is there |
| `pdf-matches-source` | `yes`, `no`, `not-checked`. S3009 is `not-checked` and still a failure |
| `final-pdf` | `matches`, `does-not-match`, `not-confirmed`, `not-checked`, `none-supplied` |
| `statement` | its SHA-256. `null` if the container or the statement cannot be read (S1001 to S1009, S2001 to S2004) |
| `title`, `document-version`, `previous`, `engine` | from the statement |
| `profile` | `id`, `state` (`released`, `custom`, `unknown`, `wrong`), `rules` (`pass`, `fail`, `not-checked`) |
| `theme` | `id`, `state` |
| `author` | a person, below |
| `signers` | people, in the order of the statement |
| `signed`, `required` | the two numbers of "N of M signed" |
| `missing`, `rejected` | emails. `both` counts as rejected |
| `unconfirmed` | unconfirmed signatures (section 4.5), by file name. For each: `file`, `role`, `email` and `provider` of the person that it claims to be from, `decision` (`sign`, `reject`), `login-code` |
| `logins-confirmed`, `logins` | how many of the author and signers have a confirmed login, and how many have any signature that is not broken |
| `certified` | a PSrE signature on the final PDF: `no` (none found), `confirmed` (every one found is `confirmed`), `not-confirmed`, `not-checked` (the final PDF was not searched, because it failed before), `none-supplied` (no final PDF) |
| `pdf-signatures` | for each: `kind`, `state`, `subject`, `issuer`, `time`, `covers-whole-file` |
| `newer-version` | `none-supplied`, `supplied`, `not-confirmed` |
| `newer-version-notes` | texts: which supplied file could not be read or linked, and why |
| `unused-attachments` | attachments that the document does not name. A reader of the PDF may not know of them, so a signer is warned of each (S4015, section 5) |
| `problems` | for each: `code`, `name`, `result` (`failed`, `not-checked`), `file` (the file in the sealed file that it is about, such as `statement.json`, or `null`), `message` |
| `note` | `Facts and legal terms were not checked.` |

A person: `email`, `name`, `provider`, `user-id`, `state` (section 10), `reason`, `time`, `login` (`confirmed`, `not-confirmed` if there are only unconfirmed signatures, or `null` if there is no signature), `login-code` (why it is not confirmed, else `null`), `registration`, `vouched-by`, `source` (the source of the entry), `key-source` (the `source` of the key), `timestamp` (`null`, or `state` and `time`). With `not-confirmed` the state is `missing`, and `reason`, `time`, `registration`, `vouched-by`, `source`, `key-source` and `timestamp` are `null`.

The words of `message`, `file`, `vouched-by`, `source` and `newer-version-notes` are for people. They are not fixed, and the test cases do not compare them.

**Text from the file is not trusted.** In every message and every line of text output, a character of the hidden list of SPEC section 3, a line feed and every other control character is escaped, such as `\n` or `\u{1b}`. Otherwise a file could write its own report. The text output also gives for each person the provider address, the source of the entry and of the key, whether there is a time stamp and whether it is confirmed, and the full reason of a rejection.

If the container or the statement cannot be read, `statement` and everything that comes from it is `null` or empty, and `problems` says why.

### 12.5 Exit codes

| Code | Meaning |
|---|---|
| 0 | Every check ran and passed, and this copy is complete |
| 1 | Something failed: changed, incomplete, rejected, the PDF does not match, the profile rules fail, a signature is broken, or a login is not confirmed |
| 2 | The tool could not run, for example because a trusted list or a root certificate that the user supplied cannot be read (S6011) |
| 3 | Nothing failed, but something could not be checked |

If a problem with `failed` is there, the code is 1. Else, if one with `not-checked` is there, it is 3. Else 0.

## 13. Codes

A code never changes its meaning. A retired code is never used again. "Failed" gives exit code 1 and "not checked" gives 3. "Refused" codes come from other commands and from reading lists. A "warning" is told to a person before they sign, who may go on; `verify` never reports it.

| Code | Name | Result | Meaning |
|---|---|---|---|
| S1001 | too-big | failed | A limit of section 14 is passed |
| S1002 | not-a-sealed-file | failed | The file is cut off or is not a sealed file |
| S1003 | zip-header | failed | A zip header has a value that is not allowed, or two headers disagree |
| S1004 | zip-extra-bytes | failed | Bytes in the zip belong to no file |
| S1005 | zip-name | failed | A file name that is not allowed |
| S1006 | zip-name-repeated | failed | Two files have the same name, or differ only by case |
| S1007 | zip-order | failed | The files are not in the fixed order |
| S1008 | zip-checksum | failed | A CRC-32 is wrong |
| S1009 | file-missing | failed | A file that every sealed file needs is not there |
| S1010 | file-not-listed | failed | A file is not in the statement |
| S1011 | file-changed | failed | A file is missing or differs from the statement |
| S2001 | statement-syntax | failed | The statement is not in its one spelling |
| S2002 | statement-version | failed | The statement version or its algorithms are not known |
| S2003 | statement-value | failed | A member of the statement has a wrong value |
| S2004 | person-repeated | failed | The same person is a signer twice |
| S2005 | statement-mismatch | failed | The title, profile or theme differs from the document |
| S3001 | document-rules | failed | The document has errors, or cannot be sealed as it is |
| S3002 | profile-wrong | failed | A changed or made-up copy of a released profile, or a profile that cannot be read |
| S3003 | profile-newer | not checked | The profile is newer than this program |
| S3004 | theme-wrong | failed | A changed or made-up copy of a released theme, or a theme that cannot be read |
| S3005 | theme-newer | not checked | The theme is newer than this program |
| S3006 | pdf-mismatch | failed | The PDF was not made from this source |
| S3007 | pdf-not-checked | not checked | The PDF could not be made again, because the engine is not there or has another version |
| S3008 | engine-made-up | failed | The engine version was never released |
| S3009 | render-failed | failed | The engine could not make the PDF |
| S3010 | other-profile | failed | The profile is not the one that was asked for |
| S3011 | other-author | failed | The author is not the one that was expected |
| S4001 | signature-syntax | failed | A signature file is not in its one spelling |
| S4002 | signature-name | failed | The name of a signature file is not the hash of its bytes |
| S4003 | record-wrong | failed | The signed record is not one that this version allows |
| S4004 | other-statement | failed | The signature is for another statement |
| S4005 | signature-wrong | failed | The Ed25519 signature is wrong |
| S4006 | nonce-mismatch | failed | The login was not made for this signature |
| S4007 | person-not-named | failed | The person who logged in is not named in the statement for this role |
| S4008 | timestamp-wrong | failed | The time stamp is wrong or is not for this signature |
| S4009 | timestamp-not-confirmed | not checked | The time stamp does not lead to a trusted root |
| S4010 | author-missing | failed | The author has not signed |
| S4011 | signer-missing | failed | A required signer has not signed |
| S4012 | rejected | failed | A signer rejected |
| S4013 | signed-and-rejected | failed | One person both signed and rejected |
| S4014 | already-decided | refused | This person already made a decision in this copy |
| S4015 | attachment-not-named | warning | The document does not name an attachment that the signature covers |
| S5001 | token-syntax | failed | The login token cannot be read |
| S5002 | token-algorithm | failed | The login token uses an algorithm or header that is not allowed |
| S5003 | provider-not-trusted | failed | No entry of the trusted list has this login provider |
| S5005 | domain-not-covered | failed | No entry for this provider may vouch for this email domain |
| S5006 | registration-unknown | failed | The login was made for an app that is not in the trusted list |
| S5007 | key-unknown | failed | The key list does not have the key of this login |
| S5008 | other-organisation | failed | The login is from another organisation |
| S5009 | key-type | failed | The key does not fit the algorithm in the token |
| S5010 | token-signature | failed | The provider's signature on the token is wrong |
| S5011 | key-time | failed | The key was not seen in use at the time of the login |
| S5012 | token-time | failed | The times in the token are wrong or in the future |
| S5013 | email-not-verified | failed | The provider did not confirm the email |
| S5014 | email-not-managed | failed | Email not confirmed by its domain |
| S5015 | other-person | failed | The email or user ID is not the one in the statement |
| S5016 | email-missing | failed | The token holds no email, and this kind of provider must send it |
| S6001 | company-file-wrong | refused | The company file cannot be read or has a wrong value |
| S6002 | company-file-domain | refused | The company file is for another domain than the one it came from |
| S6003 | public-mail-domain | refused | Nobody can vouch for a public mail domain |
| S6004 | entry-conflict | refused | The company file conflicts with an entry that is already there |
| S6005 | trusted-list-wrong | refused | The trusted list cannot be read or has a wrong value |
| S6006 | key-list-wrong | refused | The key list cannot be read or has a wrong value |
| S6007 | key-conflict | refused | Two different keys have the same issuer and key ID |
| S6008 | provider-document | refused | The answer of the login provider cannot be used |
| S6009 | fingerprint-mismatch | refused | The company file does not have the confirmed fingerprint |
| S6010 | key-list-scope | refused | A company's key list holds a key of a provider that is not only this company's |
| S6011 | root-certificate | refused | A root certificate that you supplied cannot be used |
| S7001 | not-ready | refused | The sealed file has a failure, so it cannot be finalized |
| S7002 | final-changed | failed | The final PDF was not made from this sealed file, or was changed |
| S7003 | final-marker | failed | The PDF was not made by finalize |
| S7004 | final-not-checked | not checked | The final PDF could not be made again, because the engine is not there or has another version, or document.pdf was not compared with its source |
| S7005 | changed-after-finalizing | not checked | Something was added after finalizing |
| S7006 | pdf-signature-not-allowed | failed | The final PDF holds a PDF signature that is wrong or not allowed |
| S7007 | stamp-not-confirmed | not checked | A stamp or certified signature could not be confirmed |
| S8001 | different-statement | refused | The copies are not of the same sealed document |

## 14. Limits

| What | Limit |
|---|---|
| Sealed file | 104857600 bytes |
| Files outside `signatures/` | 1000 |
| Signature files | 300 |
| `statement.json` | 1048576 bytes |
| `document.tegas` | 10485760 bytes (SPEC section 16) |
| Profile | 1048576 bytes |
| Theme, company file | 65536 bytes each |
| One signature file | 131072 bytes |
| Token | 16384 characters |
| Time stamp | 65536 bytes |
| Trusted list, key list, provider document | 4194304 bytes |
| Final PDF | 209715200 bytes |
| PDF signatures looked at in a final PDF | 50. More is S7006 |
| JSON nesting | 16 |

A program must accept everything within these limits and must never crash on anything outside them.

## 15. What this does not prove

- That a signature exists, if only `status` or `merge` says so. They do not check logins unless they get the lists.
- That the signer really read the document.
- That the provider or a company's IT admin did not sign in someone's place.
- That nobody rejected. Someone can delete a rejection from their copy. It then shows as missing. If the same person also signed, the copy can even look complete.
- That the signing page showed the right document. A careful signer checks the returned file with a separate copy of Tegas.
- That the author was the right person. Anyone can seal their own document. Use the check for an expected author.
- That no newer version exists.
- That a signature with a past date was made then, if an old provider key leaked, unless it has a confirmed time stamp.
- That a certificate of a stamp or a time stamp was not revoked.
- That a time stamp is the one that was first there. The signature does not cover it. Anyone who holds the file can remove it, put another right one in its place, or change bytes in it that nobody reads (section 9). That changes no proven time, signer or content.
- That a signature has only one signature file. The same signature can stand in files with other bytes, and so with other names: see the point above, and an ES256 login token has two right forms of its signature. Do not use the name of the file to tell signatures apart.
- Certified legal status.
