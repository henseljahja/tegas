#!/usr/bin/env python3
"""Checks changes to keys/provider-keys.json. Standard library only.

A login made with a key in that file is accepted, so only the daily job may
change it, and only in the ways a look at Google can change it.

  step OLD NEW   NEW is one look made just now after OLD (the collector)
  unchanged BASE the file is the same as in the commit BASE (pushes and pull requests)
  commit NEW     check NEW against this repository and Google, then commit and push it
  history        check every commit that changed the file (for readers)
"""
import datetime
import json
import pathlib
import subprocess
import sys
import time
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[1]
LIST = "keys/provider-keys.json"
ISSUER = "https://accounts.google.com"
KEY_SET = "https://www.googleapis.com/oauth2/v3/certs"
BOT = "github-actions[bot]"
BOT_MAIL = "41898282+github-actions[bot]@users.noreply.github.com"
# The commit by a person that started the list. Every later one is the job's.
FIRST = "9ec63c6380864f8ca264dda47d1cd8b4a5fedcba"
MEMBERS = {"issuer", "kid", "alg", "n", "e", "first-seen", "last-seen", "not-seen-at", "gone-at", "source"}
MOVING = ("last-seen", "gone-at")


class Wrong(Exception):
    pass


def to_time(text):
    moment = datetime.datetime.strptime(text, "%Y-%m-%dT%H:%M:%SZ")
    return moment.replace(tzinfo=datetime.timezone.utc).timestamp()


def _once(pairs):
    if len({name for name, _ in pairs}) != len(pairs):
        raise Wrong("a member is written twice")
    return dict(pairs)


def records(data):
    document = json.loads(data, object_pairs_hook=_once)
    if set(document) != {"key-list-version", "keys"} or document["key-list-version"] != 1:
        raise Wrong("this is not a key list of version 1")
    return document["keys"]


def check_step(old_data, new_data, now):
    """NEW must be OLD after one look at Google that happened at about `now`."""
    old, new = records(old_data), records(new_data)
    if len(new) < len(old):
        raise Wrong("a key was removed")
    looks = [r["gone-at"] or r["last-seen"] for r in old if r["issuer"] == ISSUER]
    last_look = max(looks, default=None)
    run = set()
    for before, after in zip(old, new):
        kid = before["kid"]
        if set(before) != set(after) or any(before[m] != after[m] for m in before if m not in MOVING):
            raise Wrong(f"the key {kid} was changed or moved")
        if before["last-seen"] != after["last-seen"]:
            if after["gone-at"] is not None:
                raise Wrong(f"the key {kid} is both seen and gone")
            run.add(after["last-seen"])
        elif before["gone-at"] != after["gone-at"]:
            if before["gone-at"] is not None or after["gone-at"] is None:
                raise Wrong(f"the end of the key {kid} was changed")
            run.add(after["gone-at"])
    for record in new[len(old):]:
        kid = record.get("kid")
        if set(record) != MEMBERS or record["issuer"] != ISSUER or record["source"] != "provider":
            raise Wrong(f"the new key {kid} is not one that the job records")
        if record["first-seen"] != record["last-seen"] or record["gone-at"] is not None:
            raise Wrong(f"the new key {kid} was not first seen in this run")
        if record["not-seen-at"] != last_look:
            raise Wrong(f"the new key {kid} must start at the last look, {last_look}")
        run.add(record["first-seen"])
    if len({(r["issuer"], r["kid"]) for r in new}) != len(new):
        raise Wrong("a key is listed twice")
    if len(run) > 1:
        raise Wrong(f"the changes have more than one time: {sorted(run)}")
    for moment in run:
        if not now - 3600 <= to_time(moment) <= now + 300:
            raise Wrong(f"the time {moment} is not the time of this run")
        if last_look and to_time(moment) <= to_time(last_look):
            raise Wrong(f"the time {moment} is not after the last look")


def changed(old_data, new_data):
    """The records seen in this look, and those that are newly gone."""
    old = {(r["issuer"], r["kid"]): r for r in records(old_data)}
    seen, gone = [], []
    for record in records(new_data):
        before = old.get((record["issuer"], record["kid"]))
        if before is None or before["last-seen"] != record["last-seen"]:
            seen.append(record)
        elif before["gone-at"] is None and record["gone-at"] is not None:
            gone.append(record)
    return seen, gone


def check_served(old_data, new_data, key_set):
    """What the list now says must agree with the key set that Google serves."""
    served = {(k.get("kid"), k.get("n"), k.get("e")) for k in key_set["keys"]}
    seen, gone = changed(old_data, new_data)
    for record in seen:
        if (record["kid"], record["n"], record["e"]) not in served:
            raise Wrong(f"Google does not serve the key {record['kid']}")
    for record in gone:
        if (record["kid"], record["n"], record["e"]) in served:
            raise Wrong(f"Google still serves the key {record['kid']}")


def git(root, *args):
    return subprocess.run(["git", "-C", str(root), *args], check=True, capture_output=True).stdout


def at(root, commit):
    """The list in a commit, or None if it is not there."""
    if not git(root, "ls-tree", "--name-only", commit, "--", LIST):
        return None
    return git(root, "show", f"{commit}:{LIST}")


def check_unchanged(root, base):
    before = at(root, base)
    if before is not None and at(root, "HEAD") != before:
        raise Wrong(f"{LIST} was changed. Only the daily job changes it; see keys/README.md")


def check_gone(root, old_data, new_data):
    """A key may only vanish if the job itself (or the first commit) once held it."""
    missing = {(r["issuer"], r["kid"], r["n"]) for r in changed(old_data, new_data)[1]}
    if not missing:
        return
    for line in git(root, "log", "--format=%H%x09%an", "--", LIST).decode().splitlines():
        commit, author = line.split("\t", 1)
        if author == BOT or commit == FIRST:
            data = at(root, commit)
            if data is not None:
                missing -= {(r["issuer"], r["kid"], r["n"]) for r in records(data)}
        if not missing:
            return
    raise Wrong(
        "Google does not serve these keys, and the daily job never saw them: "
        f"{sorted(kid for _, kid, _ in missing)}. Someone may have planted them"
    )


def check_history(root):
    log = git(root, "log", "--reverse", "--format=%H%x09%an%x09%ct", "--", LIST).decode()
    wrong = []
    for line in log.splitlines():
        commit, author, moment = line.split("\t")
        if commit == FIRST:
            continue
        try:
            if author != BOT:
                raise Wrong(f"changed by {author}, not by the daily job")
            check_step(at(root, f"{commit}^") or b'{"key-list-version":1,"keys":[]}', at(root, commit) or b"{}", int(moment))
        except (Wrong, ValueError, KeyError) as why:
            wrong.append(f"{commit}: {why}")
    if wrong:
        raise Wrong("\n".join(wrong))


def commit(root, path):
    new = pathlib.Path(path).read_bytes()
    old = at(root, "HEAD")
    if new == old:
        print("no change")
        return
    check_step(old, new, time.time())
    with urllib.request.urlopen(KEY_SET, timeout=30) as answer:
        check_served(old, new, json.load(answer))
    check_gone(root, old, new)
    (root / LIST).write_bytes(new)
    git(root, "add", "--", LIST)
    git(root, "-c", f"user.name={BOT}", "-c", f"user.email={BOT_MAIL}",
        "commit", "-m", "Note the provider keys seen today", "--", LIST)
    for _ in range(3):
        try:
            git(root, "-c", f"user.name={BOT}", "-c", f"user.email={BOT_MAIL}",
                "pull", "--rebase", "origin", "main")
            if at(root, "HEAD^") != old or at(root, "HEAD") != new:
                raise Wrong(f"{LIST} changed on main during this run, so nothing was pushed")
            git(root, "push", "origin", "HEAD:main")
            return
        except subprocess.CalledProcessError as why:
            print(why.stderr.decode(errors="replace"), file=sys.stderr)
            time.sleep(10)
    raise Wrong("the push to main failed three times")


def main(args):
    try:
        match args:
            case ["step", old, new]:
                old_data, new_data = pathlib.Path(old).read_bytes(), pathlib.Path(new).read_bytes()
                check_step(old_data, new_data, time.time())
                check_gone(ROOT, old_data, new_data)
            case ["unchanged", base]:
                check_unchanged(ROOT, base)
            case ["commit", new]:
                commit(ROOT, new)
            case ["history"]:
                check_history(ROOT)
            case _:
                sys.exit(__doc__)
    except (Wrong, ValueError, KeyError, TypeError) as why:
        sys.exit(f"provider keys: {why}")


if __name__ == "__main__":
    main(sys.argv[1:])
