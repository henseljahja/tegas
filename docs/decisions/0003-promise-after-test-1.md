# 0003: The promise after stop test 1

Date: 2026-12-24. Decided by the project owner.

## What happened

[Stop test 1](../../bench/RESULTS.md) asked whether Tegas helps AI write documents with fewer errors. It failed. Plain Markdown had 33 errors, JSON with a checker had 5, and Tegas had 40. Without two swapped files the numbers are 2, 5 and 9, which also fails.

The design says that a fail stops the project until the owner decides.

## Decision

Finish the build, and change the promise.

- Dropped: "AI makes fewer mistakes with Tegas".
- Kept: "one checked source for every output, which people can sign".

## What this means

- No page, help text or description may claim that Tegas makes AI more accurate, unless a later test shows it.
- The failed result stays published and is named in the README.
- The other stop tests stay as they are. Signatures stay previews until those pass.
