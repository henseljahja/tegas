# Check documents on every pull request

GitHub checks every `.tegas` file of your repository for each pull request. Without GitHub, a hook checks your files before each commit. It takes 10 minutes.

Install Tegas first: see [Install](../../README.md#install).

## 1. Add the workflow

Save this as `.github/workflows/tegas.yml` in your repository:

```yaml
name: Check documents
on: pull_request
permissions:
  contents: read
jobs:
  tegas:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - uses: straventa/tegas@v0.2.0
```

The action downloads the released program of its own version, checks its SHA-256 and runs `tegas check`. It marks each problem with its file and line in the pull request. It needs release v0.2.0 of Tegas.

By default it checks `**/*.tegas`, which is every `.tegas` file. To check fewer files, give `files`: Git patterns, one on each line. The job fails if no file matches.

```yaml
      - uses: straventa/tegas@v0.2.0
        with:
          files: "docs/**/*.tegas"
```

Commit the file and open a pull request. The job `tegas` shows in its list of checks.

## 2. Read an error

Here `tegas check` runs on a computer. The action shows the same messages in the form of GitHub. Run this in the folder of your clone of Tegas. It makes a small repository with one right and one wrong contract:

```sh
mkdir -p my-repo/docs
cp conformance/samples/contract-software-en.tegas my-repo/docs/good.tegas
sed '/\[Total\]/s/USD 48000/USD 49000/' my-repo/docs/good.tegas > my-repo/docs/wrong.tegas
cd my-repo
tegas check docs/*.tegas
```

```text
docs/good.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
docs/wrong.tegas:47:44: error T1602: The rows add up to USD 48000, but the cell says USD 49000. Check the rows and the total.
docs/wrong.tegas:47:44: error T2013: The total is not the same as `value`. Make the total and the front matter value the same.
docs/wrong.tegas: 2 errors. 0 warnings.
```

Each error names the file, the line, the column and a code. The command ends with status 1, so the check of the pull request fails. [Rules](../../spec/RULES.md) lists the codes.

## 3. A hook without GitHub

A Git hook runs on your computer before each commit. These commands write one only if you have none:

```sh
git init -q
if [ -e .git/hooks/pre-commit ]; then
  echo "You have a pre-commit hook already. It was not changed."
else
  cat > .git/hooks/pre-commit <<'END'
#!/bin/sh
git diff --cached -z --name-only --diff-filter=ACMR -- '*.tegas' |
  xargs -0 sh -c 'if [ $# -gt 0 ]; then tegas check "$@"; fi' sh
END
  chmod +x .git/hooks/pre-commit
fi
```

If you have a hook already, add the `git diff` command (its two lines) to it yourself, before any `exit` or `exec` line, and make the hook fail when the command fails. A hook in another language must run it through `sh`. If you set `core.hooksPath`, Git reads the hooks from that folder, not from `.git/hooks`.

Now try to commit both files:

```sh
git add docs
git commit -q -m "Add contracts" || echo "The commit was refused."
```

```text
docs/good.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
docs/wrong.tegas:47:44: error T1602: The rows add up to USD 48000, but the cell says USD 49000. Check the rows and the total.
docs/wrong.tegas:47:44: error T2013: The total is not the same as `value`. Make the total and the front matter value the same.
docs/wrong.tegas: 2 errors. 0 warnings.
The commit was refused.
```

Fix the file and commit again:

```sh
cp docs/good.tegas docs/wrong.tegas
git add docs
git commit -q -m "Add contracts"
```

```text
docs/good.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
docs/wrong.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
```

The hook checks the files as they are on disk, not only the part that you staged. Each person must add the hook to their own clone, and can skip it with `git commit --no-verify`.
