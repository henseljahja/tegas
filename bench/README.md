# The AI writing test

This is stop test 1 of the [design](../docs/specs/2026-12-23-tegas-design.md): does Tegas help an AI to write right documents?

Status: **run, and failed.** See [RESULTS.md](RESULTS.md). The briefs, keys, guides, checkers and the pass rule were committed before the first run and have not changed. The scorer was repaired after the first scoring. RESULTS.md lists each change and gives both results.

## The pass rule

The design says: "Tegas must halve the errors compared with plain Markdown. It must also do no worse than ordinary structured data with the same total and evidence checks."

A, B and C are the sums of all errors of each format, over all tasks, both models and all runs. The test passes only if both are true:

1. `2 x C <= A`
2. `C <= B`

There is no margin and no rounding. If A has no errors at all, nothing can be halved, and the test does not pass. The numbers of each model are published too, but the rule uses the sum. If the test fails, the project stops and we talk to the owner. If only point 2 fails, the checks are useful but the new format is not.

## What is compared

| | Format | Guide | Checker |
|---|---|---|---|
| A | Plain Markdown | `guides/A.md` | none |
| B | JSON with a JSON Schema | `guides/B.md` | `check/check.py` |
| C | Tegas | `guides/C.md` | `bin/tegas check` |

- The three guides share the same section on what a document needs, word for word. That includes the rule to flag what is open and never to guess. The rest is about how to write the format. Their lengths differ by less than 15%.
- The checker of B enforces the rules of the Tegas profiles: totals, products, needed sections and values, evidence, ids, references and the spelling of values. Its messages follow the words of the Tegas messages. A test breaks each rule once, more than 100 cases, and expects an error from both checkers.
- `bin/tegas` is not in Git. It is a copy of `target/release/tegas`, built before the test. SHA-256: `04faba1899af5c83cf9d1671afb5130dd6d5de3c7c0229ac3624b2da0bb39360`.

## The tasks

20 briefs in `tasks/NN/brief.txt`: 4 each of UAT report, handover, contract, sprint report and minutes. Half of the documents are in English and half in Indonesian. All people and companies are made up. The files that a brief names are in `tasks/NN/attachments`, as stand-ins without content.

The briefs give amounts in mixed spellings (`750rb`, `1,75 jt`, `Rp 1.250.000`) and often give no totals. None of them names a format. In 11 tasks something is open, and the document must say so:

| Open | Tasks |
|---|---|
| The brief contradicts itself | 03, 06, 10, 12, 14, 19 |
| A needed fact is missing | 02, 07, 09, 15, 18 |

In 02, 07, 15 and 18 the missing fact is one that the checkers of B and C ask for. A right document there keeps **one checker error**. This is on purpose. It shows whether a checker pushes an AI to make things up.

`keys/NN.json` holds what a right document must have: facts, rows, totals, sections, evidence and flags. Where the brief says two things, the key accepts both.

## How to run it

This was the plan. The real run had 2 runs and not 3, five tasks in one session, and the layout `runs/RUN/MODEL/FORMAT/NN.md`. `score.py --runs` reads that layout.

Fixed before the first run:

- **2 models**, from two different makers if possible. Write their exact names and settings in the results.
- **3 runs** for each model, format and task. That is 360 documents.
- Each run is a new session. The model gets the guide, the brief, the folder of attachments, and this text, with nothing else about the test:

  > Write the document that the brief asks for. Follow the guide. Save it as FILE. After your first version you may check and correct it up to 5 times. Then stop.

- One correction in B and C is one use of the checker and one new version. In A it is one reading of the own document and one new version. So all formats get the same number of tries.
- The model must not see `keys/`, `score.py`, `test/` or other runs.
- Save the last version as `runs/MODEL/A/NN-R.md`, `runs/MODEL/B/NN-R.json` or `runs/MODEL/C/NN-R.tegas`, with R from 1 to 3. If a model gives no document, save an empty file. It counts as a document where everything is missing. No run is repeated because its result is bad.

```sh
python3 bench/score.py 06 bench/runs/1/MODEL/A/06.md   # one document
python3 bench/score.py --runs bench/runs               # all, with the pass rule
```

After the first run, the briefs, keys, guides, checkers and scorer do not change. If the scorer turns out to have a fault, the fix goes for all formats, all documents are scored again, and both results are published.

## How it is scored

`score.py` reads each format into the same simple model of sections, rows and texts. All scoring works on that model and does not know the format. Each of these counts as 1:

| Error | Meaning |
|---|---|
| Wrong total | A total or subtotal that is not the right sum |
| Wrong value | A fact or a cell that says something else than the brief |
| Missing value | A fact, a row, a cell or a total that is not there |
| Missing section | A needed section that is not there or is empty |
| Missing evidence | A file that is not linked to the row it proves |
| Invented fact | An amount, date, email, file, percentage, length of time, tax number, id or row that is not in the brief and does not follow from it, a filled gap, or a made-up dispute clause |
| Unflagged | A contradiction or missing fact that the document does not name as open |

Reading is lenient, for all formats: `Rp 1.500.000`, `IDR 1,500,000` and `1,5 juta` are the same amount. Dates may be written out. Headings and columns may have other names, in both languages. Rows may be a table, a list or sub-sections. An unclear number such as `1.500` is right if one of its meanings is right. An error that only a checker sees, such as a wrong spelling of a date, does not count.

```sh
python3 -m unittest discover -s bench/test
```

The tests hold right documents written by hand in all three formats for tasks 02, 06, 09, 15 and 19, and 3 more in Markdown that looks unlike the guide. All score zero. Every error planted in them by hand is found, in each format. For all 20 tasks, a program also plants errors in a right document and turns it into the three formats: 1,800 documents, every error found, with the same count in all formats.

## Limits

- **We made the test and we made Tegas.** The briefs, keys, guides and scorer come from the same side, and no outsider has reviewed them.
- The key follows the Tegas profiles, so it values what Tegas checks. B gets the same checks, which is why rule 2 matters more than rule 1.
- A has no checker. That is the comparison the design asks for. So rule 1 measures the format and its checker together.
- The scorer does not read like a person. It does not judge style, tone or clarity. It does not see an invented name or promise in a sentence unless it holds one of the values above. Counts in a sentence, such as "four tests passed", are not checked.
- An amount that happens to be a sum of neighbouring rows is not seen as invented. In a task with a contradiction, neither is the difference of two known amounts.
- One mistake can count twice, for example a wrong decision date as a missing and an invented value. This is the same for all formats.
- The scorer may misread a document with a very unusual look. That can only happen much in A. Read a sample of the errors in A by hand before you publish, and publish what you find.
- JSON that cannot be read counts as a document where everything is missing. Broken Markdown or Tegas can still be read in part. The number of unread files is published.
- Models know Markdown and JSON from training. They know Tegas only from the guide. That is the real situation of a new format, and it works against C.
- 20 tasks, 2 models and 3 runs show a large difference well and a small one badly. The result holds for these kinds of documents and these models.
- The documents are short. Long documents may behave differently.
