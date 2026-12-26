#!/usr/bin/env bash
# Runs `tegas check` for action.yml on the files that match the patterns of
# FILES, and shows each problem on its line of the pull request.
set -euo pipefail
tegas=${TEGAS_BIN:?}/tegas

# Escapes the text of a workflow command.
escape() {
  local text=${1//'%'/%25}
  text=${text//$'\r'/%0D}
  printf '%s' "${text//$'\n'/%0A}"
}
fail() {
  echo "::error::$(escape "$2")"
  exit "$1"
}

git rev-parse --is-inside-work-tree >/dev/null 2>&1 ||
  fail 2 "this folder is not a git checkout. Run actions/checkout before this action"

files=()
found=$(mktemp)
trap 'rm -f "$found"' EXIT
while read -r pattern; do
  [ -n "$pattern" ] || continue
  # Into a file, so that an error of git is seen.
  git ls-files -z --cached --others --exclude-standard -- ":(glob)$pattern" >"$found" ||
    fail 2 "git cannot use the pattern: $pattern"
  while IFS= read -r -d '' file; do
    if [ -f "$file" ]; then files+=("$file"); fi
  done <"$found"
done <<<"${FILES//$'\r'/}"
[ "${#files[@]}" -gt 0 ] || fail 1 "no file matches: $FILES"

# shellcheck disable=SC2016 # $file belongs to jq
annotate='
  def text: gsub("%"; "%25") | gsub("\r"; "%0D") | gsub("\n"; "%0A");
  def property: text | gsub(":"; "%3A") | gsub(","; "%2C");
  .files[] | .file as $file
  | "checked \($file | text): \(.errors) errors, \(.warnings) warnings",
    (.diagnostics[]
     | "::\(if .severity == "error" then "error" else "warning" end) file=\($file | property),line=\(.line),col=\(.column),title=\(.code | property)::\(.message | text)")'

status=0
# In groups, as Windows has a short limit for a command line.
for ((at = 0; at < ${#files[@]}; at += 50)); do
  group=("${files[@]:at:50}")
  code=0
  if command -v jq >/dev/null; then
    report=$("$tegas" check --format json -- "${group[@]}") || code=$?
    if [ "$code" -le 1 ]; then jq -r "$annotate" <<<"$report" | tr -d '\r'; fi
  else
    "$tegas" check -- "${group[@]}" || code=$?
  fi
  if [ "$code" -gt "$status" ]; then status=$code; fi
done
exit "$status"
