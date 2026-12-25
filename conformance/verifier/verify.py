"""A second verifier for sealed Tegas files, written from spec/ only.

It has no document engine. It does not check the document rules (SPEC), the
profile rules, or that document.pdf and the final PDF were made from the source.
So it never exits with 0.

    python verify.py --trusted trusted.json --keys keys.json report.tegasx

Needs Python 3.12 or later and the "cryptography" package.
"""

import argparse
import base64
import datetime
import hashlib
import json
import pathlib
import re
import struct
import sys
import unicodedata
import zlib

from cryptography import x509
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, ed25519, padding, rsa
from cryptography.hazmat.primitives.asymmetric.utils import encode_dss_signature

NOT_CHECKED_HERE = [
    "the document rules of SPEC.md, and the list of unused attachments",
    "the profile rules, and the content rules of a custom profile or theme",
    "that document.pdf was made from the source (no engine)",
    "that the final PDF pages were made from the sealed file, and what was added after them",
    "whether the engine version was ever released",
]
if int(unicodedata.unidata_version.split(".")[0]) < 16:  # SPEC section 3 means Unicode 16.0
    NOT_CHECKED_HERE.append("NFC for characters newer than Unicode " + unicodedata.unidata_version)
PAYLOAD_TYPE = "application/vnd.tegas.signature.v1-preview+json"
ALGORITHMS = {"hash": "SHA-256", "signature": "Ed25519", "envelope": "DSSEv1", "tokens": ["RS256", "ES256"]}
CLOCK, KEY_MARGIN, MB = 600, 86400, 1048576
GOOGLE = "https://accounts.google.com"
ENTRA = "https://login.microsoftonline.com/"
PERSONAL_TENANT = "9188040d-6c67-4c5b-b112-36a304b66dad"
PUBLIC_MAIL = set(
    "126.com 163.com aol.com fastmail.com gmail.com gmx.com gmx.de gmx.net googlemail.com hey.com "
    "hotmail.co.id hotmail.com icloud.com live.com mac.com mail.com mail.ru me.com msn.com outlook.co.id "
    "outlook.com pm.me proton.me protonmail.com qq.com rocketmail.com tutanota.com web.de yahoo.co.id "
    "yahoo.co.uk yahoo.com yandex.com yandex.ru ymail.com zoho.com".split()
)
NOT_CHECKED_CODES = {"S3003", "S3005", "S3007", "S4009", "S7004", "S7005", "S7007"}
INT = r"(?:0|[1-9][0-9]*)"
HOST_LABEL = r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
DOMAIN = rf"(?:{HOST_LABEL}\.)+(?![0-9]+$){HOST_LABEL}"
LOCAL = r"[A-Za-z0-9_%+-]+(?:\.[A-Za-z0-9_%+-]+)*"
PROFILE_ID = rf"[a-z][a-z0-9]*(?:-[a-z0-9]+)*@{INT}\.{INT}"
EVIDENCE_SEGMENT = r"[A-Za-z0-9_](?:[A-Za-z0-9_.-]*[A-Za-z0-9_-])?"
HIDDEN = [(0, 8), (0xB, 0x1F), (0x7F, 0x9F), (0xA0, 0xA0), (0xAD, 0xAD), (0x34F, 0x34F), (0x61C, 0x61C),
          (0x115F, 0x1160), (0x1680, 0x1680), (0x17B4, 0x17B5), (0x180B, 0x180F), (0x2000, 0x200F),
          (0x2028, 0x202F), (0x205F, 0x206F), (0x3000, 0x3000), (0x3164, 0x3164), (0xFE00, 0xFE0F),
          (0xFEFF, 0xFEFF), (0xFFA0, 0xFFA0), (0xFFF0, 0xFFFB), (0xE0000, 0xE0FFF), (0xE000, 0xF8FF),
          (0xF0000, 0x10FFFF), (0xFDD0, 0xFDEF)]  # SPEC section 3


class Fail(Exception):
    def __init__(self, code, message=""):
        super().__init__(f"{code} {message}")
        self.code, self.message = code, message


def need(ok, code, message=""):
    if not ok:
        raise Fail(code, message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def lower(text):
    return text.encode().lower().decode()  # ASCII letters only


def when(text):
    need(isinstance(text, str) and re.fullmatch(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ", text), "bad-time")
    return int(datetime.datetime.fromisoformat(text).timestamp())


def stamp_text(seconds):
    return datetime.datetime.fromtimestamp(seconds, datetime.UTC).strftime("%Y-%m-%dT%H:%M:%SZ")


def matches(pattern, value, limit=1 << 20):
    return isinstance(value, str) and len(value) <= limit and re.fullmatch(pattern, value) is not None


def safe_text(value, limit, feeds=False):
    if not (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip(" ")):
        return False
    if feeds:
        if value.startswith("\n") or value.endswith("\n"):
            return False
        value = value.replace("\n", " ")
    return unicodedata.is_normalized("NFC", value) and not any(
        c in "\t\n" or ord(c) & 0xFFFE == 0xFFFE or any(a <= ord(c) <= b for a, b in HIDDEN) for c in value)


# ---- JSON and base64 (section 1) ----

def parse_json(data, code, ours=True):
    """Strict JSON. Documents from providers (ours=False) may hold other numbers."""
    def pairs(items):
        need(len(dict(items)) == len(items), code, "a member is repeated")
        return dict(items)

    def integer(text):
        need(not ours or (matches(INT, text) and len(text) <= 16 and int(text) < 2**53), code, "number")
        return int(text)

    def number(text):
        need(not ours, code, "number")
        return float(text)

    def depth(value, level):
        if isinstance(value, (dict, list)):
            need(level <= 16, code, "nested too deep")
            for item in value.values() if isinstance(value, dict) else value:
                depth(item, level + 1)
        return value

    try:
        need(not data.startswith(b"\xef\xbb\xbf"), code, "byte order mark")
        return depth(json.loads(data.decode(), object_pairs_hook=pairs, parse_int=integer,
                                parse_float=number, parse_constant=number), 1)
    except (ValueError, RecursionError) as error:
        raise Fail(code, "not JSON") from error


def one_spelling(data, code):
    value = parse_json(data, code)
    try:
        again = json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()
    except UnicodeError as error:
        raise Fail(code, "not UTF-8") from error
    need(again == data, code, "not in its one spelling")
    return value


def shape(value, members, code):
    """An object with exactly these members, in this order."""
    need(isinstance(value, dict) and list(value) == members.split(), code, f"members must be {members}")
    return value


def members(value, names, code):
    need(isinstance(value, dict) and set(value) == set(names.split()), code, f"members must be {names}")
    return value


def b64(text, code, url=False, size=None):
    try:
        need(isinstance(text, str), code, "not text")
        if url:
            data = base64.urlsafe_b64decode(text + "=" * (-len(text) % 4))
            again = base64.urlsafe_b64encode(data).rstrip(b"=").decode()
        else:
            data = base64.b64decode(text, validate=True)
            again = base64.b64encode(data).decode()
    except ValueError as error:
        raise Fail(code, "base64") from error
    need(again == text and (size is None or len(data) == size), code, "base64")
    return data


# ---- the container (section 2) ----

def limit_of(name):
    if name.startswith("signatures/"):
        return 131072
    if name.startswith("theme/"):
        return 65536
    if name.startswith("profile/") or name == "statement.json":
        return MB
    return 10485760 if name == "document.tegas" else 100 * MB


def row_of(name):
    """The row of the table in section 2, or None."""
    fixed = {"statement.json": 1, "document.tegas": 2, "document.pdf": 3}
    if name in fixed:
        return fixed[name]
    for row, kind in ((4, "profile"), (5, "theme")):
        if re.fullmatch(rf"{kind}/{PROFILE_ID}\.json", name):
            return row
    if name.startswith("attachments/"):
        path = name[len("attachments/"):]
        ok = len(path) <= 200 and all(re.fullmatch(EVIDENCE_SEGMENT, part) for part in path.split("/"))
        return 6 if ok else None
    return 7 if re.fullmatch(r"signatures/[0-9a-f]{64}\.json", name) else None


def read_zip(data):
    need(len(data) <= 100 * MB, "S1001", "the sealed file is too big")
    need(data[:4] == b"PK\3\4" and len(data) >= 22 and data[-22:-18] == b"PK\5\6", "S1002")
    disk, start_disk, here, total, size, offset, comment = struct.unpack("<HHHHIIH", data[-18:])
    need(disk == start_disk == comment == 0 and here == total, "S1003", "end record")
    end = len(data) - 22
    need(offset + size <= end, "S1002", "directory is cut off")
    need(offset + size == end, "S1004", "bytes after the directory")
    entries, position, expected = [], offset, 0
    for _ in range(total):
        need(position + 46 <= end and data[position:position + 4] == b"PK\1\2", "S1002", "central header")
        central = struct.unpack("<HHHHHHIIIHHHHHII", data[position + 4:position + 46])
        made, version, flags, method, time, date, crc, packed, plain, n_len, extra, note, d, internal, external, local = central
        need((made, version, flags, method, time, date, extra, note, d, internal, external)
             == (20, 20, 0, 0, 0, 33, 0, 0, 0, 0, 0) and packed == plain, "S1003", "central header")
        raw_name = data[position + 46:position + 46 + n_len]
        position += 46 + n_len
        need(local == expected, "S1004", "offset of a local header")
        need(local + 30 <= offset and data[local:local + 4] == b"PK\3\4", "S1002", "local header")
        header = struct.unpack("<HHHHHIIIHH", data[local + 4:local + 30])
        need(header == (20, 0, 0, 0, 33, crc, packed, plain, n_len, 0), "S1003", "headers disagree")
        need(data[local + 30:local + 30 + n_len] == raw_name, "S1003", "names disagree")
        body = local + 30 + n_len
        expected = body + plain
        need(expected <= offset, "S1002", "a file is cut off")
        name = raw_name.decode("utf-8", "replace")
        entries.append((name, body, plain, crc))
    need(position == end, "S1004", "directory size")
    need(expected == offset, "S1004", "bytes before the directory")

    names = [e[0] for e in entries]
    for name in names:
        need(row_of(name), "S1005", ascii(name))
    need(len({n.lower() for n in names}) == len(names), "S1006")
    need(names == sorted(names, key=lambda n: (row_of(n), n.encode())), "S1007")
    signatures = sum(n.startswith("signatures/") for n in names)
    need(signatures <= 300 and len(names) - signatures <= 1000, "S1001", "too many files")
    for name, _, length, _ in entries:
        need(length <= limit_of(name), "S1001", name)
    files = {}
    for name, body, length, crc in entries:
        files[name] = data[body:body + length]
        need(zlib.crc32(files[name]) == crc, "S1008", name)
    for row in range(1, 6):
        need(sum(row_of(n) == row for n in names) == 1, "S1009" if row not in map(row_of, names) else "S1005",
             f"row {row}")
    return files


# ---- the statement (section 3) ----

def provider_ok(value):
    return (matches(r"https://[^?#@ \\]+", value, 200)
            and value[8:].split("/")[0] == value[8:].split("/")[0].lower() and value[8:9] != "/")


def person_ok(p):
    return (matches(rf"{LOCAL}@{DOMAIN}", p["email"], 254) and len(p["email"].split("@")[0]) <= 64
            and provider_ok(p["provider"])
            and (p["user-id"] is None or matches(r"[!-~]{1,200}", p["user-id"]))
            and safe_text(p["name"], 200))


def read_statement(raw):
    need(isinstance(raw, bytes), "S2001")
    s = one_spelling(raw, "S2001")
    need(isinstance(s, dict), "S2001")
    if isinstance(s.get("statement-version"), str):
        other = "algorithms" in s and json.dumps(s["algorithms"]) != json.dumps(ALGORITHMS)
        need(s["statement-version"] == "1-preview" and not other, "S2002", "version or algorithms")
    shape(s, "statement-version algorithms files profile theme title document-version previous author signers engine",
          "S2001")
    need(json.dumps(s["algorithms"]) == json.dumps(ALGORITHMS), "S2002", "algorithms")
    # A wrong JSON type is wrong JSON (section 3).
    need(isinstance(s["statement-version"], str) and isinstance(s["files"], list)
         and isinstance(s["signers"], list), "S2001")
    people = [s["author"], *s["signers"]]
    for item in s["files"]:
        shape(item, "name size sha256", "S2001")
    for person in people:
        shape(person, "email provider user-id name", "S2001")
    text = lambda v: isinstance(v, str)
    text_or_null = lambda v: v is None or text(v)
    need(all(text(f["name"]) and type(f["size"]) is int and text(f["sha256"]) for f in s["files"])
         and all(text(p["email"]) and text(p["provider"]) and text_or_null(p["user-id"]) and text(p["name"])
                 for p in people)
         and all(text(s[m]) for m in ("profile", "theme", "title", "engine"))
         and type(s["document-version"]) is int and text_or_null(s["previous"]), "S2001", "a wrong type")
    names = [f["name"] for f in s["files"]]
    need(all(row_of(n) in (2, 3, 4, 5, 6) for n in names), "S2003", "file name")
    need(names == sorted(set(names), key=lambda n: (row_of(n), n.encode())), "S2003", "file order")
    need(all(matches("[0-9a-f]{64}", f["sha256"]) for f in s["files"]), "S2003")
    need(matches(PROFILE_ID, s["profile"]) and matches(PROFILE_ID, s["theme"]), "S2003", "profile or theme")
    need(safe_text(s["title"], 65536), "S2003", "title")
    version, previous = s["document-version"], s["previous"]
    need(version >= 1, "S2003", "document-version")
    need(previous is None if version == 1 else matches("[0-9a-f]{64}", previous), "S2003", "previous")
    need(1 <= len(s["signers"]) <= 100 and all(map(person_ok, people)), "S2003", "a person")
    need(matches(rf"{INT}\.{INT}\.{INT}", s["engine"], 32)
         and all(int(x) < 2**32 for x in s["engine"].split(".")), "S2003", "engine")
    signers = s["signers"]
    emails = [lower(p["email"]) for p in signers]
    ids = [(p["provider"], p["user-id"]) for p in signers if p["user-id"] is not None]
    need(len(set(emails)) == len(emails) and len(set(ids)) == len(ids), "S2004")
    return s


def front_matter(source):
    lines = source.decode("utf-8-sig", "replace").replace("\r\n", "\n").replace("\r", "\n").split("\n")
    found = {}
    if lines[0].rstrip(" ") == "---":
        for line in lines[1:]:
            if line.rstrip(" ") == "---":
                break
            key, colon, value = line.partition(": ")
            if colon:
                found.setdefault(key, value.strip(" "))
    return found


class Digits(str):
    """A whole number as it is written, of any length."""


def higher_format(data):
    """A theme with a theme-format above 1 is newer, whatever its name is (section 12.1)."""
    def pairs(items):
        need(len(dict(items)) == len(items), "S3004", "a member is repeated")
        return dict(items)

    def constant(text):
        raise ValueError(text)

    def depth(value, level):
        if isinstance(value, (dict, list)):
            need(level <= 64, "S3004", "nested too deep")
            for item in value.values() if isinstance(value, dict) else value:
                depth(item, level + 1)

    if len(data) > 65536 or data.startswith(b"\xef\xbb\xbf"):
        return False
    try:
        value = json.loads(data.decode(), object_pairs_hook=pairs, parse_int=Digits,
                           parse_float=lambda text: None, parse_constant=constant)
        depth(value, 1)
        # Half of a surrogate pair is not a character.
        json.dumps(value, ensure_ascii=False).encode()
    except (Fail, ValueError, RecursionError):
        return False
    number = value.get("theme-format") if isinstance(value, dict) else None
    return isinstance(number, Digits) and number.isdigit() and number not in ("0", "1")


def released_state(kind, identity, data, released, problems):
    """The state of the profile or the theme (section 12.1 step 3)."""
    wrong, newer = ("S3002", "S3003") if kind == "profile" else ("S3004", "S3005")
    name, version = identity.split("@")
    if kind == "theme" and higher_format(data):
        problems.append((newer, f"{kind}/{identity}.json"))
        return "unknown"
    known = {v: h for (n, v), h in released.items() if n == f"{kind}/{name}"}
    if version in known:
        state = "released" if known[version] == sha(data) else "wrong"
    elif known:
        number = lambda v: tuple(map(int, v.split(".")))
        state = "unknown" if number(version) > max(map(number, known)) else "wrong"
    else:
        state = "custom"
    if state == "custom":
        try:
            value = parse_json(data, wrong)
            need(isinstance(value, dict) and f"{value.get('name')}@{value.get('version')}" == identity, wrong)
        except Fail:
            state = "wrong"
    if state == "wrong":
        problems.append((wrong, f"{kind}/{identity}.json"))
    if state == "unknown":
        problems.append((newer, f"{kind}/{identity}.json"))
    return state


# ---- the lists (sections 7 and 8) ----

def read_trusted(data):
    code = "S6005"
    need(len(data) <= 4 * MB, code)
    top = members(parse_json(data, code), "trusted-list-version entries", code)
    version = top["trusted-list-version"]
    need(type(version) is int and version == 1 and isinstance(top["entries"], list), code)
    for e in top["entries"]:
        members(e, "kind issuer tenant client-ids domains user-id-claim source", code)
        source = members(e["source"], "kind address sha256 added", code)
        kind, issuer = e["kind"], e["issuer"]
        need(kind in ("google", "entra", "oidc") and provider_ok(issuer), code)
        need((kind == "google") == (issuer == GOOGLE) and (kind == "entra") == issuer.startswith(ENTRA), code)
        if kind == "entra":
            need(matches(r"[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}", e["tenant"])
                 and issuer == f"{ENTRA}{e['tenant']}/v2.0" and e["tenant"] != PERSONAL_TENANT, code)
        else:
            need(e["tenant"] is None, code)
        ids, domains = e["client-ids"], e["domains"]
        need(isinstance(ids, list) and isinstance(domains, list) and domains, code)
        need(len(ids) <= 20 and (ids or source["kind"] == "built-in")
             and all(matches(r"[!-~]{1,200}", i) for i in ids), code)
        need((domains == ["*"] and kind == "google") or all(matches(DOMAIN, d) for d in domains), code)
        claim = {"google": "sub", "entra": "oid"}.get(kind)
        need(e["user-id-claim"] == claim if claim else matches(r"[A-Za-z0-9_.:/-]{1,64}", e["user-id-claim"]), code)
        need(source["kind"] in ("built-in", "company-file", "imported", "user"), code)
        need(kind == "google" or not PUBLIC_MAIL & set(domains), "S6003")
        try:
            when(source["added"])
        except (Fail, ValueError) as error:
            raise Fail(code, "time") from error
        if source["kind"] in ("built-in", "user"):
            need(source["address"] is None and source["sha256"] is None, code)
        else:
            need(len(domains) == 1 and matches("[0-9a-f]{64}", source["sha256"])
                 and source["address"] == f"https://{domains[0]}/.well-known/tegas-company.json", code)
    return top["entries"]


def public_key(k):
    if k["alg"] == "RS256":
        n, e = b64(k["n"], "S6006", url=True), b64(k["e"], "S6006", url=True)
        need(n[:1] != b"\0" and 2048 <= int.from_bytes(n).bit_length() <= 4096 and e == b"\x01\0\x01", "S6006")
        return rsa.RSAPublicNumbers(65537, int.from_bytes(n)).public_key()
    x, y = (int.from_bytes(b64(k[c], "S6006", url=True, size=32)) for c in "xy")
    try:
        return ec.EllipticCurvePublicNumbers(x, y, ec.SECP256R1()).public_key()
    except ValueError as error:
        raise Fail("S6006", "point is not on the curve") from error


def read_keys(data):
    code = "S6006"
    need(len(data) <= 4 * MB, code)
    top = members(parse_json(data, code), "key-list-version keys", code)
    version = top["key-list-version"]
    need(type(version) is int and version == 1 and isinstance(top["keys"], list), code)
    seen = {}
    for k in top["keys"]:
        need(isinstance(k, dict) and k.get("alg") in ("RS256", "ES256"), code)
        parts = "n e" if k["alg"] == "RS256" else "x y"
        members(k, f"issuer kid alg {parts} first-seen last-seen not-seen-at gone-at source", code)
        need(provider_ok(k["issuer"]) and matches(r"[!-~]{1,200}", k["kid"]), code)
        need(k["source"] in ("provider", "published")
             or (matches(f"company:{DOMAIN}", k["source"])), code)
        try:
            times = {t: when(k[t]) for t in ("first-seen", "last-seen", "not-seen-at", "gone-at") if k[t] is not None}
        except (Fail, ValueError) as error:
            raise Fail(code, "time") from error
        need("first-seen" in times and "last-seen" in times and times["first-seen"] <= times["last-seen"], code)
        first, last = times["first-seen"], times["last-seen"]
        need(times.get("not-seen-at", first - 1) < first and times.get("gone-at", last + 1) > last, code, "time order")
        k["_times"], k["_key"] = times, public_key(k)
        company = k["source"] if k["source"].startswith("company:") else None
        group = (k["issuer"], k["kid"], company)
        if group in seen:
            raise Fail(code if same_key(seen[group], k) else "S6007", "two records for one key ID")
        seen[group] = k
    return top["keys"]


def same_key(a, b):
    return all(a.get(c) == b.get(c) for c in ("alg", "n", "e", "x", "y"))


# ---- signatures (sections 4 and 6) ----

def small_order(key):
    p = 2**255 - 19
    y = (int.from_bytes(key, "little") & (2**255 - 1)) % p
    eighth = 2707385501144840649318225287225658788936804267575313519463743609750303402022
    return y in (0, 1, p - 1, eighth, p - eighth)


def nonce_of(key, salt, record):
    parts = (b"tegas-login-v1-preview", key, salt, record)
    digest = hashlib.sha256(b"".join(len(x).to_bytes(8) + x for x in parts)).digest()
    return base64.urlsafe_b64encode(digest).rstrip(b"=").decode()


def find_person(statement, role, claims, issuer):
    people = [statement["author"]] if role == "author" else statement["signers"]
    for index, person in enumerate(people):
        google = person["provider"] == GOOGLE and issuer in (GOOGLE, GOOGLE[8:])
        if not (issuer == person["provider"] or google):
            continue
        if "email" not in claims:
            if person["user-id"] is not None and person["user-id"] in (claims.get("sub"), claims.get("oid")):
                return index, person
        elif isinstance(claims["email"], str) and lower(claims["email"]) == lower(person["email"]):
            return index, person
    raise Fail("S4007")


def check_signature_file(name, data, statement, statement_hash):
    """Everything that needs no list (section 4.5: a fault here makes the file broken)."""
    need(name == f"signatures/{sha(data)}.json", "S4002")
    top = shape(one_spelling(data, "S4001"), "envelope login timestamp", "S4001")
    envelope = shape(top["envelope"], "payloadType payload signatures", "S4001")
    login = shape(top["login"], "public-key salt token", "S4001")
    need(envelope["payloadType"] == PAYLOAD_TYPE and isinstance(envelope["signatures"], list)
         and len(envelope["signatures"]) == 1, "S4001")
    signature = b64(shape(envelope["signatures"][0], "sig", "S4001")["sig"], "S4001", size=64)
    record_bytes = b64(envelope["payload"], "S4001")
    key = b64(login["public-key"], "S4001", size=32)
    salt = b64(login["salt"], "S4001", size=32)
    token = login["token"]
    need(isinstance(token, str), "S4001")
    stamp = None if top["timestamp"] is None else b64(top["timestamp"], "S4001")
    need(stamp is None or len(stamp) <= 65536, "S4001", "time stamp")

    record = shape(one_spelling(record_bytes, "S4003"), "record-version statement role decision reason", "S4003")
    role, decision, reason = record["role"], record["decision"], record["reason"]
    need(record["record-version"] == "1-preview" and matches("[0-9a-f]{64}", record["statement"])
         and role in ("author", "signer") and decision in ("sign", "reject"), "S4003")
    if decision == "sign":
        need(reason is None, "S4003")
    else:
        need(role == "signer" and safe_text(reason, 2000, feeds=True), "S4003")
    need(record["statement"] == statement_hash, "S4004")

    kind = PAYLOAD_TYPE.encode()
    pae = b"DSSEv1 %d %s %d %s" % (len(kind), kind, len(record_bytes), record_bytes)
    order = 2**252 + 27742317777372353535851937790883648493
    need(not small_order(key) and not small_order(signature[:32]) and int.from_bytes(signature[32:], "little") < order, "S4005")
    try:
        ed25519.Ed25519PublicKey.from_public_bytes(key).verify(signature, pae)
    except (InvalidSignature, ValueError) as error:
        raise Fail("S4005") from error

    parts = token.split(".")
    need(len(token) <= 16384 and len(parts) == 3, "S5001")
    header = parse_json(b64(parts[0], "S5001", url=True), "S5001", ours=False)
    claims = parse_json(b64(parts[1], "S5001", url=True), "S5001", ours=False)
    token_signature = b64(parts[2], "S5001", url=True)
    need(isinstance(header, dict) and isinstance(claims, dict), "S5001")
    need(header.get("alg") in ("RS256", "ES256") and "crit" not in header, "S5002")
    need("typ" not in header or (isinstance(header["typ"], str) and header["typ"].upper() == "JWT"), "S5002")
    index, person = find_person(statement, role, claims, claims.get("iss"))
    need(claims.get("nonce") == nonce_of(key, salt, record_bytes), "S4006")
    return {"file": name, "role": role, "index": index, "person": person, "decision": decision, "reason": reason,
            "header": header, "claims": claims, "signed": f"{parts[0]}.{parts[1]}".encode(),
            "token-signature": token_signature, "token": token.encode(), "signature": signature, "stamp": stamp}


def check_login(s, entries, keys, now):
    """Steps 5 to 8 of section 6. Fills in who vouches."""
    claims, header, person = s["claims"], s["header"], s["person"]
    issuer = person["provider"]
    domain = lower(person["email"].split("@")[1])
    found = [e for e in entries if e["issuer"] == issuer]
    need(found, "S5003")
    found = [e for e in found if e["domains"] == ["*"] or domain in e["domains"]]
    need(found, "S5005")
    audience, azp = claims.get("aud"), claims.get("azp")
    if isinstance(audience, list) and len(audience) == 1:
        audience = audience[0]
    found = [e for e in found if audience in e["client-ids"] and ("azp" not in claims or azp in e["client-ids"])]
    need(found, "S5006")
    entry = found[0]

    records = [k for k in keys if k["issuer"] == issuer and k["kid"] == header.get("kid")]
    company = f"company:{domain}"
    own = [k for k in records if not k["source"].startswith("company:")]
    theirs = [] if issuer == GOOGLE else [k for k in records if k["source"] == company]
    need(own or theirs, "S5007")
    key = (own or theirs)[0]
    records = own + [k for k in theirs if own and same_key(k, key)] if own else theirs
    need(key["alg"] == header["alg"], "S5009")
    try:
        if header["alg"] == "RS256":
            key["_key"].verify(s["token-signature"], s["signed"], padding.PKCS1v15(), hashes.SHA256())
        else:
            raw = s["token-signature"]
            need(len(raw) == 64, "S5010")
            der = encode_dss_signature(int.from_bytes(raw[:32]), int.from_bytes(raw[32:]))
            key["_key"].verify(der, s["signed"], ec.ECDSA(hashes.SHA256()))
    except InvalidSignature as error:
        raise Fail("S5010") from error

    iat, exp, nbf = claims.get("iat"), claims.get("exp"), claims.get("nbf")
    whole = lambda v: type(v) is int and 0 <= v < 2**53
    need(whole(iat) and whole(exp) and 0 < exp - iat <= 86400 and iat <= now + CLOCK, "S5012")
    need("nbf" not in claims or (whole(nbf) and nbf <= iat + CLOCK), "S5012")

    def covers(times):
        start = times.get("not-seen-at")
        end = times.get("gone-at", times["last-seen"])
        return (start is None or iat >= start - KEY_MARGIN) and iat <= end + KEY_MARGIN

    used = next((k for k in records if covers(k["_times"])), None)
    need(used, "S5011")

    present, email, kind = "email" in claims, claims.get("email"), entry["kind"]
    truths = [True, "true"] + (["1", 1] if kind == "entra" else [])
    true = lambda v: any(type(v) is type(t) and v == t for t in truths)
    if kind == "entra":
        need(claims.get("tid") == entry["tenant"] and entry["tenant"] != PERSONAL_TENANT, "S5008")
    if person["user-id"] is not None:
        need(claims.get(entry["user-id-claim"]) == person["user-id"], "S5015")
    if present:
        need(isinstance(email, str) and lower(email) == lower(person["email"]), "S5015")
    need(present or (kind != "google" and person["user-id"] is not None), "S5016")
    if kind == "entra":
        need(all(true(claims[c]) for c in ("email_verified", "xms_edov") if c in claims), "S5013")
    elif present:
        need(true(claims.get("email_verified")), "S5013")
    if kind == "google" and domain not in ("gmail.com", "googlemail.com"):
        need(isinstance(claims.get("hd"), str) and lower(claims["hd"]) == domain, "S5014")

    s["iat"], s["entry"], s["key"] = iat, entry, used
    s["registration"] = audience
    s["vouched-by"] = "company admin" if kind != "google" and person["user-id"] is None else "login provider"


# ---- CMS SignedData, for time stamps (section 9) and PDF signatures (12.3) ----

def der(data, limit=None):
    """Splits DER bytes into (tag, content, whole) triples, at most `limit` of them."""
    out, at = [], 0
    while at < len(data) and len(out) != limit:
        tag, length, body = data[at], data[at + 1], at + 2
        if length & 0x80:
            count = length & 0x7F
            if not 0 < count <= 4 or data[body:body + 1] == b"\0":
                raise ValueError("length")
            length, body = int.from_bytes(data[body:body + count]), body + count
            if length < 0x80:
                raise ValueError("length is not in its shortest form")
        if body + length > len(data):
            raise ValueError("cut off")
        out.append((tag, data[body:body + length], data[at:body + length]))
        at = body + length
    return out


def seq(item):
    if item[0] not in (0x30, 0x31, 0xA0):
        raise ValueError("not a sequence")
    return der(item[1])


def oid(item):
    values, number = [], 0
    for byte in item[1]:
        number = number * 128 + (byte & 0x7F)
        if not byte & 0x80:
            values.append(number)
            number = 0
    first = min(values[0] // 40, 2)
    return ".".join(map(str, [first, values[0] - 40 * first, *values[1:]]))


DIGESTS = {"2.16.840.1.101.3.4.2.1": hashes.SHA256, "2.16.840.1.101.3.4.2.2": hashes.SHA384,
           "2.16.840.1.101.3.4.2.3": hashes.SHA512}


# Signature algorithm: the kind of key, and the hash. None is the hash of the digest algorithm.
SCHEMES = {"1.2.840.113549.1.1.1": ("rsa", None), "1.2.840.113549.1.1.11": ("rsa", hashes.SHA256),
           "1.2.840.113549.1.1.12": ("rsa", hashes.SHA384), "1.2.840.113549.1.1.13": ("rsa", hashes.SHA512),
           "1.2.840.10045.4.3.2": ("ec", hashes.SHA256), "1.2.840.10045.4.3.3": ("ec", hashes.SHA384),
           "1.2.840.10045.4.3.4": ("ec", hashes.SHA512)}


def exactly(item, tag, *tags):
    """The values inside `item`. It has `tag`, and they have these tags and no more."""
    found = der(item[1])
    if item[0] != tag or [value[0] for value in found] != list(tags):
        raise ValueError("form")
    return found


def small(item):
    """A positive whole number of at most 3 bytes, in DER."""
    body = item[1]
    if item[0] != 0x02 or not body or body[0] >= 0x80 or (len(body) > 1 and body[0] == 0 and body[1] < 0x80):
        raise ValueError("not a number")
    value = int.from_bytes(body)
    if value >= 2**24:
        raise ValueError("too large")
    return value


def algorithm_of(item):
    """The object identifier of an AlgorithmIdentifier. Parameters other than NULL are refused."""
    parts = seq(item)
    if item[0] != 0x30 or len(parts) > 2 or parts[0][0] != 0x06 or any(p[0] != 0x05 or p[1] for p in parts[1:]):
        raise ValueError("parameters")
    return oid(parts[0])


def digest_of(algorithm, data):
    worker = hashes.Hash(algorithm)
    worker.update(data)
    return worker.finalize()


def read_time(item):
    """DER: all digits and `Z`. A GeneralizedTime may have a fraction, which is cut off."""
    text = item[1].decode("ascii")
    pattern = r"\d{12}Z" if item[0] == 0x17 else r"\d{14}(\.\d+)?Z"
    if item[0] not in (0x17, 0x18) or not re.fullmatch(pattern, text):
        raise ValueError("not a time")
    if item[0] == 0x17:  # UTCTime
        text = ("19" if int(text[:2]) >= 50 else "20") + text
    moment = datetime.datetime.strptime(text[:14], "%Y%m%d%H%M%S").replace(tzinfo=datetime.UTC)
    return int(moment.timestamp())


class Signed:
    """One CMS SignedData with one signer."""

    def __init__(self, data):
        outer = der(data)
        if len(outer) != 1:
            raise ValueError("bytes behind the value")
        kind, content = exactly(outer[0], 0x30, 0x06, 0xA0)
        if oid(kind) != "1.2.840.113549.1.7.2":
            raise ValueError("not SignedData")
        signed_data = exactly(content, 0xA0, 0x30)[0]
        fields = der(signed_data[1])
        tags = [field[0] for field in fields]
        # Between the content and the signer: certificates, CRLs, both or neither.
        if not (signed_data[0] == 0x30 and tags[:3] == [0x02, 0x31, 0x30] and tags[-1] == 0x31
                and len(tags) > 3 and tags[3:-1] in ([], [0xA0], [0xA1], [0xA0, 0xA1])):
            raise ValueError("form of SignedData")
        small(fields[0])
        inner = der(fields[2][1])
        inside = [value[0] for value in inner] == [0x06, 0xA0]
        self.content_type = oid(exactly(fields[2], 0x30, 0x06, *([0xA0] if inside else []))[0])
        self.content = exactly(inner[1], 0xA0, 0x04)[0][1] if inside else None
        self.certificates = []
        for field in fields[3:-1]:
            if field[0] == 0xA0:
                self.certificates = read_certificates([c[2] for c in der(field[1])])
        info = exactly(fields[-1], 0x31, 0x30)[0]
        unsigned = [0xA1] if [value[0] for value in der(info[1])][6:] == [0xA1] else []
        info = exactly(info, 0x30, 0x02, 0x30, 0x30, 0xA0, 0x30, 0x04, *unsigned)
        if small(info[0]) != 1:
            raise ValueError("a version is wrong")
        issuer, serial = exactly(info[1], 0x30, 0x30, 0x02)  # version 1 names the certificate this way
        self.digest = DIGESTS[algorithm_of(info[2])]()
        self.to_sign = b"\x31" + info[3][2][1:]
        found = [(oid(seq(a)[0]), seq(seq(a)[1])) for a in der(info[3][1])]
        names = [name for name, _ in found]
        # An attribute that is there twice, or has not one value, counts as missing.
        self.attributes = {name: values for name, values in found if names.count(name) == 1 and len(values) == 1}
        self.scheme = SCHEMES.get(algorithm_of(info[4]))
        self.signature = info[5][1]
        found = [c for c in self.certificates
                 if c.serial_number == int.from_bytes(serial[1]) and c.issuer.public_bytes() == issuer[2]]
        # Without it the signature cannot be checked, but it can be read (section 12.3).
        self.signer = found[0] if found else None

    def verify(self, content):
        """The message digest, the content type and the signature."""
        digest, kind = (self.attributes.get(f"1.2.840.113549.1.9.{n}") for n in (4, 3))
        if not (digest and digest[0][:2] == (0x04, digest_of(self.digest, content))
                and kind and kind[0][0] == 0x06 and oid(kind[0]) == self.content_type):
            raise InvalidSignature
        if not self.scheme or not self.signer:
            raise ValueError("algorithm not listed, or no certificate")
        kind, algorithm = self.scheme
        algorithm = algorithm() if algorithm else self.digest
        if not isinstance(self.signer.public_key(), KEY_KINDS[kind]):
            raise ValueError("the key does not fit the algorithm")
        check_with(self.signer.public_key(), self.signature, self.to_sign, algorithm)


def extensions(cert):
    """Object identifier: (critical, value). The values are not read here (section 12.3)."""
    found = {}
    for field in seq(der(cert.tbs_certificate_bytes)[0]):
        if field[0] != 0xA3:
            continue
        for one in der(exactly(field, 0xA3, 0x30)[0][1]):
            critical = [value[0] for value in der(one[1])] == [0x06, 0x01, 0x04]
            parts = exactly(one, 0x30, 0x06, *([0x01] if critical else []), 0x04)
            name = oid(parts[0])
            if name in found:
                raise ValueError("an extension is there twice")
            found[name] = (critical and parts[1][1] != b"\0", parts[-1][1])
    return found


def read_certificate(data):
    """Raises if it cannot be read: its X.509 structure only, with any signature algorithm (section 12.3)."""
    cert = x509.load_der_x509_certificate(data)
    # These are read only when asked for.
    _ = cert.subject, cert.issuer, cert.serial_number, extensions(cert)
    _ = cert.not_valid_before_utc, cert.not_valid_after_utc
    outside, inside = seq(der(data)[0])[1], seq(der(cert.tbs_certificate_bytes)[0])[2]
    if cert.version != x509.Version.v3 or oid(seq(outside)[0]) != oid(seq(inside)[0]):
        raise ValueError("not a version 3 certificate with one algorithm")
    return cert


def read_certificates(items):
    """At most 20. One that cannot be read is left out (section 12.3)."""
    out = []
    for item in items:
        try:
            cert = read_certificate(item)
        except Exception:
            continue
        if len(out) < 20:
            out.append(cert)
    return out


def read_root(data):
    """A root that the verifier supplied. One that cannot be used is S6011 (section 9)."""
    try:
        cert = read_certificate(data)
        if usable_key(cert.public_key()) and uncompressed(cert):
            return cert
    except Exception as error:
        raise Fail("S6011", "a root certificate cannot be read") from error
    raise Fail("S6011", "a root certificate has a key that cannot be used")


def usable_key(key):
    """The keys of section 12.3."""
    if isinstance(key, rsa.RSAPublicKey):
        return 2048 <= key.key_size <= 4096 and key.public_numbers().e == 65537
    return isinstance(key, ec.EllipticCurvePublicKey) and key.curve.name in CURVES


def uncompressed(cert):
    """False for an EC key written as a compressed point, which is refused."""
    if not isinstance(cert.public_key(), ec.EllipticCurvePublicKey):
        return True
    info = seq(seq(der(cert.tbs_certificate_bytes)[0])[6])
    return info[1][1][1] == 4


# The hashes that go with each curve (section 12.3).
CURVES = {"secp256r1": ("sha256",), "secp384r1": ("sha384", "sha512")}


KEY_KINDS = {"rsa": rsa.RSAPublicKey, "ec": ec.EllipticCurvePublicKey}


def check_with(key, signature, data, algorithm):
    if not usable_key(key):
        raise ValueError("key not listed")
    if isinstance(key, rsa.RSAPublicKey) and getattr(algorithm, "name", None) in ("sha256", "sha384", "sha512"):
        key.verify(signature, data, padding.PKCS1v15(), algorithm)
    elif isinstance(key, ec.EllipticCurvePublicKey) and algorithm.name in CURVES.get(key.curve.name, ()):
        key.verify(signature, data, ec.ECDSA(algorithm))
    else:
        raise ValueError("algorithm not listed")


BASIC_CONSTRAINTS, KEY_USAGE, EXTENDED_KEY_USAGE = "2.5.29.19", "2.5.29.15", "2.5.29.37"
# The only ones that may be critical (section 12.3). The last two are policies and subject alternative name.
KNOWN_EXTENSIONS = (BASIC_CONSTRAINTS, KEY_USAGE, EXTENDED_KEY_USAGE, "2.5.29.32", "2.5.29.17")


def may(found, bit):
    """Whether the key usage allows a bit of its first byte. Without the extension all is allowed."""
    if KEY_USAGE not in found:
        return True
    try:
        value = der(found[KEY_USAGE][1], 1)[0]
        return value[0] == 0x03 and len(value[1]) > 1 and value[1][1] & bit != 0
    except Exception:  # a value that cannot be read allows nothing
        return False


def path_limit(found):
    """How many CAs may be below a CA of these extensions. None if it is not a CA."""
    try:
        whole = der(found[BASIC_CONSTRAINTS][1])
        if len(whole) != 1 or whole[0][0] != 0x30:
            return None
        parts, ca = der(whole[0][1]), False
        if parts and parts[0][0] == 0x01:
            ca, parts = parts[0][1] == b"\xff", parts[1:]
        if not ca or len(parts) > 1:
            return None
        return small(parts[0]) if parts else 2**24
    except Exception:
        return None


def chains(leaf, others, roots, at):
    """True if the chain from leaf ends at a supplied root (section 12.3)."""
    moment = datetime.datetime.fromtimestamp(at, datetime.UTC)

    def valid(cert):
        try:
            return (uncompressed(cert) and cert.not_valid_before_utc <= moment <= cert.not_valid_after_utc
                    and not any(critical and name not in KNOWN_EXTENSIONS
                                for name, (critical, _) in extensions(cert).items()))
        except Exception:
            return False

    def issued(issuer, cert, below):
        """Whether `issuer` is a CA for `cert`, with `below` CAs between it and the signer."""
        try:
            found = extensions(issuer)
            limit = path_limit(found)
            if not (issuer.subject == cert.issuer and limit is not None and limit >= below
                    and may(found, 0x04) and uncompressed(issuer)):
                return False
            # The algorithm that the certificate names, which must fit the key.
            kind, algorithm = SCHEMES[algorithm_of(seq(der(cert.public_bytes(serialization.Encoding.DER))[0])[1])]
            if not (algorithm and isinstance(issuer.public_key(), KEY_KINDS[kind])):
                return False
            check_with(issuer.public_key(), cert.signature, cert.tbs_certificate_bytes, algorithm())
        except Exception:  # a key or an algorithm that cannot be used issued nothing
            return False
        return True

    # The first that fits is taken, and there is no going back.
    current, used = leaf, [leaf]
    for below in range(6):
        if not valid(current):
            return False
        if current in roots:
            return True
        # A root that is not valid then is skipped, as an embedded one is.
        if any(valid(r) and issued(r, current, below) for r in roots):
            return below < 5
        current = next((c for c in others if c not in used and valid(c) and issued(c, current, below)), None)
        if current is None:
            return False
        used.append(current)
    return False


def check_timestamp(s, roots):
    """Returns (time, confirmed). Raises S4008 if the signature file is broken."""
    iat = s["claims"].get("iat")
    try:
        signed = Signed(s["stamp"])
        whole = der(signed.content)
        need(len(whole) == 1 and whole[0][0] == 0x30, "S4008")
        info = der(whole[0][1], 5)  # what follows the time is not read
        need([part[0] for part in info] == [0x02, 0x06, 0x30, 0x02, 0x18] and info[0][1] == b"\1", "S4008", "form")
        imprint = seq(info[2])
        parts = (b"tegas-timestamp-v1-preview", s["signature"], s["token"])
        stamped = hashlib.sha256(b"".join(len(x).to_bytes(8) + x for x in parts)).digest()
        need(signed.content_type == "1.2.840.113549.1.9.16.1.4", "S4008")
        need(algorithm_of(imprint[0]) == "2.16.840.1.101.3.4.2.1" and imprint[1][0] == 0x04
             and imprint[1][1] == stamped, "S4008", "hash")
        at = read_time(info[4])
        need(type(iat) is int and iat - CLOCK <= at <= iat + 86400, "S4008", "time")
        need(oid(signed.attributes["1.2.840.113549.1.9.3"][0]) == signed.content_type, "S4008")
        v2 = signed.attributes.get("1.2.840.113549.1.9.16.2.47")
        attribute = v2 or signed.attributes["1.2.840.113549.1.9.16.2.12"]
        first = seq(seq(seq(attribute[0])[0])[0])
        algorithm = hashes.SHA256() if v2 else hashes.SHA1()
        if first[0][0] == 0x30:  # ESSCertIDv2 with its own algorithm
            algorithm = DIGESTS[oid(seq(first[0])[0])]()
        cert_hash = first[1] if first[0][0] == 0x30 else first[0]
        need(cert_hash[1] == signed.signer.fingerprint(algorithm), "S4008", "certificate")
        signed.verify(signed.content)
        need(uncompressed(signed.signer), "S4008", "key")
        # Without the usage `timeStamping` alone and critical, the time stamp is only not confirmed.
        critical, value = extensions(signed.signer).get(EXTENDED_KEY_USAGE, (False, b""))
        # One value that holds `timeStamping` and nothing else.
        if not (critical and value == bytes.fromhex("300a06082b06010505070308")):
            return at, False
        return at, chains(signed.signer, signed.certificates, roots, at)
    except Fail:
        raise
    except Exception as error:
        raise Fail("S4008", "the time stamp cannot be read") from error


def pdf_signature(match, final, start, roots, now):
    """One /ByteRange found after the marker."""
    out = {"kind": "other", "state": "not-confirmed", "subject": None, "issuer": None, "time": None,
           "covers-whole-file": False}
    array = re.compile(rb"\s*\[\s*0\s+(\d{1,10})\s+(\d{1,10})\s+(\d{1,10})\s*\]").match(final, start + match.end())
    if not array:
        return out
    b, c, d = map(int, array.groups())
    hole = final[b:c]
    if not (start <= b < c and c + d <= len(final) and re.fullmatch(rb"<[0-9A-Fa-f]*>", hole)):
        return out
    try:
        blob = bytes.fromhex(hole[1:-1].decode())
        total = len(der_first(blob))
        signed = Signed(blob[:total])
    except Exception:
        return out  # cannot be read: "other"
    out["covers-whole-file"] = c + d == len(final)
    signer = signed.signer
    names = [signer.subject.rfc4514_string().lower(), signer.issuer.rfc4514_string().lower()] if signer else []
    every = " ".join(n.rfc4514_string().lower() for c_ in signed.certificates for n in (c_.subject, c_.issuer))
    if any(w in n for w in ("meterai", "peruri") for n in names):
        out["kind"] = "e-meterai"
    elif any(w in every for w in ("psre", "root ca indonesia", "kominfo", "komdigi")):
        out["kind"] = "certified"
    if signer:
        out["subject"], out["issuer"] = map(subject_text, (signer.subject, signer.issuer))
    try:
        at = now
        try:  # one that is missing or cannot be read gives the present time
            at = read_time(signed.attributes["1.2.840.113549.1.9.5"][0])
            out["time"] = stamp_text(at)
        except Exception:
            at = now
        if signed.content_type != "1.2.840.113549.1.7.1" or signed.content is not None:
            raise ValueError("not a detached signature of data")
        signed.verify(final[:b] + final[c:c + d])
        trusted = (may(extensions(signed.signer), 0x80 | 0x40)
                   and chains(signed.signer, signed.certificates, roots.get(out["kind"], []), at))
        out["state"] = "confirmed" if trusted else "not-confirmed"
    except InvalidSignature:
        out["state"] = "broken"
    except Exception:
        out["state"] = "not-confirmed"
    return out


def subject_text(name):
    """All texts of a name, joined by commas (section 12.3)."""
    hidden = lambda c: c in "\t\n" or ord(c) & 0xFFFE == 0xFFFE or any(a <= ord(c) <= b for a, b in HIDDEN)
    return ", ".join("".join("?" if hidden(c) else c for c in str(part.value)[:200]) for part in name)


def der_first(blob):
    """The first DER value, without the zero bytes behind it."""
    count = blob[1] & 0x7F if blob[1] & 0x80 else 0
    length = int.from_bytes(blob[2:2 + count]) if count else blob[1]
    total = 2 + count + length
    if total > len(blob) or any(blob[total:]):
        raise ValueError("bytes behind the value")
    return blob[:total]


# ---- verify (sections 10 and 12) ----

def person_result(person, group, unconfirmed):
    out = {"email": person["email"], "name": person["name"], "provider": person["provider"],
           "user-id": person["user-id"], "state": "missing", "reason": None, "time": None,
           "login": "not-confirmed" if unconfirmed else None, "login-code": None, "registration": None,
           "vouched-by": None, "source": None, "key-source": None, "timestamp": None}
    if unconfirmed and not group:
        out["login-code"] = unconfirmed[0]["login-code"]
    if group:
        decisions = {s["decision"] for s in group}
        out["state"] = "both" if len(decisions) == 2 else {"sign": "signed", "reject": "rejected"}[decisions.pop()]
        first = min(group, key=lambda s: (s["decision"] != "reject", s["iat"], s["file"]))
        out.update({"reason": first["reason"], "time": stamp_text(first["iat"]), "login": "confirmed",
                    "registration": first["registration"], "vouched-by": first["vouched-by"],
                    "source": first["entry"]["source"]["kind"], "key-source": first["key"]["source"],
                    "timestamp": first.get("time-stamp")})
    return out


def verify(sealed, o):
    """Returns the output of section 12.4. o has entries, keys, roots, released and now."""
    problems = []  # (code, file)
    out = {"verify-version": "1-preview", "status": "preview", "exit-code": 1, "complete": False,
           "content-unchanged": "no", "pdf-matches-source": "not-checked",
           "final-pdf": "none-supplied" if o.final is None else "not-checked",
           "statement": None, "title": None, "document-version": None, "previous": None, "engine": None,
           "profile": None, "theme": None, "author": None, "signers": [], "signed": 0, "required": 0,
           "missing": [], "rejected": [], "unconfirmed": [], "logins-confirmed": 0, "logins": 0,
           "certified": "none-supplied" if o.final is None else "not-checked", "pdf-signatures": [],
           "newer-version": "none-supplied", "newer-version-notes": [], "unused-attachments": None}
    out["_counted-all"], out["_broken"] = False, False
    try:
        files = read_zip(sealed)
        statement = read_statement(files["statement.json"])
    except Fail as fail:
        problems.append((fail.code, "statement.json" if fail.code.startswith("S2") else None))
        newer_versions(out, None, o)
        return finish(out, problems, o, sealed, None)
    statement_hash = sha(files["statement.json"])
    out.update({"statement": statement_hash, "title": statement["title"], "content-unchanged": "yes",
                "document-version": statement["document-version"], "previous": statement["previous"],
                "engine": statement["engine"], "required": len(statement["signers"])})

    listed = {f["name"]: f for f in statement["files"]}
    actual = {n: d for n, d in files.items() if row_of(n) not in (1, 7)}
    for name in actual:
        if name not in listed:
            problems.append(("S1010", name))
    for name, item in listed.items():
        if name not in actual or item["size"] != len(actual[name]) or item["sha256"] != sha(actual[name]):
            problems.append(("S1011", name))
    if problems:
        out["content-unchanged"] = "no"

    matter = front_matter(files["document.tegas"])
    theme = matter.get("theme", "straventa@1.0")
    identities = {}
    for kind in ("profile", "theme"):
        name = next(n for n in files if n.startswith(f"{kind}/"))
        identities[kind] = name[len(kind) + 1:-len(".json")]
    if (statement["profile"], statement["theme"]) != (identities["profile"], identities["theme"]):
        problems.append(("S2005", "statement.json"))
        out["content-unchanged"] = "no"
    if (matter.get("title"), matter.get("profile"), theme) != (statement["title"], statement["profile"],
                                                              statement["theme"]):
        problems.append(("S2005", "document.tegas"))
    for kind, identity in identities.items():
        data = files[f"{kind}/{identity}.json"]
        out[kind] = {"id": statement[kind],
                     "state": released_state(kind, identity, data, o.released, problems)}
    out["profile"]["rules"] = "not-checked"
    problems.append(("S3007", "document.pdf"))

    good, claims = [], []  # confirmed, and not broken
    for name, data in files.items():
        if row_of(name) != 7:
            continue
        try:
            s = check_signature_file(name, data, statement, statement_hash)
            at = check_timestamp(s, o.roots["timestamp"]) if s["stamp"] is not None else None
        except Fail as fail:
            problems.append((fail.code, name))
            out["_broken"] = True
            continue
        except Exception:
            problems.append(("S4001", name))
            out["_broken"] = True
            continue
        claims.append(s)
        try:
            check_login(s, o.entries, o.keys, o.now)
        except Fail as fail:
            s["login-code"] = fail.code
            problems.append((fail.code, name))
            out["unconfirmed"].append({"file": name, "role": s["role"], "email": s["person"]["email"],
                                       "provider": s["person"]["provider"], "decision": s["decision"],
                                       "login-code": fail.code})
            continue
        if at:
            s["time-stamp"] = {"state": "confirmed" if at[1] else "not-confirmed", "time": stamp_text(at[0])}
            if not at[1]:
                problems.append(("S4009", name))
        good.append(s)

    slots = [("author", 0, statement["author"])] + [("signer", i, p) for i, p in enumerate(statement["signers"])]
    results, claimed = [], True
    for role, index, person in slots:
        mine = [s for s in good if (s["role"], s["index"]) == (role, index)]
        all_mine = [s for s in claims if (s["role"], s["index"]) == (role, index)]
        results.append(person_result(person, mine, [s for s in all_mine if "login-code" in s]))
        claimed = claimed and {s["decision"] for s in all_mine} == {"sign"}
        out["logins-confirmed"] += bool(mine)
        out["logins"] += bool(all_mine)
    out["_counted-all"] = claimed
    out["author"], out["signers"] = results[0], results[1:]
    if out["author"]["state"] != "signed":
        problems.append(("S4010", None))
    for p in out["signers"]:
        if p["state"] == "signed":
            out["signed"] += 1
        else:
            problems.append(({"missing": "S4011", "rejected": "S4012", "both": "S4013"}[p["state"]], None))
    out["missing"] = [p["email"] for p in out["signers"] if p["state"] == "missing"]
    out["rejected"] = [p["email"] for p in out["signers"] if p["state"] in ("rejected", "both")]
    out["complete"] = out["author"]["state"] == "signed" and out["signed"] == out["required"]

    if o.expect_author is not None and lower(o.expect_author) != lower(statement["author"]["email"]):
        problems.append(("S3011", None))
    if o.require_profile is not None and not (statement["profile"] == o.require_profile
                                  and out["profile"]["state"] in ("released", "custom")):
        problems.append(("S3010", None))
    newer_versions(out, statement, o)
    return finish(out, problems, o, sealed, files)


def newer_versions(out, statement, o):
    if not o.others:
        return
    if statement is None:
        out["newer-version"] = "not-confirmed"
        return
    base = sha(json.dumps(statement, separators=(",", ":"), ensure_ascii=False).encode())
    quiet = argparse.Namespace(**{**vars(o), "others": [], "final": None, "expect_author": None,
                                  "require_profile": None})
    others, notes = [], {}
    for path, data in o.others:
        try:
            other = read_statement(read_zip(data)["statement.json"])
            result = verify(data, quiet)
            others.append((path, other, result))
        except Fail as fail:
            notes[path] = f"cannot be read: {fail.code}"
    linked, grew = {base}, True
    while grew:
        grew = False
        for _, other, result in others:
            if other["previous"] in linked and result["statement"] not in linked:
                linked.add(result["statement"])
                grew = True
    author = statement["author"]
    supplied = False
    for path, other, result in others:
        same = (lower(other["author"]["email"]), other["author"]["provider"]) == (
            lower(author["email"]), author["provider"])
        if result["statement"] != base and result["statement"] in linked:
            if result["content-unchanged"] == "yes" and same and result["author"]["state"] == "signed":
                supplied = True
            else:
                notes[path] = "linked, but not confirmed"
        elif same and other["document-version"] > statement["document-version"]:
            notes[path] = "a higher version by the same author that is not linked"
    out["newer-version"] = "supplied" if supplied else "not-confirmed" if notes else "none-supplied"
    out["newer-version-notes"] = [f"{path}: {note}" for path, note in notes.items()]


def final_pdf(out, problems, o, sealed, files):
    final = o.final
    if len(final) > 200 * MB:
        problems.append(("S1001", None))
        out["final-pdf"] = "does-not-match"
        return
    pdf = files.get("document.pdf")
    if pdf is None or not final.startswith(pdf):
        code = "S7002"
    else:
        marker = re.compile(rf"\n%tegas-final 1-preview engine={INT}\.{INT}\.{INT} attach=(no|yes)\n".encode())
        found = marker.match(final, len(pdf))
        # "S1001 to S3008" (section 12.2): not what the user asked for, S3010 and S3011.
        failed = any(c not in NOT_CHECKED_CODES and "S1001" <= c <= "S3008" for c, _ in problems)
        code = "S7003" if not found else "S7002" if failed or out["_broken"] or not out["_counted-all"] else "S7004"
    problems.append((code, None))
    if code != "S7004":
        out["final-pdf"] = "does-not-match"
        return
    start = found.end()
    added = final[start:]
    if found.group(1) == b"yes":
        added = added.replace(sealed, bytes(len(sealed)), 1)
    name = b"/" + b"".join(b"(?:%c|#%02X|#%02x)" % (c, c, c) for c in b"ByteRange")
    hits = list(re.finditer(name, added))
    signatures = [pdf_signature(h, final, start, o.roots, o.now) for h in hits[:50]]
    out["pdf-signatures"] = signatures
    profile = out["profile"]
    contract = profile["id"] == "contract@1.0" and profile["state"] == "released"
    if len(hits) > 50:
        problems.append(("S7006", None))
    for s in signatures:
        allowed = s["kind"] == "e-meterai" or (s["kind"] == "certified" and contract)
        if s["state"] == "broken" or not allowed:
            problems.append(("S7006", None))
        elif s["state"] == "not-confirmed":
            problems.append(("S7007", None))
    certified = {s["state"] for s in signatures if s["kind"] == "certified"}
    out["certified"] = "no" if not certified else "confirmed" if certified == {"confirmed"} else "not-confirmed"


def finish(out, problems, o, sealed, files):
    # Nothing is compared with a sealed file that cannot be read (section 2.2).
    if o.final is not None and files is not None:
        final_pdf(out, problems, o, sealed, files)
    del out["_counted-all"], out["_broken"]
    out["problems"] = [{"code": c, "result": "not-checked" if c in NOT_CHECKED_CODES else "failed", "file": f}
                       for c, f in problems]
    # Never 0: the engine checks are missing.
    out["exit-code"] = 1 if any(p["result"] == "failed" for p in out["problems"]) else 3
    out["note"] = "Facts and legal terms were not checked."
    out["not-checked-here"] = NOT_CHECKED_HERE
    return out


def read_released(paths):
    """The SHA256SUMS files that SPEC sections 14.5 and 15 point to."""
    released = {}
    for path in map(pathlib.Path, paths):
        for line in path.read_text().splitlines():
            found = re.fullmatch(rf"([0-9a-f]{{64}}) [ *](?:.*/)?([a-z0-9-]+)@({INT}\.{INT})\.json", line)
            if found:
                kind = "theme" if path.parent.name == "themes" else "profile"
                released[(f"{kind}/{found[2]}", found[3])] = found[1]
    if not released:
        raise OSError("no released profiles or themes found")
    return released


def main():
    root = pathlib.Path(__file__).resolve().parents[2]
    p = argparse.ArgumentParser(description="Partial verifier of sealed Tegas files. It never gives exit code 0.")
    p.add_argument("sealed")
    p.add_argument("--trusted", required=True)
    p.add_argument("--keys", required=True)
    p.add_argument("--final")
    p.add_argument("--newer", action="append", default=[])
    p.add_argument("--expect-author")
    p.add_argument("--require-profile")
    for kind in ("timestamp", "emeterai", "certified"):
        p.add_argument(f"--root-{kind}", action="append", default=[])
    p.add_argument("--now", help="the present time, such as 2026-12-24T10:00:00Z")
    p.add_argument("--released", nargs="+",
                   default=[root / "profiles/SHA256SUMS", root / "themes/SHA256SUMS"])
    a = p.parse_args()
    read = lambda path: pathlib.Path(path).read_bytes()
    try:
        roots = {}
        for kind, paths in (("timestamp", a.root_timestamp), ("e-meterai", a.root_emeterai),
                            ("certified", a.root_certified)):
            roots[kind] = [read_root(read(path)) for path in paths]
        def listed(reader, path, code):
            try:
                return reader(read(path))
            except (TypeError, ValueError, AttributeError) as error:
                raise Fail(code, "a value is wrong") from error

        o = argparse.Namespace(
            entries=listed(read_trusted, a.trusted, "S6005"), keys=listed(read_keys, a.keys, "S6006"), roots=roots,
            released=read_released(a.released), now=when(a.now) if a.now is not None else int(datetime.datetime.now().timestamp()),
            final=read(a.final) if a.final is not None else None, others=[(path, read(path)) for path in a.newer],
            expect_author=a.expect_author, require_profile=a.require_profile)
        result = verify(read(a.sealed), o)
    except Exception as error:  # also a list with a value of the wrong type
        print(json.dumps({"exit-code": 2, "code": getattr(error, "code", None), "message": str(error)}))
        return 2
    print(json.dumps(result, indent=1))
    print("This is a partial check, never a full pass. Not checked here: "
          + "; ".join(NOT_CHECKED_HERE) + ".", file=sys.stderr)
    return result["exit-code"]


if __name__ == "__main__":
    sys.exit(main())
