# Time stamps

A time stamp from a time stamp authority (RFC 3161) says that a signature was there at some time. It is optional. The rules are in [SEAL.md, section 9](../spec/SEAL.md).

```sh
tegas seal report.tegas --author 'Hana <hana@vendor.example>' \
  --signer 'Budi <budi@client.example>' --timestamp-url http://tsa.vendor.example -o report.tegasx
tegas sign report.tegasx --as budi@client.example --timestamp-url http://tsa.vendor.example -o budi.tegasx
tegas verify budi.tegasx --root-timestamp tsa-root.der
```

`seal`, `sign` and `reject` take `--timestamp-url`. Use the address of an authority that you choose.

**Tried with two real authorities on 2026-12-25**, both for a made-up sample signed with the fake login provider of the tests. One stamp of each was confirmed by `verify`:

| Authority | Address | Root that it publishes |
|---|---|---|
| DigiCert | `http://timestamp.digicert.com` | <https://cacerts.digicert.com/DigiCertTrustedRootG4.crt> (DER; the same bytes as the root in the macOS system store) |
| freeTSA | `https://freetsa.org/tsr` | <https://freetsa.org/files/cacert.pem> (PEM; not in the macOS system store) |

Other authorities were not tried. All other tests use a fake authority or recorded answers, without the network.

## What is sent

A SHA-256 hash, over HTTP or HTTPS (RFC 3161 section 3.4). Not the document, not your email. The authority does see your network address and the time. No redirect is followed. With `--ca-file`, an `https` authority is checked against the certificates in that file only. The address must need no login, and one with a user or password in it is refused.

## If it fails

The login is already done, so the signature is written **without** a time stamp. The command says `NO TIME STAMP` and ends with exit code 3. A time stamp cannot be added later by this command. A stamp is refused if it is for another hash, or its time does not fit the login.

## What an authority must support

- The signed attribute `signingCertificateV2`, or the older `signingCertificate`.
- Signatures with RSA of 2048 to 4096 bits and SHA-256, SHA-384 or SHA-512, with P-256 and SHA-256, or with P-384 and SHA-384 or SHA-512.

## Trust

Tegas has no built-in root for time stamps. You supply it when you verify, as one DER certificate:

```sh
openssl x509 -in tsa-root.pem -outform der -out tsa-root.der
```

Get the root from the authority in a way that you trust. Without it, `verify` reports S4009 (exit code 3): the signature still counts, the time stamp does not. Revocation is not checked.
