"""Tegas documents from Python. The rules live in the Rust engine.

A document or file is given as `bytes` or `str`. Every function returns a dict
with `exit-code`: 0 all is right, 1 the document or sealed file has errors,
3 `verify` could not check something. A call that cannot run raises
`TegasError`. Signatures are previews. Do not use them for real sign-offs.
"""

import base64
import json

from . import _native

__all__ = [
    "TegasError",
    "check",
    "check_against",
    "fmt",
    "tree",
    "export",
    "import_file",
    "verify",
]


class TegasError(Exception):
    """The call could not run."""


def _encode(content):
    if content is None:
        return None
    if isinstance(content, str):
        content = content.encode("utf-8")
    return base64.b64encode(content).decode("ascii")


def _files(files):
    return {name: _encode(data) for name, data in (files or {}).items()}


def _call(op, **members):
    request = {"op": op}
    for name, value in members.items():
        if value is not None:
            request[name.replace("_", "-")] = value
    answer = json.loads(_native.call(json.dumps(request)))
    if answer["exit-code"] == 2:
        raise TegasError(answer["error"])
    return answer


def check(document, attachments=None, baseline=None, profiles=None):
    """Lists what is wrong. `attachments` and `profiles`: name to content."""
    return _call(
        "check",
        document=_encode(document),
        attachments=_files(attachments),
        baseline=_encode(baseline),
        profiles=_files(profiles),
    )


def check_against(schema, record, name, data, profiles=None):
    """Checks a JSON, YAML or TOML file against a record of `schema`.

    `diagnostics` lists what is wrong in the file, `schema-diagnostics` what is
    wrong in the schema. Both are always there. If the schema has errors, the
    file is not checked and `diagnostics` is empty."""
    return _call(
        "check",
        document=_encode(schema),
        against=record,
        name=name,
        data=_encode(data),
        profiles=_files(profiles),
    )


def fmt(document):
    """The standard form in `text`, or None if the document is refused."""
    return _call("fmt", document=_encode(document))


def tree(document, positions=True, profiles=None):
    """The document tree in `tree`."""
    return _call(
        "tree",
        document=_encode(document),
        positions=positions,
        profiles=_files(profiles),
    )


def export(
    document,
    to,
    attachments=None,
    baseline=None,
    profiles=None,
    themes=None,
    section=None,
    record=None,
    allow=None,
    tables_only=False,
    embed_source=False,
):
    """Writes `to` (as `tegas export`). `output` is bytes, or None on errors."""
    answer = _call(
        "export",
        document=_encode(document),
        to=to,
        attachments=_files(attachments),
        baseline=_encode(baseline),
        profiles=_files(profiles),
        themes=_files(themes),
        section=section,
        record=record,
        allow=allow,
        tables_only=tables_only,
        embed_source=embed_source,
    )
    if answer["output"] is not None:
        answer["output"] = base64.b64decode(answer["output"])
    # `latex`: the pictures that must be beside the file.
    for item in answer.get("files", []):
        item["data"] = base64.b64decode(item["data"])
    return answer


def import_file(name, content, title=None, use_source=False, themes=None):
    """A draft from a .docx, .xlsx, .md, .yaml, .json or .toml file. Check it."""
    answer = _call(
        "import",
        name=name,
        file=_encode(content),
        title=title,
        use_source=use_source,
        themes=_files(themes),
    )
    answer["draft"] = base64.b64decode(answer["draft"])
    for item in answer["files"]:
        item["data"] = base64.b64decode(item["data"])
    return answer


def verify(
    sealed,
    final_pdf=None,
    trusted=None,
    keys=None,
    newer=None,
    expect_author=None,
    require_profile=None,
    roots=None,
    now=None,
):
    """Checks a sealed file. `newer`: name to content. `roots`: kind to a list
    of DER certificates. Without `trusted` and `keys`, only the built-in list
    is used and there are no provider keys."""
    return _call(
        "verify",
        sealed=_encode(sealed),
        final_pdf=_encode(final_pdf),
        trusted=_encode(trusted),
        keys=_encode(keys),
        newer=[{"name": n, "data": _encode(d)} for n, d in (newer or {}).items()],
        expect_author=expect_author,
        require_profile=require_profile,
        roots={k: [_encode(d) for d in v] for k, v in (roots or {}).items()},
        now=now,
    )
