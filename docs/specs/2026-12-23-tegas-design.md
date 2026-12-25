# Tegas design

Status: **approved by the owner on 2026-12-24**, with the wider scope in [the scope update](2026-12-24-scope-update.md). Where the two differ, the scope update wins.
Reviewed by four independent reviewers on 2026-12-23. Two voted again on the revised version. Section 13 has the record.
Date: 2026-12-23

This document says what we build, what we don't, and why. It is not the format spec. `SPEC.md` is written in phase 0, after this is approved.

How to read the labels:

- **Agreed**: the project owner decided it.
- **Our call**: proposed by the designer. Open to change at review.
- **Open**: not settled. A test or a lawyer decides.

## 1. What Tegas is and why

Most of our documents are written by AI. They look right but contain wrong totals, missing sections and loose dates. Then a PDF goes out, people sign it, and it is hard to show later what was agreed.

Tegas fixes both halves:

1. **A strict text format.** A `.tegas` file reads like Markdown, but every value is typed and checked. AI gets clear errors and fixes them in a loop.
2. **A signing trail.** The checked document is sealed, signed by named people, and any later change shows.

Tegas is the audit trail up to the final PDF.

### Goals

- One source file produces the PDF. (Agreed)
- A UAT report with a wrong total or missing evidence cannot be exported. (Agreed) This covers totals in tables. Amounts written in a sentence are not compared with anything.
- Several people can sign the same sealed file independently, and the copies can be merged. (Agreed)
- Anyone can run all of it alone. Fully open source, Apache 2.0. No Straventa service, and no tie to a Straventa product. (Agreed)
- Long term: a format that strangers can implement from the written spec. (Agreed)

### Not goals for version 1

- Contracts that need a certified (PSrE) signature. (Agreed)
- Calling an e-Meterai provider's API. (Agreed)
- A hosted service of any kind. (Agreed)
- Word, Excel, OpenAPI and proto output. (Our call: moved to later, see section 9)
- Replacing YAML, JSON or TOML for configuration. (Agreed)

### What would make this a failure

- People trust a green check as proof that the facts are true. Tegas checks form, not truth.
- Signers cannot open or understand the file, so they go back to signing PDFs.
- An old signed file stops verifying after an upgrade.
- Someone has to run a server in the middle.

## 2. The whole flow

```text
AI or person writes report.tegas
  -> tegas check        errors are fixed until clean
  -> tegas export       makes a PDF to review
  -> tegas seal         A logs in, names the signers, makes one sealed file
  -> tegas sign         each person opens the sealed file, reads, logs in, signs
  -> tegas merge        copies come back and are joined: "5 of 5 signed"
  -> tegas finalize     makes the final PDF with a signature page
  -> e-Meterai          optional, done on a provider's own site, always last
  -> tegas verify       checks the sealed file, and the final PDF against it
```

## 3. The text format

- Extension `.tegas`, plain UTF-8. (Agreed)
- Promise: a person can read it in a plain text editor and in most Markdown viewers. We do not promise that every Markdown tool gives it the same meaning. (Our call)
- A small, closed part of Markdown: one heading style, one list marker, pipe tables, fenced code, inline links. Raw HTML and link reference definitions are banned. Unknown syntax is an error. (Our call)
- Reference definitions are banned for a reason: in CommonMark, `[approved]` followed by `{enum:status}` turns into a link if a definition named "approved" exists.
- No styling in content. Themes handle looks. (Agreed)

### Front matter

Every file states its format version and profile. (Our call)

```text
---
format: 1
profile: uat@1.0
title: Payment page UAT
---
```

### Typed values

`[value]{type}` (Agreed). One value has exactly one spelling (Our call):

| Type | Valid | Not valid |
|---|---|---|
| money | `[IDR 1500000]{money}`, `[IDR 1500000.50]{money}`, `[IDR -500000]{money}` | `IDR 1,500,000`, `IDR 1.500`, `Rp 1500000`, `IDR 1500000.00`, `IDR 1500000.5` |
| count | `12`, `-3`, `0` | `012`, `12.0`, `1,000` |
| text | any plain text | |
| date | `[2026-12-31]{date}` | `31/12/2026` |
| enum | `[pass]{enum:result}` | a word not in the list |
| evidence | `[uat-01.png]{evidence}` | a file that is not attached |

Money has no grouping separators because `1.500` means different amounts in English and Indonesian. This changes the owner's first example, `[IDR 1,500,000]{money}`. The theme prints `Rp 1.500.000`. Allowed decimals come from a dated ISO 4217 table shipped with each spec version. A theme must fail, not round, when it would hide decimals that are not zero.

Exact money rule (our call): decimals are written only when they are not zero, and then with the currency's full number of digits. A minus sign goes right before the digits. No plus sign, no leading zeros, no minus zero. Percent is not in version 1. `SPEC.md` gives an exact grammar for every type.

### Tables and totals

Column types go in the header, for example `Amount {money}`. (Agreed)

A total is marked with a tag, not found by an English word. (Our call)

```text
| Item {text}     | Qty {count} | Unit price {money} | Amount {money sum} |
|-----------------|-------------|--------------------|--------------------|
| Setup           | 1           | IDR 1000000        | IDR 1000000        |
| Testing         | 2           | IDR 250000         | IDR 500000         |
| [Jumlah]{total} |             |                    | IDR 1500000        |
```

- `{total}` is the exact decimal sum of all data rows above it in that table.
- `{subtotal}` is the sum of the data rows since the previous subtotal. A total skips subtotal rows.
- Only columns marked `sum` in the header are summed. They must be money or count. Every other cell in a total row stays blank.
- `{total}` and `{subtotal}` mark the row. They are not value types.
- Mixed currencies in a summed column are an error.
- A profile can require that one column equals two others multiplied, such as Qty times Unit price. Tax rows are ordinary amounts and are not checked.
- A total that does not match is an error that shows both numbers. It never has an automatic fix, because an AI might change a row to make the sum work.
- An untagged row called "Total", "Jumlah" or similar is an error in both version 1 profiles. Otherwise an AI could silence a wrong total by deleting its tag. Other profiles may choose a warning.

### Rules and errors

- Every rule has a stable code. A retired code is never reused. (Agreed, reuse rule is our call)
- Errors show `file:line:col`. `--format json` gives the same data for AI. (Agreed)
- Each error says whether a fix is safe (spacing) or changes meaning (amounts, dates, totals, results). `tegas fmt` applies only safe fixes. (Our call)
- Output of a clean check ends with: "0 format errors. Facts, names and legal terms were not checked."

### Profiles

A profile is a data file, never code. It lists required sections, front matter fields, table columns and allowed enum values. It can also use a small fixed set of rule kinds: required when another value is set, unique, minimum count, total required, and product of two columns. The set has a version. A tool that meets a rule kind it doesn't know must fail, never skip it. A released profile such as `uat@1.0` never changes. Fixes get a new number. A sealed file is always judged by the profile stored inside it. The tool knows the hash of every released profile. If a file carries a changed copy under a released name, verify reports an error. A released profile newer than the tool is shown as "unknown to this version". A company's own profile is allowed, but is always shown as "custom". (Our call)

New document types can be added at any time. (Agreed) Anyone adds one by writing a profile file, with no change to the program and no new release. A company can keep its own profiles private. (Our call)

Version 1 ships two: `uat@1.0` and `deliverable@1.0`. Their exact contents come from the sample documents in phase 0. The samples also cover other types, to prove the format is not built around UAT only.

In `uat@1.0`, every test marked pass must point to at least one evidence file.

### Theme

Version 1 ships one theme, "straventa": Host Grotesk for text, JetBrains Mono for code and IDs, cool grey palette, sentence case. (Agreed) Fonts are built into the program so it works offline. Their licences are checked in phase 0.

Themes follow the same rule as profiles: known hashes for released ones, an error for a changed copy, and "custom" for the rest. A theme can only set looks. It can never hide, replace or relabel content. (Our call)

## 4. The sealed file

One file is sent, opened and signed. (Agreed) It is a zip with fixed contents. (Our call)

```text
report.tegasx
  statement.json          what everyone signs
  document.tegas          the source
  document.pdf            the exact PDF that signers read
  profile/ theme/         the exact versions used
  attachments/            screenshots, logs
  signatures/             one file per signature, only ever added
```

The file ending `.tegasx` is our proposal. The owner has also used `.tegas.seal`. A single ending is easier for phones and computers to link to an app. Settle it before the first public release.

**Open: zip or PDF as the container.** Android Chrome refuses to share zip files from a web page but allows PDF, and a phone doesn't know how to open `.tegasx`. The alternative is a normal PDF that opens anywhere, shows the document, says where to sign, and carries the other files as attachments. Phase 0 tries both with first-time users. The statement and signatures are the same either way. PDF is chosen only if verify can prove that the pages a reader sees are exactly the signed pages, and if its attachments get rules as strict as the zip rules below.

### What is hashed

- The hash covers the exact bytes of each file. (Our call)
- Only a source file already in its standard form can be sealed: UTF-8 without a byte order mark, LF line endings, Unicode NFC, one final newline, standard spacing. `tegas fmt` produces it. `verify` never rewrites anything.
- We do not hash the parsed structure. That would freeze our internal data model forever.
- Hidden and direction-changing Unicode characters that could make text read differently are rejected.

### The statement

`statement.json` holds:

- statement version and algorithm names
- name, size and SHA-256 of every other file, except those in `signatures/`
- profile and theme names
- document title and version number
- SHA-256 of the previous version's statement, or null
- author: email, exact login provider address, an optional permanent user ID, and a display name
- required signers: the same four fields for each. The display name is shown as "name entered by the author", because no login proves it
- engine version that made the PDF

Signing order is not in version 1. Each person signs alone, so nothing could prove the order.

### The signature

Each signature covers one small record, using the DSSE envelope format:

- record version
- SHA-256 of `statement.json`
- role: author or signer
- decision: sign or reject
- the full reject reason

Everyone's record points to the same statement, so signatures merge without conflict. The role is signed, so an author's seal can't be passed off as a signer's approval. The algorithms allowed are fixed by the statement version. Anything else is rejected.

### PDF and source must match

Signers read the PDF, so the PDF is what they agreed to. The source is supporting proof. (Our call)

- `seal` always makes the PDF itself from the source. It never accepts a PDF from outside.
- A person with a changed tool could still pair a PDF with a different source. So `verify` makes the PDF again and compares, when it has the same engine version. It reports "matches", "does not match" or "not checked".
- Every earlier engine version keeps a git tag `engine-VERSION`, and verify names the tag to build for an older file. A made-up older version is an error. A version newer than the tool is "not checked", with exit code 3. Profiles and themes newer than the tool are treated the same way.
- This needs the same input to give the same PDF bytes on Linux, Mac, Windows and in a browser. The phase 0 PDF test must prove that. If it can't, we compare on the command only and the page says "not checked".
- `sign` and the signing page check the file **before** asking for a login. They refuse if the content changed, the structure is invalid, the PDF does not match, the profile rules fail, or a signature is broken. Signatures still missing are normal and don't block. If the author's login can't be confirmed, the signer sees a clear warning first.
- `verify` also runs the profile rules again on the source. It uses the rules of the file's own format number, so a stricter check in a later release can't break an old file.

"Sealed" is never something a person or AI can type in the document. It is worked out from valid signatures.

### Safety rules for the zip

Reject duplicate names (also when they differ only by case), headers that disagree, extra bytes between entries, repeated or unknown JSON fields, `..` or absolute paths, links, encrypted entries, and anything over the set limits for size, number of files and number of signatures. Reject any file not listed in the statement, except `statement.json` itself and files in `signatures/` with the allowed name pattern. A broken signature file is reported and never counted, but it doesn't stop the other signatures from being checked.

## 5. Signing with a login

People sign by logging in. There are no passkeys, device keys to look after, or signer cards. (Agreed)

1. The signer opens the sealed file and reads the PDF inside it.
2. They tap Sign or Reject. A reject needs a reason.
3. The app makes a throwaway Ed25519 key. The user never sees it.
4. The app starts a normal OpenID Connect login. The login request carries a hash of the key, a random value and the signature record from section 4.
5. The provider returns a signed login token holding that hash and the person's email.
6. The key signs the record, then is deleted.
7. The token and signature are saved in `signatures/`.

This follows the OpenPubkey method. It needs no server of ours.

- **Companies** use their own provider: Microsoft, Okta, Keycloak or similar. (Agreed)
- **Everyone else** uses Google. (Our call. Emailed codes would need a server that sends email.)
- **Google** uses its ID-token login by full-page redirect, because its other flow needs a secret that a web page can't hide. `SPEC.md` names the exact flow for each provider.
- **Which logins count is decided by the person verifying, never by the file.** The verifier has a trusted list. Each entry holds the provider address, the accepted app registrations, the email domains it may vouch for, and which token field identifies a person. An unknown registration is not confirmed. Without this:
  - a dishonest author could register their own Google app and turn an unrelated "Sign in with Google" click into a signature;
  - one company's login system could vouch for another company's staff.
- The project's own Google registrations are on the default list. A company publishes a small **company file** with its entry and the address of its signing page. Authors use it to name signers. (Our call)
- **A company file is trusted only for the domain it comes from.** Tegas fetches it over HTTPS from a fixed address on that domain, so the file for `client.example` must be on `client.example`. Offline, a person can import it after confirming its fingerprint with the company another way. Tegas never takes one from inside a sealed file, never accepts one for public mail domains such as gmail.com, and refuses one that conflicts with an existing entry. Verify prints where each entry came from.
- **Email is not always proof.** Google must mark the address as verified. For an address outside Gmail, the account must also be managed by that domain, or verify prints "email not confirmed by its domain" and the login is not confirmed. Microsoft may leave the email out or let an admin change it, so the organisation must match the company file. If the statement gives a permanent user ID, that must match too. If it doesn't, the email must be present, and verify says that the company's admin vouches for it.
- Sealing is A signing as author, with the same steps.
- **Login tokens travel inside the file.** The app asks only for the email and user ID, though a provider may add more. Its registration must be used for Tegas signing and nothing else, so a copied token opens nothing. Phase 0 also tests hiding the provider's part of the token, which OpenPubkey supports. Sealed files are for the parties, not for publishing.
- **Signing time** is the time in the provider's token, and is labelled that way. A timestamp from an outside authority can be added later.
- Signing needs a connection to the login provider. Checking, exporting and reading do not. Verifying works offline once the verifier has a trusted copy of the provider's keys, which may need a download now and then. An air-gapped bank uses its internal provider.
- Someone must register the app with Google. A company can use its own registration through its company file. The registration never sees documents.

### Merge

- Merge accepts only copies with the same statement hash.
- The result holds every distinct signature.
- Each person makes one decision per version. If a file holds both a signature and a rejection from one person, both are kept and the file is not complete.
- The status is "N of M signed". The list of required signers is inside the statement, so removing a signature shows as one missing.
- Any change to the content makes a new version, and everyone signs again.

### What this does not prove

- That the signer really read the document.
- That the provider or a company's IT admin did not sign in someone's place.
- That nobody rejected. Someone can delete a rejection from their copy, and it then shows as "missing". If the same person had also signed, the copy can even look complete. Only a copy that still has the rejection proves it. Closing this gap needs a shared record, which means a server.
- That the page showed the signer the right document. A dishonest page can show one file and sign another, and verify can't detect that. A careful signer checks the returned file with a separate copy of Tegas.
- That the author was the right person. Anyone can seal their own document. Verify prints the author and all signers, and `--expect-author` checks for one you name.
- That no newer version exists. Verify says "no newer version was supplied", never "this is the latest".
- Certified legal status. These are uncertified signatures in Indonesia.

### Open: old provider keys

Providers change their signing keys often. Google does so about every 14 days, according to the OpenPubkey FAQ. To verify a file years later without the internet, we need the provider's old public key and a reason to trust that copy.

A key simply stored in the sealed file is not enough, because a forger could store their own. A time stamp on it doesn't help either: it proves when, not that the key was Google's. So two things are needed:

1. **Where the key came from:** a dated list of past provider keys, kept by each company or published as a file by the project. It can't cover days before collection began, so phase 0 starts collecting Google's keys on its first day.
2. **When the signature was made:** if an old provider key ever leaks, someone could forge a signature with a past date. Only a time stamp from an outside authority, taken when signing, stops that. It adds one more outside party, so the owner decides after phase 0. Without it, this risk goes on the list above.

**Phase 2 does not start until the first part is shown to work.** If it can't, we come back to the owner, because the login approach itself is then in question.

## 6. The final PDF

- `tegas finalize` takes a fully signed file and adds a signature page: names, emails, decisions and times. It is added to the sealed PDF without making the signed pages again.
- The sealed file is **not** attached by default. The final PDF gets forwarded and uploaded for stamping, and the sealed file holds screenshots, logs, emails and login tokens. The signature page carries the statement hash instead. `--attach` adds the sealed file for those who want it. (Our call)
- The final PDF is a reading copy. The sealed file is the record. (Agreed)
- PDF readers such as Adobe will not show these as PDF signatures. The signature page says so and explains how to verify.
- `verify final.pdf report.tegasx` builds the final PDF again from the sealed file and compares. If they differ, it fails. The signature page prints the engine version used, and another version gives "not checked". A final PDF without its sealed file can't be verified.
- Any PDF signature added outside Tegas is an error. The one exception is a valid e-Meterai. (Agreed)

### e-Meterai

It is a tax stamp on the document, not a check of the signers. It goes last. (Agreed) In version 1 the user stamps the final PDF on a provider's own site. A provider may see the full PDF.

**Open:** we have not tested whether stamping leaves the earlier PDF bytes intact, or whether we can check a stamp offline. If the original PDF bytes are intact and something was added that we can't confirm, verify says "changed after finalizing, final PDF pages not confirmed, rely on the sealed file", with exit code 3. If the original bytes are not intact, it fails with exit code 1. The sealed file still gets its full result.

## 7. What verify says

Separate answers, never one green tick:

```text
Content unchanged:   yes
PDF matches source:  yes
Final PDF pages:     match the sealed file
Profile:             uat@1.0 (released), rules pass
Theme:               straventa@1.0 (released)
Author:              hana@vendor.example (Google)
Signed:              4 of 5 (missing: rina@client.example)
  budi@client.example        confirmed by Google, managed by client.example
  (one line for each signer, with the provider and app registration)
Rejected:            none in this copy
Logins confirmed:    5 of 5 (author and 4 signers)
Certified (PSrE):    no
Newer version:       none supplied
Facts and legal terms were not checked.
```

| Exit code | Meaning |
|---|---|
| 0 | Every check ran and passed, and this copy is complete |
| 1 | Something failed: changed, incomplete, rejected, PDF does not match, profile rules fail, or a login is not confirmed |
| 2 | The tool could not run |
| 3 | Nothing failed, but something could not be checked, such as the PDF comparison or a stamp |

JSON output holds the same fields, and says whether the profile and theme are released, custom or unknown. `--require-profile uat@1.0` fails anything else, so a script can't be fooled by a weak custom profile.

## 8. Parts and tools

| Part | What it is |
|---|---|
| Spec and test files | The authority. If the code and the spec disagree, the spec wins |
| `tegas` engine | Rust library: read, check, format, export, seal, verify |
| `tegas` command | One offline program: `check`, `fmt`, `export`, `seal`, `sign`, `merge`, `finalize`, `verify` |
| Profiles and theme | Data files |
| Signing page | A web page that works on any phone, iPhone and Android, and on desktop. (Agreed) Open, read, sign or reject, save. Also seal, merge, show who is missing, finalize and verify, so an author can run a whole signing round without a terminal (our call). Sealing and finalizing need the PDF engine in the browser. If phase 0 shows it is too big for phones, those two work on desktop only |

- Rust is the one official engine, and other languages bind to it. (Agreed) Others are free to write their own from the spec. This softens the owner's first wording, "no second implementation". (Our call)
- **Signing starts as a web page. Store apps may come later.** (Agreed) The Tegas engine runs inside the page, so documents stay on the device. The page is only static files, with no server program behind it.
- **Who hosts the page:** the project hosts a default copy, and any company can host its own. A login registration is tied to a web address, so a company that hosts its own page also needs its own registration.
- **The cost:** signers must trust whoever hosts the page. The project publishes the hash of every release, which helps the company hosting it but not the signer.
- **On a phone:** Google blocks login inside chat apps' built-in browsers, so the page detects that and says to open Safari or Chrome. The opened file and key are kept in browser storage during the login redirect, then deleted. Saving the signed file and attaching it in the chat app always works; a share button appears only where the phone allows it.
- The page shows PDFs with scripts off and never opens attachments inside itself.
- Phase 0 tests opening a file, reading the PDF and logging in on a real iPhone and a real Android phone.
- The signing page does not upload or track files. People send them by email, chat, a shared folder or their own S3 bucket. (Agreed) Its only network use is the login and fetching company files.
- PDF engine: Typst is the first candidate. **Open** until the phase 0 test measures program size, fonts and attachments.
- Few dependencies. The core command must run with no network, except for `seal`, `sign` and fetching company files or provider keys.

## 9. Phases

Each phase ends with tests that prove it, and adds to one shared set of test files.

| Phase | Build | Done when |
|---|---|---|
| 0. Prove it | See the order below | Stop test 1 passes, which allows phase 1. Stop test 2 has a clear result, which decides phase 2. Two people read the spec and agree on the expected result for every sample. Each test has a written answer |
| 1. Check and export | Parser, typed values, totals, two profiles, JSON errors, `fmt`, HTML and PDF export | Every rule has a passing and a failing example. The parser survives fuzz testing. An AI fixes a broken UAT report from JSON errors alone. **Released as a useful product by itself** |
| 2. Seal and sign | `seal`, `sign`, `merge`, `finalize`, `verify` | Five test users sign separate copies and merge them. Every tampering test is caught. An outside security review is done. Someone outside the team writes a small verifier from the spec, and it agrees on every test file. Every later release must still verify all old sealed test files |
| 3. Signing page | iPhone, Android and desktop | A person who has never seen Tegas can open, read and sign a file without help, on an iPhone and on an Android phone. A non-developer seals a file, collects five copies, merges them, sees who is missing and finalizes. An outside security review covers the page |
| 4. Full editor | Write and edit `.tegas` files, sealed files read-only, export one block | Planned after phase 3 |
| Later, on demand | Contracts and PSrE, e-Meterai API add-on, Word and Excel with import, API docs with embedded OpenAPI or proto blocks, Python, Node and Java bindings | A real user asks |

### Order of work in phase 0

The tests most likely to sink the project come first. (Our call)

1. Start collecting Google's keys. Test login signing and old keys with real Google, Microsoft and Keycloak accounts. Include two companies with different providers and pages, and signing the same file from the page and the command.
2. Build a throwaway checker and run stop test 1.
3. Test the full phone round trip and run stop test 2.
4. Test the PDF engine: same bytes on every platform, browser download size, adding a page without changing the others.
5. Write the `SPEC.md` draft, about 20 realistic made-up documents of several types, their profiles, and short decision records.
6. Test e-Meterai stamping.

### The stop tests

(Our call) If test 1 fails, the project stops and we talk to the owner. If test 2 fails, only signing stops.

1. **Does it help the AI?** Give 20 writing tasks to two AI models, several runs each, with the scoring fixed beforehand. Tegas must halve the errors compared with plain Markdown. It must also do no worse than ordinary structured data with the same total and evidence checks. Otherwise the checks are useful but the new format is not.
2. **Will people sign this way?** Send a mock sealed file by chat to five people outside the team. At least four must open, read and sign it on their own phones without help. Show them and a bank security officer the usual e-sign route too, and ask which they would accept for a real UAT. At least three of the five must accept Tegas. If the bank officer refuses, banks are dropped as a target until the reason is solved.

**Phase 2 starts only if stop test 2 passes** and a lawyer has answered questions 1 to 3 in section 11 in writing. If the test fails, Tegas stays a checker that makes good PDFs, and signing is dropped.

Version 1 of the product is phases 0 to 3. Spec version 1.0 is declared only after the independent verifier exists and six months pass with no breaking change.

### Needed from the owner

- Two people to read the spec.
- For phase 0: five people outside the team for stop test 2, and a bank security officer if possible.
- For phases 2 and 3: an outside security reviewer and someone to write the independent verifier.
- A lawyer for section 11.

### Answered by the owner

1. Signing must work on any phone.
2. Samples are made up but realistic, cover any kind of document, and more can be added over time. No real client data is used.
3. The owner holds the default Google registration. Any company can roll out its own.
4. Signing starts as a web page, with store apps later.

## 10. Hard to undo

Ask the owner before fixing any of these:

1. Standard form rules, and what the hash covers.
2. The fields in the first signed statement.
3. How money, dates and numbers are written.
4. What `{total}` and `{subtotal}` mean.
5. The `[value]{type}` syntax and the allowed Markdown.
6. File endings, the product name, and the word "seal", once public.
7. How logins are tied to signatures.
8. Rule codes and released profiles.

Files signed before phase 3 is released are marked "preview" on the signature page and in verify, and should not be used for real sign-offs. From the phase 3 release on, every later version must verify them.

## 11. Legal questions

Not decided here and not decided in code. An Indonesian lawyer should answer:

1. Does a login-based signature meet the basic validity conditions, including that only the signer controls the key, when a web page hosted by someone else makes that key? How strong is it as evidence for UAT reports and deliverables?
2. "Electronic seal" is a legal term in PP 71/2019 for a signature representing a business entity. Can we use the word "seal"?
3. Which documents count as high-risk under UU 1/2024 and need a certified signature? Does a UAT sign-off that triggers a payment count?
4. Sealed files hold names, emails and login tokens. What does the personal data law (UU PDP) require of the companies that store them?
5. Does the signed final PDF need e-Meterai, and is stamping only the final PDF enough?

PP 71/2019 is reported to be under revision, so the answers may change.

Until then, nothing in Tegas says "certified", "legally valid" or "court-proof".

## 12. Prior art

| Source | Borrow | Avoid |
|---|---|---|
| Markdoc | Error shape, `check --json` | Validators written in code |
| CommonMark, Djot | Examples in the spec that run as tests | Leaving edge cases undefined |
| AsciiDoc | A compatibility test kit | Joining a foundation too early |
| markdownlint, Vale | Stable codes, fix hints, rule packs | Turning rules off inside a document |
| TypeSpec, Smithy, CUE, Pkl | Fail on lossy export, explicit field numbers | Inventing a schema language |
| OpenPubkey | Tying a login to a key without a server | Assuming provider keys last |
| Sigstore, RFC 3161 | Offline proof bundle, standard time tokens | Requiring a public online service |
| C2PA | Possible use on exports later | Hidden characters in text |
| NODX, MarkSpec, MDA | Study closely, they overlap with parts of Tegas | Claiming nobody else does this |

## 13. Review record

Four reviewers read the draft separately on 2026-12-23, before the changes above.

| Reviewer | Vote | Main reason |
|---|---|---|
| Security | Approve with changes | An author could harvest signatures through their own Google app |
| Architecture | Approve with changes | Totals failed on tables with quantity and unit price |
| Feasibility | Approve with changes | Login flow, email proof and phone sharing were not specified |
| Signers and adoption | Block | Signature harvesting, and an unproven journey on phones |

Second vote, on the revised version:

| Reviewer | Vote |
|---|---|
| Security | Approve with changes |
| Signers and architecture | Approve with changes, no blocking issues |

All remaining points were then added to the text above. Nobody has voted on those last edits. The phone journey, same-bytes PDF and company logins stay unproven until phase 0.
