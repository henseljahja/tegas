# Provider keys

`provider-keys.json` is a key list in the form of [`spec/SEAL.md`](../spec/SEAL.md), section 8. A daily job looks at the public keys of Google and updates it. `first-seen` and `last-seen` say when the job saw a key. Old keys are never removed.

To use it:

```sh
tegas keys import keys/provider-keys.json --from published
```

Limits:

- The list cannot cover keys from before its first entry.
- A login is confirmed only up to 24 hours after `last-seen`. If the job stops, the list stops covering new signatures.
- It is only as honest as this repository and the job that writes it.
- Signatures are previews.

## Microsoft is not here

`SEAL.md` looks up a key by the exact issuer of one tenant, `https://login.microsoftonline.com/TENANT/v2.0`. Microsoft's common endpoint names its issuer as a pattern with `{tenantid}` in it. That is not an issuer in the sense of the spec, so its keys cannot be recorded here. Use `tegas keys fetch ISSUER` for your own tenant.
