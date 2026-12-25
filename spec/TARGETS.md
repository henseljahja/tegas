# Target files

This file says how data (section 12 of [`SPEC.md`](SPEC.md)) and models (section 13) are written as files for other programs. It is part of the spec. The expected output of test files is in [`../conformance/cases/targets`](../conformance/cases/targets).

| Target | From | Section |
|---|---|---|
| `json`, `yaml`, `toml`, `env` | one `{data}` section | 2 to 5 |
| `properties` | one `{data}` section | 5.1 |
| `kubernetes` | one or more `{data}` sections | 6 |
| `compose` | one `{data}` section | 7 |
| `openapi`, `json-schema` | records, enums, operations | 9 |
| `proto` | records, enums, services | 10 |
| `docx`, `xlsx` | a whole document | 13 |
| `csv` | one table | 15 |
| `md`, `latex` | a whole document | 16 |

## 1. Rules for every target

**Only clean documents.** A document with an error is not exported.

**Which section.** A target that takes one `{data}` section takes the only one, or the one whose section key the user names. If there are several and none is named, the export stops. `kubernetes` takes all of them, in document order, or those that are named.

**Stop.** "The export stops" means: no file is written, and the message names the key or field and the reason. A loss that is marked *may be allowed* is possible if the user asks for it by name. Nothing else is. The names are `big-numbers` (section 1.2), `services`, `operations` and `nullable` (section 8), and `formula-cells` (section 15).

**Never guess.** An export uses the type of each value, not only its text. Values in `{json}` have only the types of JSON.

### 1.1 Secrets

A `secret-ref` is never written as text into a target file. Otherwise a program would take the words `env:DB_PASSWORD` as the password. Each target has its own form. If there is none, the export stops, and this may not be allowed.

| Target | `env:NAME` | `k8s:name/key` | `file:`, `vault:` |
|---|---|---|---|
| `compose` | `${NAME}` | stops | stops |
| `kubernetes` | stops | `valueFrom.secretKeyRef`, see section 6 | stops |
| all others, also `properties` | stops | stops | stops |

### 1.2 Numbers

Many programs keep only 64 bits of a number. An integer here is a number written without a point and without an exponent. So the export stops at:

- an integer below -9223372036854775808 or above 9223372036854775807; for `json`, `openapi` and `json-schema`, below -9007199254740991 or above 9007199254740991;
- any other number with more than 15 digits, counted from the first digit that is not zero to the last one that is not zero;
- a number in `{json}` whose exponent is below -300 or above 300;
- a number with a point or an exponent whose size is below 1e-300 or at least 1e301. This counts the place of its first digit that is not zero together with its exponent, so `1000.0e298` is too large. Zero is not.

This may be allowed for `json` only. The digits are then written as they are.

### 1.3 Types with their own spelling

| Type | `json`, `yaml`, `toml`, `env`, `properties` | `kubernetes` | `compose` |
|---|---|---|---|
| `count`, `number`, `port`, `bool` | number, or true and false | the same | the same |
| `size` | as in the document: `"512 MiB"` | `B` as the number itself, without quotes, `kB` as `k`, `MB` `GB` `TB` `PB` as `M` `G` `T` `P`, `KiB` as `Ki`, and so on: `"512Mi"` | `KiB` as `k`, `MiB` as `m`, `GiB` as `g`, `TiB` as 1024 `g`, `PiB` as 1048576 `g`; all others as the number of bytes with `b`: `"512m"`, `"10000000000b"` |
| `duration` | as in the document | the same | the same. With `ns` it stops |
| `money`, `quantity`, `span`, `period` | as in the document | stops | stops |
| `date`, `time`, `datetime`, `month` and all others | text, as in the document | the same | the same |

Dates are always text, also in YAML and TOML, so that every reader gets the same value. The four general targets keep the spelling of Tegas, because only the program that reads the file knows its own. If that program needs another spelling, use `text`.

## 2. JSON

UTF-8, one value, one line feed at the end. The layout is free. The value is that of SPEC 12.4, with the keys in the same order and numbers with the same digits. A key is never repeated.

## 3. YAML

The file must mean the same in YAML 1.1 and YAML 1.2. The output is exactly this:

- UTF-8, two spaces for each level, one line feed at the end of each line. No comments, anchors, aliases, tags or `---`.
- **Every text is in double quotes**, on one line. So `no`, `on`, `0123`, `1_000`, `12:30`, `2026-12-24`, `~` and `null` stay text. Inside the quotes, the escapes are `\"`, `\\`, `\b`, `\f`, `\n`, `\r` and `\t`. Every other character that SPEC section 3 forbids is `\u` and four `hex`, or above U+FFFF `\U` and eight `hex`.
- **A key** is plain if it is `(lower / upper / "_") *(alnum / "_" / "-" / "." / "/")` and is not, in any case, one of `y`, `n`, `yes`, `no`, `on`, `off`, `true`, `false`, `null`. All other keys are in double quotes.
- The key `<<` stops the export. Some readers take it as a merge, even in quotes.
- A key that is longer than 1024 characters as written, with its quotes and escapes, stops the export. YAML readers refuse it.
- `null`, `true` and `false` are those words. A number has its digits as written. A number in `{json}` with an exponent is written with a point and a sign, such as `1.0e+5` for `1E5`, because YAML 1.1 takes `1e5` as text. The `e` is lower case, and zeros in front of the exponent are dropped.
- An empty map is `{}` and an empty list is `[]`, on the line of the key.
- Another map or list starts on the line after its key, two spaces deeper. A list item is `- ` and the value. A map in a list has its first key right after the `- ` and the others below it. A list in a list starts right after the `- ` too.

```yaml
name: "web"
"on": "no"
ports:
  - name: "http"
    containerPort: 8080
hours:
  - - 1
    - 5
```

## 4. TOML

TOML 1.0. The export stops at `null`, because TOML has none.

- Texts are basic strings in double quotes on one line. The escapes are as in YAML. A key is plain if it is `1*(alnum / "_" / "-")`. Otherwise it is in double quotes.
- Numbers have their digits as written, also with an exponent. `-0` in `{json}` is `-0`.
- Each map is written in two parts: first the members that are not tables, then the tables. So the order of keys can change. TOML gives the order no meaning.
  - A member is `key = value`. A list is `[a, b]` on one line. An empty list is `[]`. A map inside such a list is `{ key = value, key = value }`, and an empty one is `{}`.
  - A map as a member is a table: a blank line, unless it is the first line of the file, then `[path.to.map]`, then its own members and tables. A table always gets its line, also if it is empty.
  - A list that is not empty and holds only maps is written as one `[[path.to.list]]` for each item, in the same way.

```toml
name = "web"

[server]
port = 8080

[[server.mounts]]
path = "/data"
```

## 5. env

One `NAME=value` on each line, in document order. This is the file that Compose and most `dotenv` programs read.

- Every value is directly in the root. A map, a list or `null` stops the export. Nothing is joined or flattened.
- A key is `(lower / upper / "_") *(alnum / "_")`. Another key stops the export.
- A value made only of ASCII letters, digits and `_ . / : @ % + , -` is written plain. An empty text is written as nothing: `NAME=`. Any other value is in single quotes: `NAME='two words'`.
- A value with `'`, `\`, `${` or a line break stops the export, because programs read these in different ways. Some change `\\` to `\`, or fill in `${NAME}`, also between single quotes.

### 5.1 Java properties

The file that `java.util.Properties` reads. It is ASCII, so it reads the same in ISO 8859-1 and in UTF-8. One `name=value` on each line, in document order, each with a line feed.

- The root is a map. A map inside it is joined to its key with `.`: `server.port=8080`. A key that holds `.` stops the export, so a name can be read in only one way.
- A list, `null` or an empty map stops the export. So does a secret reference.
- In names and values, `\` is `\\`, and tab, line feed, carriage return and form feed are `\t`, `\n`, `\r` and `\f`. A character outside ASCII 32 to 126 is `\u` and four `hex`, two of them above U+FFFF.
- In a name, a space, `=`, `:`, `#` and `!` get a `\` in front. In a value, only a space at the start does.

There is no INI target: programs that read INI files do not agree on quotes, comments or nesting.

## 6. Kubernetes

YAML as in section 3, with these differences:

- Each `{data}` section is one document. Between two documents there is a line `---`.
- The root must have the texts `apiVersion` and `kind`. Otherwise the export stops.
- `k8s:name/key` is allowed only as the `value` of a map that also has a text `name` and no `valueFrom`: an environment variable. The member `value` is then replaced, in the same place, by `valueFrom` with a `secretKeyRef` that has the `name` and the `key`. Anywhere else the export stops.
- If `kind` is `Secret` and the root has `data` or `stringData` that is not empty, the export stops. Make such objects with a tool for secrets.

```yaml
env:
  - name: "DB_PASSWORD"
    valueFrom:
      secretKeyRef:
        name: "web-db"
        key: "password"
```

## 7. Compose

YAML as in section 3, with these differences:

- The root has `services`, and it is a map. Otherwise the export stops.
- Every other name at the root is `version`, `name`, `include`, `models`, `networks`, `volumes`, `secrets`, `configs` or `jobs`, or starts with `x-`. Compose refuses all others, so the export stops. What is under these names is not checked.
- `env:NAME` is `"${NAME}"`. Compose fills it in when it starts.
- In every other text value, also in `{string}` and `{json}`, `$` is written as `$$`. Otherwise Compose would read `$` as the start of a variable. To use a variable on purpose, write a `secret-ref`, also when it is not a secret.
- A key is written as it is, because Compose does not fill in variables in keys.

## 8. Expected losses in models

Every target of models drops some things. These are expected, and do not stop the export. They are written as comments or notes, as sections 9 and 10 say: notes, limits that the target has no form for, `required` in protocol buffers, defaults in protocol buffers.

These stop it, and may be allowed: services in `openapi`, operations in `proto`, and `nullable` in `proto`.

## 9. OpenAPI and JSON Schema

OpenAPI 3.1, as JSON or as YAML (section 3). Two outputs are equal if they are equal as JSON. The order of members does not matter.

| Tegas | OpenAPI |
|---|---|
| `title` of the front matter | `info.title` |
| `{api}`: `version`, `server`, `summary` | `info.version`, one entry `url` in `servers`, `info.summary`. Without `{api}` the export stops. `package` is not used |
| name of an operation | `operationId` |
| `summary`, `deprecated` | the same names. `deprecated` only if true |
| parameter | `name`, `in`, `required`, `schema`, and `description` for the note |
| request row | `requestBody.content`, by media type. `required` is true if the presence is. Rows with different presence stop the export |
| response row | `responses`, by status, and `content` by media type |
| error row | the same, always with `application/json` |
| record, enum | `components.schemas`, by name |

- `description` of a response is the notes of its rows with `; ` between them, or `Status 200` if there are none. For errors it is `code: note` for each row, or only the code, with `; ` between them.
- If several error rows with one status have different types, the schema is `oneOf` with each type once. Rows without a type add none. If no row has a type, there is no `content`.
- A header parameter with the name `Accept`, `Content-Type` or `Authorization`, in any case, stops the export, because OpenAPI ignores it.

### 9.1 Security

`auth` is never dropped. An operation without `auth` stops the export, because the file would then look open to anyone.

| `auth` | `security` of the operation | `components.securitySchemes` |
|---|---|---|
| `none` | `[]` | none |
| `bearer` | `[{ "bearer": [] }]` | `bearer`: `type` `http`, `scheme` `bearer` |
| `basic` | `[{ "basic": [] }]` | `basic`: `type` `http`, `scheme` `basic` |
| `api-key header NAME` | `[{ "api-key-header-NAME": [] }]` | the same name: `type` `apiKey`, `in` `header`, `name` `NAME` |
| `api-key cookie NAME` | `[{ "api-key-cookie-NAME": [] }]` | the same with `cookie` |

### 9.2 Types

| Type | Schema |
|---|---|
| `text` | `string` |
| `count`, `port` | `integer`. `port` also has `minimum` 1 and `maximum` 65535. A `count` with a 64-bit `wire` is a `string` with the pattern `^(?:0\|-?[1-9][0-9]*)$`, unless its limits have both `min` and `max` and keep it within 9007199254740991 on both sides |
| `number` | `number` |
| `bool` | `boolean` |
| `date`, `datetime`, `uuid`, `email`, `url` | `string` with the `format` `date`, `date-time`, `uuid`, `email`, `uri` |
| `enum:X`, `record:X` | `$ref` to `#/components/schemas/X` |
| every other type | `string` with `x-tegas-type`, the name of the type. The text is spelled as in SPEC section 7, so money is `"IDR 1500000"` and never a floating point number |

- `X list` is an `array` with `items`. `X map` is an `object` with `additionalProperties`.
- An enum is a `string` with `enum`. Its numbers are not used.
- A record and an enum with the same name, such as a record with the name of an enum of the profile that is used, stop the export.
- A record is an `object` with `properties`. `required` lists the fields that are `required` or `nullable`, and is left out if there are none.
- `nullable` adds `"null"` to `type`. For a `$ref` it is `anyOf` with the `$ref` and `{ "type": "null" }`.
- A `oneof` group adds to `allOf` one `{ "not": { "required": [a, b] } }` for each pair of its fields.
- The note of a field, parameter or schema is its `description`. The notes of an enum's values are not used. `default` is a JSON value of the type.

### 9.3 Limits

| Limit | Schema |
|---|---|
| `min`, `max` on an `integer` or `number` | `minimum`, `maximum` |
| `min-length`, `max-length` | `minLength`, `maxLength` |
| `min-items`, `max-items` | `minItems`, `maxItems`, or for a map `minProperties`, `maxProperties` |
| `pattern P` | `pattern` with `^(?:P)$`, because a pattern in JSON Schema may match any part of the text |
| `min`, `max` and `currency` on any `string` | `x-tegas-limits`, the limits as written, such as `"min IDR 1; max IDR 100"`. Most tools ignore it |

In a pattern, the short classes are written as ASCII classes: `\d` is `[0-9]`, `\w` is `[0-9A-Za-z_]` and `\s` is `[ \t\n\r]`, and with an upper-case letter the same with `^`. Inside a class only the middle part is written: `[\d.]` is `[0-9.]`. `\D`, `\W` and `\S` inside a class stop the export.

### 9.4 JSON Schema

`json-schema` writes one record that the user names, in the draft 2020-12. It is the schema of that record, with `$schema`, and with every other record and enum that it needs in `$defs`. A `$ref` then starts with `#/$defs/`. A `$ref` to the record itself is `#`. All else is as above.

## 10. Protocol buffers

`proto` writes one proto3 file. The export stops if there is no `package`, or if an enum or record has no numbers.

### 10.1 Types

| Type | `wire` that fits | Written if `wire` is blank |
|---|---|---|
| `count` | `int32`, `int64`, `uint32`, `uint64`, `sint32`, `sint64`, `fixed32`, `fixed64`, `sfixed32`, `sfixed64` | the export stops |
| `port` | the same | `uint32` |
| `number` | `double`, `float`, `string` | the export stops |
| `bool` | `bool` | `bool` |
| `text` | `string`, `bytes` (as UTF-8) | `string` |
| `enum:X`, `record:X` | none, the cell is blank | `X` |
| every other type | `string` | `string`, spelled as in SPEC section 7 |

SPEC section 13.2 uses the middle column (T1502). A `number` in `double` or `float` can lose digits. The author chooses that by writing it.

### 10.2 Presence

| Presence | One value | `list` or `map` |
|---|---|---|
| `required` | a plain field | `repeated T` or `map<string, T>` |
| `optional` | `optional T` | the same. An empty one and a missing one are then equal |
| `nullable`, `optional nullable` | stops. If allowed, it is `optional T` | stops. If allowed, as above |

Fields of a `oneof` group are written without `optional`, inside `oneof name { }`, at the place of the first of them.

### 10.3 Names

- A name with `-` stops the export. In a protocol buffer file it would have to be another name.
- An enum value is written as `PREFIX_VALUE`. The prefix is the name of the enum in upper case, with `_` where a lower-case letter or digit meets an upper-case letter. The value is in upper case, with `_` for `-` and `.`. If the value starts with the prefix and `_` already, the prefix is not repeated. So `open` in `OrderStatus` is `ORDER_STATUS_OPEN`. Reserved names of an enum are written in the same way.
- Protocol buffers change `user_id` into `userId` in JSON. To keep one name everywhere, a field whose name would change gets `[json_name = "user_id"]`. The changed name drops each `_` and makes the letter after it upper case.
- The export stops if a record, enum or service has the name of a scalar type such as `string`, or if a field or `oneof` group has the name of a record or enum that the same message uses, because that name would hide the type. It also stops if a record uses an enum of the profile, which has no numbers.
- The export stops if a record or enum is named `enum`, `extend`, `extensions`, `group`, `map`, `message`, `oneof`, `option`, `optional`, `repeated`, `required`, `reserved` or `stream`, because a compiler does not read these as a type.
- The export stops if the name of a `oneof` group or a reserved name, as written, is not `(letter / "_") *(alnum / "_")`. It also stops at an enum with no values.
- The export stops if two fields of a record have names that are equal without `_` and case, such as `user_id` and `userId`, or `foo_bar` and `foobar`; if a `oneof` group has the name of a field; or if two enum values, or a record, enum and service, end up with the same name in the file.
- Protocol buffers put the values of every enum next to the enums themselves, not inside them. So the values of two enums can collide, as `status_open` in `Order` and `open` in `OrderStatus` do: both are `ORDER_STATUS_OPEN`. The export stops.
- The export also stops if two values of one enum are one name after the prefix is taken off and the rest is written in camel case (each `_` is dropped, the letter after it and the first letter are upper case, all others lower case), such as `a_b` and `a__b`. A compiler refuses them.

### 10.4 The file

The order is: `syntax`, `package`, the import, then enums, records and services, each kind in document order. One blank line is between all of these. Lines inside braces have two spaces for each level. The output is exactly this:

```proto
syntax = "proto3";

package shop.orders.v1;

import "google/protobuf/empty.proto";

enum OrderStatus {
  // Not set
  ORDER_STATUS_UNKNOWN = 0;
  ORDER_STATUS_OPEN = 1;
  reserved 3, 10 to 19;
  reserved "ORDER_STATUS_LOST";
}

message Order {
  // The number on the paper
  // required
  string order_no = 1 [json_name = "order_no"];
  // limits: min 1; max 999
  optional uint32 qty = 2;
  oneof contact {
    string email = 3;
    string phone = 4;
  }
  repeated string tags = 5;
}

service OrderService {
  // Ends after 1 h
  rpc WatchOrders(Order) returns (stream Order);
  rpc Ping(google.protobuf.Empty) returns (google.protobuf.Empty);
}
```

- The import is there only if a method uses `empty`.
- Before a field, value or method there is one comment line with its note, if it has one. Before a field there is then one more, if one of these is there: `required`, `limits: ` and the limits as written, `default: ` and the default, in this order with `; ` between them.
- `reserved` comes last: all numbers in document order on one line, then all names. A range that ends at the highest number is `N to max`. Numbers and ranges that share a number are joined into one, at the place of the first. A name is written once.

## 11. Checking a file against a record

`tegas check response.json --against PaymentResponse --schema api.tegas` checks a JSON, YAML or TOML file against a record of a Tegas document, as SPEC 12.7 says, as if the whole file were in one `{json}`. The diagnostics have code T1807, with the line and column in the checked file. The rules about secrets (SPEC 12.5) are about Tegas documents and are not applied. Number text is kept exactly.

The file is UTF-8, at most as large as a Tegas file, with maps and lists nested at most 64 deep. A repeated key is an error.

- **YAML.** One document. A plain scalar is `null` (`null`, `Null`, `NULL`, `~` or nothing), `true` or `false` (also with a capital or in capitals), or a number if it is a JSON number. Every other scalar is text, also `yes`, `0755`, `0x1F`, `.inf` and `1_000`. Anchors, aliases, tags and merge keys are not read. A key is its text.
- **TOML.** An underscore or `+` in a number is dropped. A hexadecimal, octal or binary integer is written in decimal. `inf` and `nan` are an error. A date or time is its text, with `T` between day and time.

## 12. Importing a file

Import makes a `config@1.0` document from a YAML, JSON or TOML file, read as in section 11. Each YAML document becomes one `{data}` section. Import is extraction, so it gives a list of guesses that the user confirms:

- A value under a secret key, however deep in maps and lists, or a text that holds a password or a private key (SPEC 12.5), is not copied. `true`, `false`, `null`, the empty text and an existing `secret-ref` stay. A reference `env:NAME`, made from the key path, takes its place, or an empty text inside a `{json}` block. A name that is already in use gets `_2`, `_3` and so on, and the list of guesses says so.
- A value that key tables, `{item}` and `{string}` cannot say is kept in a `{json}` block.
- TOML dates and times get the types `date`, `time` and `datetime` where they fit. No type is guessed from a text.
- Comments are not kept. The order of keys can change.

The program checks the document that it made. If any value would differ from the file, secrets aside, it gives no document.

## 13. Word and Excel

The layout of these files is not fixed by this spec, and the same output bytes are not required from other programs. What they must keep, and may drop, is fixed here. Numbers are never changed: a value that the file cannot hold exactly is written as text or stops the export.

**Word** (`docx`) shows the whole document. Front matter keys are shown as labels (SPEC 14.4), so a draft imported from Word holds the labels, not the keys. Expected losses, which do not stop the export: column types and options, heading ids, tags, the front matter keys `format`, `profile`, `lang` and `theme`, embedded fonts, and formulas (totals are text).

Word shows the layout of a theme in a simpler way: the facts are always a table, there is no side column, and page edges are page borders.

**Maths** (SPEC 7.9) is written as Word maths (OMML), and a `{math:block}` as a maths paragraph. Import reads the maths that it can say in the subset of SPEC 7.9 and writes a formula in the draft; other maths is reported and dropped. The comparison with an embedded source compares the formulas in the form that import would write, so the spelling of the source does not matter, and a changed formula differs.

**Excel** (`xlsx`) holds only tables, one sheet for each, named by the heading above it. A document with any other block, or with front matter that Word would show under the title, stops the export. The loss *may be allowed* by the name `tables-only`. A document without a table always stops.

- Expected losses in a workbook: formulas as maths (a cell holds the text of the formula), column types and options, heading ids and tags, headings that name no sheet, and links, bold and italic in cells.
- A number with more than 15 significant digits stops the export. It may be allowed by the name `long-numbers`, and is then written as text.
- A number with more than 30 decimal places, a date before 1 March 1900, and `datetime`, `size`, `duration`, `span`, `month` and `period` values are text.
- A total or subtotal row is a `SUBTOTAL` formula, except where a cell that it sums is written as text. It is then a plain value.

**Import** of either file is extraction, as in section 12: a draft, a list of guesses and of what was dropped, and confirmation by the user. A source embedded in the file is given back only if it shows the same content as the file. Text that cannot be seen and content that the importer does not know count as differences. Pictures are not proven, because the source does not hold their bytes, and the result must say so.

## 14. PDF and HTML

- **PDF.** Formulas are typeset with the maths font Libertinus Math. The text a reading program gets for a formula is its source. A formula is never cut: one that is wider than its page stops the export. A formula in a line of text does not break across lines.
- **HTML.** Formulas are MathML Core, with the source in an `annotation` of the encoding `application/x-tex`. The maths font is inside the file only if the document has maths.

## 15. CSV

One table of the document, as RFC 4180 writes it. The table is the only one of the document, or the only one in the section that the user names: the section of a heading with that key or id, its subsections included. Otherwise the export stops.

- UTF-8, no byte order mark. The first record holds the column keys. Each data row is one record. Total and subtotal rows are left out, because a program can add them again.
- Fields are divided by `,`. Every record, also the last, ends with CR LF. A field with `,`, `"`, CR or LF is in double quotes, and a `"` in it is written twice. A record that is one empty field is `""`.
- A value is written as the document holds it, in its standard form, and not as the theme shows it. The items of a list are joined with `, `. Rich text gives its plain text. A blank cell is an empty field.
- A spreadsheet may run a text as a formula if it starts with `=`, `+`, `-`, `@`, a tab, CR, LF, or one of the full width signs `＝`, `＋`, `－` and `＠`. Such a text, also a column key, stops the export. The loss *may be allowed* by the name `formula-cells`, and the text is then written as it is. No value is ever changed. A value of the types `count`, `number`, `percent`, `money`, `quantity`, `size`, `duration` and `port` is not a text in this sense, so `-5` is written. In a `{data}` table the type of a Value cell is its Type cell.

## 16. Markdown and LaTeX

The layout of these files is not fixed by this spec, and they are not sealed. Both show the whole document with values as a reader sees them (SPEC 14). All document text is escaped, so that none of it becomes Markdown, HTML or a LaTeX command.

**Markdown** (`md`) is GitHub Flavored Markdown. An inline formula is `` $`…`$ `` and a `{math:block}` is a `math` code block, with the source as written. Pictures are linked by the names that the document uses. Expected losses, which do not stop the export: column types and options, total rows as their own kind, heading ids, tags, link targets inside the document, the theme, and front matter keys, which are shown as labels.

**LaTeX** (`latex`) is a file for LuaLaTeX or XeLaTeX with a fixed preamble. Formulas are written again from the parsed formula. Code blocks are lines of escaped text, never `verbatim`. Pictures are copied beside the file under names made from their bytes, and no file that is there is replaced without being asked. A GIF picture stops the export. A character that the font of LaTeX does not have stops the export, and is named. A table that cannot fit in the width of the text also stops it; a long word of a table may break, a number, an amount of money or a date never. Expected losses: the theme, column types and tags. A PDF compiled from this file is not the PDF of the document, and no signature covers it. There is no LaTeX import.

**Markdown import** reads GFM as section 12 reads a file: it gives a draft, a list of guesses and of what was dropped, and the user confirms. `$…$`, `` $`…`$ `` and `math` code blocks become formulas when they are in the subset of SPEC 7.9, and otherwise stay code, which is said. HTML blocks are left out. Inside a line, `<br>` is a space, a comment is left out, and any other tag stays as text, so that the words on both sides do not join. Nothing is fetched: a picture alone in its paragraph keeps its relative name, and its file is not copied.

