# e-Meterai

`tegas stamp` sends a final PDF to your own stamping provider and checks what comes back.

**Not tested with a real provider.** It has been tested only against a fake service on one computer. Tegas makes no claim that a stamp made this way is valid. Ask your provider and your lawyer.

## There is no provider adapter

Tegas ships no adapter for a named provider. On 2026-12-24 we could not read the full request, response and error details of one without an account:

- [VIDA](https://docs.vida.id/identity-stack/sign/introduction/product-use-case/integrate-e-meterai-stamping-to-your-web-app): the page forwards to a GitBook sign-in.
- [Mekari Sign](https://mekarisign.com/en/features/emeterai-api): the public page describes the product, and no API reference was found that could be read.

Nothing is guessed. Instead you give Tegas a program of your own that calls your provider.

## Use

```sh
tegas stamp final.pdf signed.tegasx -o stamped.pdf \
  --program ./my-stamp --provider-name 'Your Provider (provider.example)' --yes
```

`--force` only lets the output file be replaced. It never pays again.

Before anything is sent, the PDF must be the final PDF of the sealed file and pass the check. The command then says who gets the PDF. **The provider sees the whole content.** Without `--yes` nothing is sent. `--provider-name` is your own statement: Tegas cannot see where your program sends the file.

## Your program

| | |
|---|---|
| Called as | `PROGRAM PDF_PATH`, once. The path is a private copy |
| Request id | environment variable `TEGAS_REQUEST_ID`, 32 hex digits |
| Keys | your own environment variables. Tegas does not read, print or keep them |
| Success | print the path of the stamped PDF, a plain file and not `-`, as the only line on standard output, and exit 0 |
| Nothing stamped and nothing charged | exit 10. Use it only when you are sure |
| Anything else | unknown result |

Standard error goes to your terminal as it is. Do not write keys there, nor on standard output: Tegas does not repeat what your program prints there, but keeps it in `answer.txt` in the temporary folder after an unknown result. The program has `--timeout` seconds (default 300, at least 1). Then Tegas stops it. On macOS and Linux it stops the whole process group, so also the programs that yours started, except one that moved to a group of its own. On Windows it stops only your program, and what it started keeps running: check for that yourself before you try again. On macOS and Linux your program runs in a group of its own, so Ctrl-C in the terminal stops Tegas but not your program, and your program cannot ask a question on the terminal.

A shape for it, with every provider detail left to you:

```sh
#!/bin/sh
# $1 is the PDF. Call your provider here, as its own documentation says, once,
# with "$TEGAS_REQUEST_ID" as your reference if the provider takes one.
# Then save the answer and print its path:
#   echo "$1.stamped.pdf"
exit 10   # nothing was sent
```

## Money and unknown results

Tegas does not send a request again by itself. Before anything is sent it makes a record in the `stamps` folder of your home folder (`~/.config/tegas`, or `--home`), named after the SHA-256 of the final PDF. It holds the request id, the state (`sent`, `unknown` or `stamped`) and the output path. It stays after a success and after an unknown result. It is removed only when nothing was sent or your program said that nothing was charged.

While there is a record, `tegas stamp` sends nothing for the same PDF, under any output name. To pay again, on purpose, name the earlier request: `--pay-again REQUEST_ID`.

The record is only on this computer and in this home folder. A run with another home folder, on another computer or by another person does not see it.

If the program fails, stops too late or prints something that is not the path of a PDF, the result is **unknown**: you may have been charged. Tegas prints the request id and also keeps:

- `stamped.pdf.request`, which holds the request id. While it is there, `tegas stamp` with the same output name sends nothing;
- a folder `tegas-stamp-ID` in the temporary folder of the computer, with the PDF copy and what your program wrote.

Ask your provider about the request id. Then delete both. If you must send the PDF again, add `--pay-again` with that id.

## The check afterwards

The stamped PDF is always written, because it was paid for. Then Tegas says:

- whether the bytes of the PDF before stamping are intact. A stamp added as a PDF update keeps them. A provider that rewrites the file does not, and then the result fails (exit code 1);
- the answer of `tegas verify` for the stamped PDF and the sealed file.

What a stamp adds cannot be confirmed as page content, so the answer is at best "not confirmed" (S7005, exit code 3). The sealed file stays the record. `--root-emeterai FILE` gives a root certificate (DER) that you trust for the stamp. See [SEAL.md](../spec/SEAL.md), sections 12.2 and 12.3. The search for stamps can miss one, and the words it looks for have not been compared with real stamps.
