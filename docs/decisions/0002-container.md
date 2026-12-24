# 0002: Container of the sealed file

Date: 2026-12-24
Status: **zip for now, PDF still open**

## Decision

Build the sealed file as a zip with fixed contents and the ending `.tegasx`, as `spec/SEAL.md` section 2 says. Keep every signature marked "preview" until the open question below is settled.

The files are stored without compression. Screenshots and PDFs hardly get smaller, a stored file cannot grow when it is opened, and any program can write the same bytes.

## Why PDF is still open

The design asks for a test with people before the choice is final. It has not happened.

- Android Chrome does not let a web page share a zip file, but it allows PDF. A phone does not know how to open `.tegasx`.
- A normal PDF opens everywhere. It could show the document, say where to sign, and carry the other files as attachments.

PDF is chosen only if both of these are shown to work:

1. `verify` can prove that the pages a reader sees are exactly the signed pages. PDF readers accept changes added behind the end of a file, and they repair broken files in different ways.
2. The attachments get rules as strict as the zip rules.

Neither has been tried. Nobody outside the project has tried either form on a phone.

## What a change would cost

The statement, the record, the login nonce and the signature files are the same in both. Only the container code and section 2 of `SEAL.md` would change. Files signed as preview would have to be made again.

The ending `.tegasx` is a proposal too. The owner has also used `.tegas.seal`. Settle it before the first public release.
