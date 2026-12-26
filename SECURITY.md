# Security

Tegas is early work. Signatures are previews. Do not use them for real sign-offs. No outside security review has been done.

## Report a problem in private

Use GitHub security advisories: open the **Security** tab of this repository and choose **Report a vulnerability**, or go to <https://github.com/straventa/tegas/security/advisories/new>.

If there is no such button, private reporting is not switched on yet. Open a public issue that only asks for a private way to reach the maintainer, with nothing about the problem in it.

Otherwise do not open a public issue for a security problem. Do not put real tokens, keys or documents of real people in a report. Made-up examples are enough.

Say what you did, what happened, what you expected, and which version or commit you used. There is no promised answer time and no bounty.

## Check a downloaded program

```sh
gh attestation verify FILE --repo straventa/tegas
```

It confirms that this repository's release workflow built the file: a program, a wheel or the npm package file of a release. The SHA-256 sums beside a release only catch a damaged download, and `install.sh` checks only those.

## What counts

- A file that passes `verify` but should not, or the other way round.
- A document that shows different content from what was signed.
- A crash, hang or very large memory use on a malformed file.
- A token, secret or private path that is written where others can read it.
- A weakness in the build or release jobs of this repository.
