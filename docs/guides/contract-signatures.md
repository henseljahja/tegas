# Sign a contract with two people

You write a contract from a sample, check it, seal it, collect two signatures, merge the copies, make the final PDF and verify it. It takes 10 to 15 minutes.

**Signatures are previews. Do not use them for real sign-offs.** All names here are made up.

Install Tegas first: see [Install](../../README.md#install).

## Before you start

To sign, each person logs in at Google, Microsoft or another OpenID Connect provider. **Tegas has no login registration built in.** Before anyone can sign, someone must register an app at the provider, used only for Tegas signing. [Sign](../../README.md#sign) says which kind of app to register.

You can do steps 1 to 3 without a registration.

In this guide, the registration has the client ID `tegas-signing` at `https://login.vendor.example`. Use your own provider, client ID and email addresses. The outputs of steps 4 to 8 come from a run with a test login provider on one computer, not with a real one.

## 1. Write the contract

If you have a clone of Tegas, run this in its folder:

```sh
mkdir my-contract
cp conformance/samples/contract-software-en.tegas my-contract/contract.tegas
cd my-contract
```

With a downloaded program and no clone, get the sample from the repository instead:

```sh skip
mkdir my-contract
cd my-contract
curl -fsSLo contract.tegas https://raw.githubusercontent.com/straventa/tegas/main/conformance/samples/contract-software-en.tegas
```

Open `contract.tegas` in any text editor. Change what you want. To sign with your own logins, change the email addresses under `## Signers` to real accounts.

## 2. Check it

```sh
tegas check contract.tegas
```

```text
contract.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
```

The check covers the form and the totals, not what the contract says. A wrong total in the payment table is an error.

## 3. Name the logins you accept

Do this once, for each email domain:

```sh
tegas trust register --issuer https://login.vendor.example --client-id tegas-signing --domain vendor.example
tegas trust register --issuer https://login.vendor.example --client-id tegas-signing --domain client.example
```

```text
Added to your trusted list.
Added to your trusted list.
```

If a company publishes a company file, use `tegas trust add client.example` in place of the line for its domain. If you ran that line first, `trust add` is refused (S6004). See [host the signing page](host-signing-page.md).

## 4. Seal the contract

The author seals. This makes the PDF and signs as the author.

```sh skip
tegas seal contract.tegas --author 'Hana <hana@vendor.example>' \
  --signer 'Rina Contoh <rina@client.example>' --signer 'Budi Contoh <budi@vendor.example>' \
  -o contract.tegasx
```

A browser opens for your login. The address is cut short here:

```text
You are about to sign "Software development agreement" as hana@vendor.example (author).
Author: hana@vendor.example. Signers: rina@client.example, budi@vendor.example.
Attachments, all covered by the signature: none.
Read document.pdf inside the sealed file first (it is a zip file). Signatures are previews.
Open this address in a browser on this computer:
https://login.vendor.example/auth?response_type=code&client_id=tegas-signing&...
Wrote contract.tegasx. 0 of 2 signed. Preview signatures: not for real sign-offs.
Logins were not checked, so these are claims. Anyone can make such a signature. Run `tegas verify`.
```

## 5. Collect the two signatures

Send `contract.tegasx` to both signers. Each one needs Tegas and the registration of step 3 on their own computer. Each one reads `document.pdf` inside the file, then signs their own copy:

```sh skip
tegas sign contract.tegasx --as rina@client.example -o rina.tegasx
```

```sh skip
tegas sign contract.tegasx --as budi@vendor.example -o budi.tegasx
```

Each run ends like this:

```text
Wrote rina.tegasx. 1 of 2 signed. Preview signatures: not for real sign-offs.
Logins were not checked, so these are claims. Anyone can make such a signature. Run `tegas verify`.
```

They send `rina.tegasx` and `budi.tegasx` back to you. To refuse, a signer runs `tegas reject` with `--reason`.

## 6. Merge the copies

First get the present keys of the providers in your trusted list. `verify` needs them to check the logins.

```sh skip
tegas keys fetch
tegas merge --check-logins rina.tegasx budi.tegasx -o signed.tegasx
```

```text
https://login.vendor.example: 0 new, 0 gone, 0 that cannot be used
Software development agreement
author  hana@vendor.example: signed
signer  rina@client.example: signed
signer  budi@vendor.example: signed
2 of 2 signed. Only signatures with a confirmed login are counted.
```

The number of new keys can be different on your computer.

## 7. Make the final PDF

```sh skip
tegas finalize signed.tegasx -o final.pdf
```

```text
Wrote final.pdf. It is a reading copy with preview signatures. The sealed file is the record.
```

PDF readers do not show these signatures. Keep `signed.tegasx`.

## 8. Verify

```sh skip
tegas verify final.pdf signed.tegasx
```

The lines of the people are long. Each is cut short here, and your times differ:

```text
Status:               preview. Do not use these signatures for real sign-offs
Content unchanged:    yes
PDF matches source:   yes
Final PDF pages:      match the sealed file
Profile:              contract@1.0 (released), rules pass
Theme:                straventa@1.0 (released)
Author:               hana@vendor.example, login confirmed by https://login.vendor.example (...)
Signed:               2 of 2
  rina@client.example login confirmed by https://login.vendor.example (...)
  budi@vendor.example login confirmed by https://login.vendor.example (...)
Rejected:             none in this copy
Logins confirmed:     3 of 3
Certified (PSrE):     no
Newer version:        none supplied
Facts and legal terms were not checked.
```

The exit code is 0 if everything passed.

## The same in the web pages

The signing page does the same steps in a browser. **The page needs a login registration in its settings.** `sign.straventa.com` has no login registered yet, and the [demo](https://straventa.github.io/tegas/app/) has none, so nobody can sign there. First [host your own copy](host-signing-page.md). A page without a registration says: "No login registration is set up on this page."

The author and both signers open the same hosted page: send the signers its address with the file. The page must trust a login for each email domain that signs, here `vendor.example` and `client.example`.

1. The author opens the page and chooses **Start a signing round**. Under **Document (.tegas)**, choose `contract.tegas`.
2. In **Author**, write `Hana <hana@vendor.example>`. In **Signers, one on each line**, write the two signers, such as `Rina Contoh <rina@client.example>`.
3. Choose **Seal and continue**, then **Check the file and continue**. Read the warnings, if there are any, and tick **I have read these warnings.**
4. Choose **Log in at ... to finish**. After the login, the page says **Your signature is added**. Choose **Save the file** and send it to both signers.
5. Each signer opens the same page, opens the file with **Open a sealed file (.tegasx)**, reads it, chooses their name under **I am**, then **Check the file and continue**, logs in, and saves their copy.
6. The author chooses **Merge signed copies** and picks both copies. The page shows **2 of 2 signed**. Save the file, then choose **Open the merged file**.
7. Choose **Check signatures**. The page says **Every check passed, and this copy is complete.**
8. Choose **Make the final PDF**, then **Save the final PDF**.

A file from the web pages works with the command, and the other way round.

## Next

[Sealed files](../../spec/SEAL.md) says what a signature proves and what it does not. [Time stamps](../timestamps.md) are optional.
