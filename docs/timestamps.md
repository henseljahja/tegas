# Time stamps

A time stamp from a time stamp authority (RFC 3161) says that a signature was there at some time. It is optional. The rules are in [SEAL.md, section 9](../spec/SEAL.md).

```sh
tegas seal report.tegas --author 'Hana <hana@vendor.example>' \
  --signer 'Budi <budi@client.example>' --timestamp-url http://tsa.vendor.example -o report.tegasx
tegas sign report.tegasx --as budi@client.example --timestamp-url http://tsa.vendor.example -o budi.tegasx
tegas verify budi.tegasx --root-timestamp tsa-root.der
```

`seal`, `sign` and `reject` take `--timestamp-url`. Use the address of an authority that you choose.

**Tested only with a fake authority made in the tests.** No real time stamp authority has been tried.

## What is sent

A SHA-256 hash, over HTTP or HTTPS (RFC 3161 section 3.4). Not the document, not your email. The authority does see your network address and the time. No redirect is followed. The address must need no login, and one with a user or password in it is refused.

## If it fails

The login is already done, so the signature is written **without** a time stamp. The command says `NO TIME STAMP` and ends with exit code 3. A time stamp cannot be added later by this command. A stamp is refused if it is for another hash, or its time does not fit the login.

## What an authority must support

- The signed attribute `signingCertificateV2`, or the older `signingCertificate`.
- Signatures with RSA of 2048 to 4096 bits, or with P-256, and SHA-256, SHA-384 or SHA-512 (P-256 with SHA-256 only).

## Trust

Tegas has no built-in root for time stamps. You supply it when you verify, as one DER certificate:

```sh
openssl x509 -in tsa-root.pem -outform der -out tsa-root.der
```

Get the root from the authority in a way that you trust. Without it, `verify` reports S4009 (exit code 3): the signature still counts, the time stamp does not. Revocation is not checked.
