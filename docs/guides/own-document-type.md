# Make your own document type

A profile says what one kind of document must have. You write a profile for a delivery note, write a document that uses it, and see a rule fail. It takes 10 to 15 minutes.

Install Tegas first: see [Install](../../README.md#install).

## 1. Write the profile

A profile is a JSON file named `name@version.json`. Run this in an empty folder, or anywhere you want the new folder `my-type`:

```sh
mkdir -p my-type/profiles
cd my-type
cat > profiles/delivery-note@1.0.json <<'END'
{
  "profile-format": 1,
  "rule-set": 1,
  "name": "delivery-note",
  "version": "1.0",
  "title": "Delivery note",
  "untagged-total": "error",
  "fields": { "client": "text", "date": "date" },
  "enums": { "state": ["good", "damaged"] },
  "columns": {
    "goods": { "item": "text", "qty": "count", "state": "enum:state", "note": "text" }
  },
  "rules": [
    { "kind": "required", "field": "client" },
    { "kind": "required", "field": "date" },
    { "kind": "required", "section": "goods" },
    { "kind": "required", "section": "goods", "column": "item" },
    { "kind": "required", "section": "goods", "column": "state" },
    { "kind": "min-count", "section": "goods", "min": 1 },
    { "kind": "required-when", "section": "goods", "column": "note", "when": { "column": "state", "in": ["damaged"] } }
  ]
}
END
```

It says:

- the front matter needs `client` and `date`,
- the document needs a section `goods` with at least one row, with the columns `item` and `state`,
- `state` is `good` or `damaged`,
- a damaged row needs a `note`.

[Profiles](../../spec/SPEC.md#14-profiles) lists every member and every kind of rule. You can also start from a copy of a [released profile](../../profiles/README.md) with a new name.

## 2. Write a document

The front matter names the profile. The heading `## Goods` gives the section `goods`, and each column has the type that the profile fixes.

```sh
cat > note.tegas <<'END'
---
format: 1
profile: delivery-note@1.0
title: Delivery to the harbour office
lang: en
client: Example Harbour Hotels
date: 2026-12-18
---

## Goods

| Item {text}    | Qty {count} | State {enum:state} | Note {text optional} |
|----------------|-------------|--------------------|----------------------|
| Network switch | 2           | good               |                      |
| Cable drum     | 1           | good               |                      |
END
```

## 3. Check it with your profile

`--profile-dir` names the folder of your own profiles:

```sh
tegas check note.tegas --profile-dir profiles
```

```text
note.tegas: custom profile
note.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
```

`custom` means that the profile is not a released one. Without the folder, Tegas does not know it:

```sh
tegas check note.tegas
```

```text
note.tegas:3:10: error T2001: The profile `delivery-note@1.0` is not known. Use a profile this program has, or give its folder.
note.tegas: 1 errors. 0 warnings.
```

## 4. See a rule fail

Mark the cable drum as damaged, and write no note:

```sh
sed '/Cable drum/s/good   /damaged/' note.tegas > damaged.tegas
tegas check damaged.tegas --profile-dir profiles
```

```text
damaged.tegas:15:54: error T2006: `note` is needed. Fill the cell.
damaged.tegas: custom profile
damaged.tegas: 1 errors. 0 warnings.
```

Line 15, column 54 is the empty cell. Write the note:

```sh
sed '/Cable drum/s/|                      |$/| Box torn             |/' damaged.tegas > noted.tegas
tegas check noted.tegas --profile-dir profiles
```

```text
noted.tegas: custom profile
noted.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
```

## 5. Use it

The other commands take the same folder:

```sh
tegas export pdf noted.tegas --profile-dir profiles -o note.pdf
```

Open `note.pdf`. When you change the rules later, give the file a new version number, so that older documents keep their rules. The web pages do not load your own profiles; this works only with the command.
