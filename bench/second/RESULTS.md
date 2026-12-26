# Results of the second AI writing test

Run on 2026-12-27. 48 documents, one for each session: 8 tasks, 3 arms, 2 models, 1 run. None is missing.

| Errors | A: Markdown | C1: Tegas, old guide | C2: Tegas, new guide |
|---|---|---|---|
| Haiku 5.5 | 24 | 20 | 2 |
| Sonnet 5.6 | 9 | 3 | 0 |
| **All** | **33** | **23** | **2** |
| Documents with an error, of 16 | 9 | 4 | 2 |

- **Rule 1, the new guide lowers the errors of Tegas: yes.** 2 against 23. It has fewer errors on 4 tasks, more on 1, and the same on 3. Without tasks 04 and 05 it is 2 against 22.
- **Rule 2, no more errors than Markdown: yes.** 2 against 33, so it also halved them.

This does not show that Tegas makes AI more accurate. Read why before you quote a number.

## Why the numbers look larger than they are

- **One mistake counts many times.** In task 08 the brief corrects the rent near its end. Haiku missed that once in A and once in C1, and each wrong payment is an error: 17 of the 33, and 18 of the 23. Without task 08 the sums are A 15, C1 5, C2 1. Both rules still say yes.
- **The scorer is hard on Markdown tables.** In 3 documents of A, 10 of the errors are bold rows that only name a group of lines. They are not wrong facts. The scorer was fixed before the run, so they stay in the sums.
- **An error that the two Tegas arms share with Markdown** is half of the total in task 05, USD 14224. It follows from the brief, but the scorer does not know a half. It counts 2 in A and 1 in C1.
- **The author of the new guide knew the errors of the first test** and wrote the briefs too. This favours C2.
- **One run, two models of one maker, 16 documents for each arm.** Only a large difference can show here, and nobody outside the project has repeated it.

## The two errors of the new guide

Both are of Haiku, and both are a gap in the brief that the document does not name: a test that passed without a file (06), and how disputes are settled (08).

## What went against the plan

Each session was told to stay in its folder. The logs of all 48 were searched for paths outside it. Two sessions of C2 named a path in this repository: one listed a file that is not there (Haiku, 02), and one listed the folder and opened a profile file with the output thrown away (Sonnet, 06). Neither saw any content. The keys were not opened.

## Files

- [`results/`](results) holds the 48 documents and [`scores.json`](scores.json) each error. The session logs are not published.
- The models were `claude-haiku-5-5` and `claude-sonnet-5-6`, at medium effort, in Claude Code, with the prompt of the [plan](README.md).
- The program was built by CI from commit `e0ad20f` for macOS arm64. Its SHA-256 is `be0808da4a13f482b3f8aa3e4a36bd3d68e5327fed3d4c0c9998b506cfdeed5f`.

```sh
python3 bench/second/run.py score bench/second/results
```
