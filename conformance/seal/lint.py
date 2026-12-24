"""Checks the files in this folder. Needs only Python.

It does not use Tegas. It reads the good cases with its own code, written from
spec/SEAL.md: the zip, the hashes, the nonce, and the Ed25519, RS256 and ES256
signatures.
"""

import base64
import hashlib
import json
import pathlib
import re
import sys
import zipfile

HERE = pathlib.Path(__file__).resolve().parent
SPEC = (HERE / "../../spec/SEAL.md").read_text(encoding="utf-8")
faults = []


def check(ok, message):
    if not ok:
        faults.append(message)


def sha(data):
    return hashlib.sha256(data).digest()


def b64url(text):
    return base64.urlsafe_b64decode(text + "=" * (-len(text) % 4))


def frame(label, *parts):
    return b"".join(len(p).to_bytes(8, "big") + p for p in (label.encode(), *parts))


def nonce(key, salt, record):
    hashed = sha(frame("tegas-login-v1-preview", key, salt, record))
    return base64.urlsafe_b64encode(hashed).rstrip(b"=").decode()


def pae(kind, body):
    return b"DSSEv1 %d %s %d %s" % (len(kind), kind, len(body), body)


def add(p, q, a, m):
    """Adds two points of y^2 = x^3 + ax + b. None is the zero point."""
    if p is None or q is None:
        return p or q
    if p[0] == q[0]:
        if (p[1] + q[1]) % m == 0:
            return None
        slope = (3 * p[0] * p[0] + a) * pow(2 * p[1], -1, m)
    else:
        slope = (q[1] - p[1]) * pow(q[0] - p[0], -1, m)
    x = (slope * slope - p[0] - q[0]) % m
    return x, (slope * (p[0] - x) - p[1]) % m


def es256(key, message, signature):
    m = 2**256 - 2**224 + 2**192 + 2**96 - 1
    n = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
    g = (
        0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
        0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5,
    )

    def times(k, p):
        out = None
        while k:
            if k & 1:
                out = add(out, p, -3, m)
            p = add(p, p, -3, m)
            k >>= 1
        return out

    r, s = int.from_bytes(signature[:32], "big"), int.from_bytes(signature[32:], "big")
    if len(signature) != 64 or not (0 < r < n and 0 < s < n):
        return False
    w = pow(s, -1, n)
    point = tuple(int.from_bytes(b64url(key[c]), "big") for c in "xy")
    u = int.from_bytes(sha(message), "big") * w % n
    total = add(times(u, g), times(r * w % n, point), -3, m)
    return total is not None and total[0] % n == r


def rs256(key, message, signature):
    n = b64url(key["n"])
    prefix = bytes.fromhex("3031300d060960864801650304020105000420")
    tail = b"\x00" + prefix + sha(message)
    want = b"\x00\x01" + b"\xff" * (len(n) - len(tail) - 2) + tail
    value = pow(int.from_bytes(signature, "big"), 65537, int.from_bytes(n, "big"))
    return len(signature) == len(n) and value.to_bytes(len(n), "big") == want


def ed25519(key, message, signature):
    m = 2**255 - 19
    order = 2**252 + 27742317777372353535851937790883648493
    d = -121665 * pow(121666, -1, m) % m

    def join(p, q):
        x = (p[0] * q[1] + q[0] * p[1]) * pow(1 + d * p[0] * q[0] * p[1] * q[1], -1, m)
        y = (p[1] * q[1] + p[0] * q[0]) * pow(1 - d * p[0] * q[0] * p[1] * q[1], -1, m)
        return x % m, y % m

    def times(k, p):
        out = (0, 1)
        while k:
            if k & 1:
                out = join(out, p)
            p = join(p, p)
            k >>= 1
        return out

    def point(data):
        y = int.from_bytes(data, "little")
        sign, y = y >> 255, y & (2**255 - 1)
        xx = (y * y - 1) * pow(d * y * y + 1, -1, m) % m
        x = pow(xx, (m + 3) // 8, m)
        if x * x % m != xx:
            x = x * pow(2, (m - 1) // 4, m) % m
        if x * x % m != xx:
            return None
        return (m - x if x & 1 != sign else x), y

    a, r = point(key), point(signature[:32])
    s = int.from_bytes(signature[32:], "little")
    if a is None or r is None or s >= order:
        return False
    k = int.from_bytes(hashlib.sha512(signature[:32] + key + message).digest(), "little")
    base = point(bytes([0x58]) + b"\x66" * 31)
    return times(s, base) == join(r, times(k % order, a))


def compact(value):
    return json.dumps(value, separators=(",", ":"), ensure_ascii=False).encode()


def check_good(name, path, keys):
    """Reads a sealed file without a fault again, from the first byte on."""
    with zipfile.ZipFile(path) as z:
        check(all(i.compress_type == 0 for i in z.infolist()), f"{name}: compressed file")
        files = {i.filename: z.read(i) for i in z.infolist()}
    raw = files.pop("statement.json")
    statement = json.loads(raw)
    check(compact(statement) == raw, f"{name}: the statement is not in its one spelling")
    signatures = {n: files.pop(n) for n in list(files) if n.startswith("signatures/")}
    listed = [(f["name"], f["size"], f["sha256"]) for f in statement["files"]]
    have = [(n, len(b), sha(b).hex()) for n, b in files.items()]
    check(listed == have, f"{name}: the files are not those of the statement")
    people = {("signer", p["email"]) for p in statement["signers"]}
    people.add(("author", statement["author"]["email"]))
    for file, data in signatures.items():
        where = f"{name}: {file[11:19]}"
        check(file == f"signatures/{sha(data).hex()}.json", f"{where}: wrong name")
        signature = json.loads(data)
        check(compact(signature) == data, f"{where}: not in its one spelling")
        envelope, login = signature["envelope"], signature["login"]
        payload = base64.b64decode(envelope["payload"], validate=True)
        record = json.loads(payload)
        check(record["statement"] == sha(raw).hex(), f"{where}: another statement")
        public = base64.b64decode(login["public-key"])
        signed = pae(envelope["payloadType"].encode(), payload)
        own = base64.b64decode(envelope["signatures"][0]["sig"])
        check(ed25519(public, signed, own), f"{where}: wrong Ed25519 signature")
        head, body, tail = login["token"].split(".")
        header, claims = json.loads(b64url(head)), json.loads(b64url(body))
        salt = base64.b64decode(login["salt"])
        check(claims["nonce"] == nonce(public, salt, payload), f"{where}: wrong nonce")
        key = keys[claims["iss"], header["kid"]]
        test = {"RS256": rs256, "ES256": es256}[header["alg"]]
        check(header["alg"] == key["alg"], f"{where}: wrong kind of key")
        token = f"{head}.{body}".encode()
        check(test(key, token, b64url(tail)), f"{where}: wrong token signature")
        if "email" in claims:
            named = (record["role"], claims["email"]) in people
            check(named, f"{where}: not a person of the statement")


def main():
    codes = {c: r for c, r in re.findall(r"^\| (S\d{4}) \| [a-z0-9-]+ \| ([a-z ]+) \|", SPEC, re.M)}
    parts = json.loads((HERE / "parts.json").read_text())
    record, token = parts["record"].encode(), parts["token"].encode()
    key, salt, signature = (bytes.fromhex(parts[n]) for n in ("public-key", "salt", "signature"))
    check(pae(parts["payload-type"].encode(), record) == parts["pae"].encode(), "parts: pae")
    check(nonce(key, salt, record) == parts["nonce"], "parts: nonce")
    framed = frame("tegas-login-v1-preview", key, salt, record).hex()
    check(framed == parts["nonce-input"], "parts: nonce-input")
    stamped = sha(frame("tegas-timestamp-v1-preview", signature, token)).hex()
    check(stamped == parts["stamped-hash"], "parts: stamped-hash")

    rows = json.loads((HERE / "lists.json").read_text())
    used = {r["code"] for r in rows if r["code"]}
    listed = json.loads((HERE / "common/keys.json").read_text())["keys"]
    keys = {(k["issuer"], k["kid"]): k for k in listed}

    named = {"common/trusted.json", "common/keys.json", "common/engine.pdf"}
    good = 0
    for folder in sorted((HERE / "cases").iterdir()):
        name = folder.name
        case = json.loads((folder / "case.json").read_text())
        expected = json.loads((folder / "expected.json").read_text())
        engine = case["engine"] or {"pdf": None, "final": None}
        paths = [case[n] for n in ("sealed", "trusted", "keys", "final")]
        paths += [engine["pdf"], engine["final"], *case["others"]]
        paths += [p for group in case["roots"].values() for p in group]
        for path in filter(None, paths):
            named.add(path)
            check((HERE / path).is_file(), f"{name}: {path} is missing")
        named |= {f"cases/{name}/case.json", f"cases/{name}/expected.json"}
        check(re.search(rf"^##+ {re.escape(case['spec'])}\.? ", SPEC, re.M), f"{name}: no such section")
        results = [codes.get(c) for c in expected["codes"]]
        used |= set(expected["codes"])
        check(None not in results, f"{name}: a code is not in the spec")
        want = 1 if "failed" in results else 3 if "not checked" in results else 0
        check(expected["exit-code"] == want, f"{name}: the exit code does not fit the codes")
        check(expected["codes"] == sorted(expected["codes"]), f"{name}: codes are not sorted")
        if want == 0:
            good += 1
            check_good(name, HERE / case["sealed"], keys)
    for path in sorted(HERE.rglob("*")):
        relative = path.relative_to(HERE).as_posix()
        if path.is_file() and path.parent != HERE and relative not in named:
            faults.append(f"{relative} is left over")
    missing = [c for c in codes if c not in used]
    print(f"{len(rows)} lists, {good} good cases checked in full. Codes without a case: {', '.join(missing)}")
    for fault in faults:
        print(fault)
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
