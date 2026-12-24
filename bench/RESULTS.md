# Results of the AI writing test

**The test fails.** Tegas (C) has 40 errors, plain Markdown (A) has 33 and JSON with a checker (B) has 5. The [rule](README.md#the-pass-rule) needs both points, and neither is met:

| Rule | Needed | Found | Met |
|---|---|---|---|
| At least half the errors of A gone | 2 x C <= A | 80 <= 33 | **no** |
| No worse than B | C <= B | 40 <= 5 | **no** |

Tegas did not halve the errors of Markdown. It had more. The design says that the project then stops and we talk to the owner.

Most errors of A and C come from one accident, two swapped files (see below). Without it the numbers are A 2, B 5, C 9, and the test fails as well. No reading of the data that we tried makes it pass.

## What was run

- 20 tasks, 3 formats, 2 models, 2 runs: 240 documents. All 240 files are there. None is missing, and every JSON file could be read.
- Models: the folders are named `haiku` and `sonnet`. The exact versions and settings were not recorded with the outputs.
- 48 writers made the documents, each one a session with five tasks.

The run differs from the plan in the README, which was fixed earlier:

| Plan | What was done |
|---|---|
| 3 runs, 360 documents | 2 runs, 240 documents |
| A new session for each document | One session for five tasks |
| Two makers if possible | Two models from one maker |

The scoring step got only the finished files. It did not check how many correction rounds each writer used, or what each writer could see.

## Errors by format, model and kind

These are the numbers after the scorer was repaired. Each cell with a model is 40 documents.

| Format | Model | Wrong total | Wrong value | Missing value | Missing section | Missing evidence | Invented fact | Unflagged | All |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| A Markdown | haiku | 2 | 2 | 23 | 0 | 0 | 5 | 1 | 33 |
| A Markdown | sonnet | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |
| **A** | **both** | 2 | 2 | 23 | 0 | 0 | 5 | 1 | **33** |
| B JSON | haiku | 0 | 0 | 0 | 2 | 0 | 0 | 0 | 2 |
| B JSON | sonnet | 0 | 0 | 1 | 2 | 0 | 0 | 0 | 3 |
| **B** | **both** | 0 | 0 | 1 | 4 | 0 | 0 | 0 | **5** |
| C Tegas | haiku | 2 | 4 | 24 | 1 | 0 | 5 | 2 | 38 |
| C Tegas | sonnet | 0 | 0 | 0 | 2 | 0 | 0 | 0 | 2 |
| **C** | **both** | 2 | 4 | 24 | 3 | 0 | 5 | 2 | **40** |

Documents with at least one error, of 80: A 4, B 5, C 11.

## Spread between the runs

| Format | Model | Run 1 | Run 2 |
|---|---|---:|---:|
| A | haiku | 32 | 1 |
| A | sonnet | 0 | 0 |
| B | haiku | 1 | 1 |
| B | sonnet | 1 | 2 |
| C | haiku | 35 | 3 |
| C | sonnet | 1 | 1 |
| **A** | **both** | 32 | 1 |
| **B** | **both** | 2 | 3 |
| **C** | **both** | 36 | 4 |

The large difference in A and C is the accident below. With the files put back, the runs are A 1 and 1, B 2 and 3, C 5 and 4. The test fails in each run alone, in both ways of counting.

## The two swapped files

In run 1 of haiku, the documents of tasks 13 and 14 are swapped, in A and also in C: `13` holds the report of task 14, and the other way round. The scorer compares a file with the task in its name, so it counts 31 errors in A and 31 in C. B is not affected. We do not know if the models or the setup made the swap.

The four documents have no errors when they are scored against the task that they really answer. We keep the 62 errors in the main result, because a file with the wrong content is a failure and the rule has no exception. Without the swap:

| | A | B | C |
|---|---:|---:|---:|
| Main result | 33 | 5 | 40 |
| Swapped files put back | 2 | 5 | 9 |

## Where the other errors are

| Task | What went wrong | A | B | C |
|---|---|---:|---:|---:|
| 09 | The section on disputes is missing (B) or empty (C). The brief gives no rule on disputes, and all these documents say so under the open questions | 0 | 4 | 3 |
| 15 | The total of the points is left empty, because one item has no points. The open questions give the sum of 18 | 2 | 1 | 1 |
| 17, 20 | The brief says "before 18 December" or "before 18 January". The document writes the 17th, or leaves the date empty | 0 | 0 | 4 |
| 12 | The contract says 6 months and an end on 31 July, and does not say that these do not fit | 0 | 0 | 1 |

What this shows:

- In these outputs only C has the errors of tasks 17 and 20, always with haiku. The due date is a typed cell. All 8 Markdown documents kept the word "before" with the 18th, and all 8 JSON documents put the 18th. Tegas with sonnet put the 18th too, and kept the words in the action. This looks like a cost of typed values, but four cases do not prove it.
- The Tegas checker accepts an empty section. It gave no error for the empty section on disputes, and none for the two dates of the 17th.
- The unflagged contradiction in task 12 is the most serious error of the nine. The checker cannot see it.
- Outside the swapped files, no format had a wrong sum. The checks on totals, which are the main promise of Tegas, had nothing to catch here. The models did the sums right in plain Markdown too.
- The errors of tasks 09, 15, 17 and 20 can be debated. Some readers would accept all of these documents. If none of them counts and the files are put back, one error is left, in C, and none in A or B. The test would still fail.

## Check of the scorer by hand

We read 48 of the 240 documents next to their briefs, from every format and model: A 17 (haiku 10, sonnet 7), B 11 (haiku 6, sonnet 5), C 20 (haiku 14, sonnet 6). Every document in which the first scoring found an error was either read or has the same error as one that was read. The sample is not random. It has more documents with errors.

We found no error that the scorer had missed. It had counted 9 errors wrongly: 7 in A and 2 in C.

### What we changed after we saw the results

The scorer was changed after the first scoring. All changes are in the common part, so they hold for A, B and C alike. Then all 240 documents were scored again.

| Change | Errors gone |
|---|---|
| The Indonesian heading "Penyerahan" is a section of deliverables | A 2 |
| The Indonesian heading "Penghentian" is a section on termination | A 1 |
| A value in a sentence that names the row by its role counts for that row ("NPWP of the Customer: ...") | A 2 |
| A day that is a known day plus or minus a number of days in the brief is not invented (90 days before 31 May 2027 is 2 March 2027) | A 2 |
| An open question may name a row by its id ("the due date of A-03"). Used for missing facts only | C 1 |
| A date that is already counted as a wrong value is not counted again as invented. This was meant to work before, but failed for months with one digit | C 1 |

| | A | B | C | Result |
|---|---:|---:|---:|---|
| First scoring | 40 | 5 | 42 | fails |
| After the changes | 33 | 5 | 40 | fails |

The changes help A more than C. No new error appeared. Two new tests hold these cases, each with a real error next to it that must still count. The briefs, keys, guides and checkers did not change, so we did not repair the debatable cases of tasks 09, 15, 17 and 20.

Before the first scoring, one more thing changed: the part that walks through the folders now reads `RUN/MODEL/FORMAT/TASK`, expects 2 runs and lists missing files. That does not touch how a document is scored.

## Limits

- **Few tasks.** 20 short briefs and 2 runs. Outside the swap there are only 16 errors in 240 documents, so the order of A, B and C there can be chance. The test does not show that Markdown is better than Tegas. It shows that Tegas did not reach its goal.
- **The tasks were too easy for these models.** With almost no errors in plain Markdown, there was little to halve. Longer documents may behave differently. We did not test that.
- **The same maker made the tasks, the keys, the scorer and the tool.** No outsider has reviewed them. The same side also did the check by hand and changed the scorer after it saw the results.
- **Five tasks were written in one session.** The documents of a session are not independent, and one task can influence the next. The swapped files are an example of what can go wrong.
- **Two models from one maker.** The result says nothing about other models.
- Two runs show the spread badly.
- The scorer does not judge style, and it does not see an invented name or promise in a sentence. We read 48 documents, not all 240.
- The other limits are in the [README](README.md#limits).

## Files

- `results/outputs.tar.gz`: the 240 documents as the models left them.
- `results/scores-first.json`: every error of the first scoring.
- `results/scores.json`: every error after the changes.

To repeat the scoring:

```sh
mkdir -p /tmp/tegas-outputs
tar xzf bench/results/outputs.tar.gz -C /tmp/tegas-outputs
python3 bench/score.py --runs /tmp/tegas-outputs/runs
```
