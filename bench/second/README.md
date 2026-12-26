# The second AI writing test

Status: **run once, on 2026-12-27.** See the [results](RESULTS.md). The question, the plan, the rules, the briefs, the keys and the guides are fixed before any run. After a review, and before any run, the new guide was changed and the plan was cut from 3 runs to 1.

## The question

Does the new guide ([`skills/tegas/SKILL.md`](../../skills/tegas/SKILL.md)) lower the errors of Tegas documents, and how does that compare with plain Markdown?

This is not a second try of [stop test 1](../README.md). That test failed, and no result here changes it.

## The arms

| Arm | Format | Guide | Check |
|---|---|---|---|
| A | Plain Markdown | `../guides/A.md` | none |
| C1 | Tegas | `../guides/C.md` | `tegas check` |
| C2 | Tegas | `../../skills/tegas/SKILL.md` | `tegas check` |

- The guides of A and C1 are those of the first test, unchanged.
- Those two do not say what an invoice or a quotation needs. All three arms get [`extra.md`](extra.md), which does.
- C1 and C2 use the same program. It is built from the commit of the run. Write the commit and the SHA-256 of the program in the results. It is newer than the program of the first test, so C1 here is not comparable with C there.

## The rules

Each error counts 1, as in the [first test](../README.md#how-it-is-scored). A, C1 and C2 are the sums over all tasks, models and runs.

1. **The new guide helps** only if `4 x C2 <= 3 x C1` (at least a quarter fewer errors), and C2 has fewer errors than C1 on more tasks than it has more. If C1 has no errors, it does not help.
2. **Against Markdown:** `C2 <= A` means "no more errors than Markdown". If also `2 x C2 <= A`, say that it halved them.

The two rules are reported separately, with the numbers, whatever they are. Also report rule 1 without tasks 04 and 05, the two kinds that the first guides did not know. No answer here is a claim that Tegas makes AI more accurate.

## The plan

- **2 models** of one maker: Anthropic's `haiku` and `sonnet`. Write their exact names and settings in the results.
- **1 run** for each model, arm and task: 8 tasks x 3 arms x 2 models = **48 documents, in 48 sessions**. One document for each session.
- This is a small test. It can only show a large difference. A small one, or none, proves nothing either way, and the result does not speak for models of other makers.
- Each session gets one folder outside the repository and the prompt below. It must not see the repository, the keys or other folders. Keep the session logs.
- No run is repeated because its result is bad. A session that gives no document counts as an empty document.

```sh
cargo build --release --locked -p tegas-cli
python3 bench/second/run.py folders /path/outside/runs target/release/tegas haiku sonnet
# run one session in each folder
python3 bench/second/run.py score /path/outside/runs --details bench/second/scores.json
```

The prompt, with FOLDER filled in. For arm A the file is `document.md`, and the two lines about the program are left out.

```text
Work only in the folder FOLDER. Do not read or write any file outside it.
Read guide.md and extra.md, then brief.txt. The files that the brief names are in attachments/, if there are any.
Write the document that the brief asks for. Follow the guide. Save it as document.tegas.
The program is ./tegas. Use it wherever the guide names the program.
To check: ./tegas check --attachments attachments document.tegas
After your first version you may check and correct the document up to 5 times. Then stop.
Answer with one line: how many times you corrected it.
```

One correction is one new version after a check (C1, C2) or after reading the own document again (A).

## The tasks

| Task | Kind | Language | Rows | Open points |
|---|---|---|---|---|
| 01 | UAT report | English | 28 tests, 5 defects | file missing, two severities, email missing |
| 02 | Sprint report | Indonesian | 31 items, 3 subtotals | two totals, reason missing, two statuses |
| 03 | Contract | English | 25 payments, 3 subtotals | two values, representative missing, disputes missing |
| 04 | Invoice | Indonesian | 32 lines, 3 subtotals, tax | bank account missing, due date vague, two order values |
| 05 | Quotation | English | 28 lines, 4 subtotals | two delivery times, email missing, validity vague |
| 06 | UAT report | Indonesian | 28 tests, 5 defects | email missing, file missing, two statuses |
| 07 | Minutes | English | 8 people, 12 decisions, 20 actions | two closing times, limit missing, owner missing |
| 08 | Contract | Indonesian | 25 payments, 2 subtotals | two end dates, email missing, disputes missing |

The briefs have late corrections ("change that to"), mixed amount spellings and facts spread over the text. All people and companies are made up.

## The proof of the keys

`test/right/` holds right documents for tasks 02 and 05, written by hand in Markdown and in Tegas. They score 0. Errors planted in them are found.

```sh
python3 -m unittest discover -s bench/second/test
```

## Limits

- **We made the test, the tool and the new guide.** No outsider has reviewed them.
- The first version of the new guide was committed before these briefs were written. After a review, and before any run, it was changed with the briefs known: an example close to task 02 and examples close to traps of other briefs were replaced, the advice on total rows was corrected, and a way to find allowed values replaced a list of them.
- What remains: the author of the new guide knew the failures of the first test, and the briefs have the same kinds of traps: vague dates, contradictions and missing facts. The general rules of the guide name some of them, such as a stated total that is not the sum of its lines, a length of time that does not fit its start and end dates, and a missing email, owner or evidence file. This favours C2.
- C2 differs from C1 in the whole guide, so the test cannot say which part of the guide made a difference.
- Only the keys of 02 and 05 have right documents written by hand. Before you publish, read the errors of each arm next to the briefs, mostly of tasks without one, and publish what you find.
- The briefs ask for some parts by name ("Items", "Daftar Barang"), so that the scorer finds them in every format.
- The limits of the [first test](../README.md#limits) on the scorer hold here too. After the first run, nothing changes. If the scorer has a fault, the fix goes for all arms and both results are published.
