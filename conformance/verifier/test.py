"""Runs verify.py over every case in conformance/seal.

verify.py has no document engine, so for each case the expected codes are
adjusted by the fixed rules below, and nothing else. Every case is run.
"""

import argparse
import datetime
import hashlib
import json
import pathlib
import re
import subprocess
import sys

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, padding, rsa

import verify

HERE = pathlib.Path(__file__).resolve().parent
SEAL = HERE.parent / "seal"

# Codes that need the engine or the list of released engines. Never given here.
ENGINE = {"S3001", "S3006", "S3008", "S3009", "S7005"}
# Only the signature page differs from what the engine makes, so S7002 needs it.
REBUILT = {"final-of-another-file", "final-signature-page-changed"}
# Fields whose expected value needs the engine.
NEEDS_ENGINE = {"pdf-matches-source", "final-pdf", "unused-attachments"}


def expected_here(name, case, expected):
    codes = [c for c in expected["codes"] if c not in ENGINE]
    if name in REBUILT:
        codes.remove("S7002")
    # No statement was read after S1001 to S1009 and S2001 to S2004.
    stopped = any(c[:3] == "S10" and c < "S1010" or c[:3] == "S20" and c < "S2005" for c in codes)
    if not stopped:
        if "S3007" not in codes:
            codes.append("S3007")
        if case["final"] and not {"S7002", "S7003", "S7004"} & set(codes):
            codes.append("S7004")
    return sorted(codes)


def differs(name, case, expected, got):
    codes = sorted(p["code"] for p in got["problems"])
    want = expected_here(name, case, expected)
    if codes != want:
        yield f"codes {codes}, expected {want}"
    for field, value in expected["fields"].items():
        # Without a statement no engine is needed to say that nothing was compared.
        if field in NEEDS_ENGINE and not (field == "final-pdf" and value == "not-checked"):
            continue
        have = got[field]
        if field == "profile":
            have, value = (({k: v for k, v in x.items() if k != "rules"}) for x in (have, value))
        elif field == "certified" and value == "not-checked" and name in REBUILT:
            continue
        elif isinstance(value, dict):
            have = {k: have[k] for k in value}
        elif field in ("author", "signers", "unconfirmed") and value:
            have = [{k: item[k] for k in wanted} for item, wanted in zip(have, value, strict=True)]
        if have != value:
            yield f"{field} is {have!r}, expected {value!r}"


def list_faults():
    """The trusted lists and key lists of lists.json. verify.py reads no others."""
    readers = {"trusted-list": (verify.read_trusted, "S6005"), "key-list": (verify.read_keys, "S6006")}
    for row in json.loads((SEAL / "lists.json").read_text(encoding="utf-8")):
        if row["kind"] not in readers:
            continue
        reader, wrong = readers[row["kind"]]
        try:
            reader(row["text"].encode())
            code = None
        except verify.Fail as fail:
            code = fail.code
        except (TypeError, ValueError, AttributeError):
            code = wrong
        if code != row["code"]:
            yield f"{row['about']}: {code}, expected {row['code']}"


def refuses(call, *args):
    try:
        call(*args)
    except Exception:
        return True
    return False


def certificate(extension=None, critical=True):
    """A self-signed certificate with a name of two parts."""
    key = ec.generate_private_key(ec.SECP256R1())
    name = x509.Name([x509.NameAttribute(x509.NameOID.ORGANIZATION_NAME, "Test"),
                      x509.NameAttribute(x509.NameOID.COMMON_NAME, "signer")])
    builder = (x509.CertificateBuilder().subject_name(name).issuer_name(name).public_key(key.public_key())
               .serial_number(1).not_valid_before(datetime.datetime(2000, 1, 1))
               .not_valid_after(datetime.datetime(2100, 1, 1)))
    if extension:
        builder = builder.add_extension(extension(key.public_key()), critical)
    return builder.sign(key, hashes.SHA256())


def wrap(tag, value):
    """One DER value."""
    size = len(value)
    length = bytes([size]) if size < 128 else bytes([0x81, size]) if size < 256 else b"\x82" + size.to_bytes(2)
    return bytes([tag]) + length + value


def seq_of(*parts):
    return wrap(0x30, b"".join(parts))


def oid_of(text):
    first, second, *rest = map(int, text.split("."))
    body = bytearray()
    for number in (40 * first + second, *rest):
        part = [number & 0x7F]
        while number := number >> 7:
            part.insert(0, number & 0x7F | 0x80)
        body.extend(part)
    return wrap(0x06, bytes(body))


def issue(common, key, issuer=None, *extensions):
    """A certificate, signed by `issuer` (certificate, key) or by itself."""
    name = x509.Name([x509.NameAttribute(x509.NameOID.COMMON_NAME, common)])
    builder = (x509.CertificateBuilder().subject_name(name)
               .issuer_name(issuer[0].subject if issuer else name).public_key(key.public_key())
               .serial_number(7).not_valid_before(datetime.datetime(2000, 1, 1))
               .not_valid_after(datetime.datetime(2100, 1, 1)))
    for extension in extensions:
        builder = builder.add_extension(extension, True)
    return builder.sign(issuer[1] if issuer else key, hashes.SHA256()), key


def ca(path_length=None):
    return x509.BasicConstraints(ca=True, path_length=path_length)


DATA, SHA256 = "1.2.840.113549.1.7.1", "2.16.840.1.101.3.4.2.1"
ECDSA_SHA256, ECDSA_SHA384 = "1.2.840.10045.4.3.2", "1.2.840.10045.4.3.3"
RSA_SHA512, RSA_PSS = "1.2.840.113549.1.1.13", "1.2.840.113549.1.1.10"


def cms(signer, content, algorithm=ECDSA_SHA256, signed_with=hashes.SHA256, parameters=b"", kind=DATA,
        named=None, inside=False, more=()):
    """A SignedData with a SHA-256 message digest. `named` is the contentType attribute."""
    cert, key = signer
    attribute = lambda name, value: seq_of(oid_of(name), wrap(0x31, value))
    attributes = b"".join(sorted([attribute("1.2.840.113549.1.9.3", oid_of(named or kind)),
                                  attribute("1.2.840.113549.1.9.4", wrap(0x04, hashlib.sha256(content).digest())),
                                  *(attribute(*one) for one in more)]))
    extra = [padding.PKCS1v15()] if isinstance(key, rsa.RSAPrivateKey) else []
    how = [*extra, signed_with()] if extra else [ec.ECDSA(signed_with())]
    signature = key.sign(wrap(0x31, attributes), *how)
    digest = seq_of(oid_of(SHA256))
    number = wrap(0x02, bytes([cert.serial_number]))
    info = seq_of(wrap(0x02, b"\1"), seq_of(cert.issuer.public_bytes(), number), digest, wrap(0xA0, attributes),
                  seq_of(oid_of(algorithm), parameters), wrap(0x04, signature))
    body = wrap(0xA0, wrap(0x04, content)) if inside else b""
    data = seq_of(wrap(0x02, b"\1"), wrap(0x31, digest), seq_of(oid_of(kind), body),
                  wrap(0xA0, cert.public_bytes(serialization.Encoding.DER)), wrap(0x31, info))
    return seq_of(oid_of("1.2.840.113549.1.7.2"), wrap(0xA0, data))


def pdf_state(root, signer, hole_first=False, **options):
    """The state that pdf_signature gives for one signature made with cms()."""
    size = 8192
    spot = b"<" + b"0" * size + b">"
    head, between = b"%PDF\n", b"\n/ByteRange [0 %010d %010d %010d]\n"
    length = len(between % (0, 0, 0))
    b = len(head) if hole_first else len(head) + length
    c = b + len(spot)
    d = length if hole_first else 1
    line = between % (b, c, d)
    final = head + spot + line if hole_first else head + line + spot + b"\n"
    blob = cms(signer, final[:b] + final[c:c + d], **options).hex().encode()
    final = final[:b + 1] + blob.ljust(size, b"0") + final[c - 1:]
    start = c if hole_first else 0
    match = re.search(rb"/ByteRange", final[start:])
    return verify.pdf_signature(match, final, start, {"other": [root]}, 1_800_000_000)["state"]


def pdf_faults():
    """The rules of SEAL section 12.3 for PDF signatures."""
    root = issue("root", ec.generate_private_key(ec.SECP256R1()), None, ca())
    plain = issue("signer", ec.generate_private_key(ec.SECP256R1()), root)
    number = issue("rsa signer", rsa.generate_private_key(65537, 2048), root)
    usage = lambda **on: x509.KeyUsage(**{**dict.fromkeys(
        ("digital_signature", "content_commitment", "key_encipherment", "data_encipherment", "key_agreement",
         "key_cert_sign", "crl_sign", "encipher_only", "decipher_only"), False), **on})
    keyed = lambda **on: issue("usage signer", ec.generate_private_key(ec.SECP256R1()), root, usage(**on))
    rows = [
        ("good", "confirmed", plain, {}),
        ("ECDSA P-256 with another hash than the digest", "not-confirmed", plain,
         {"algorithm": ECDSA_SHA384, "signed_with": hashes.SHA384}),
        ("RSASSA-PSS", "not-confirmed", number, {"algorithm": RSA_PSS, "parameters": seq_of()}),
        ("RSA with a SHA-256 digest and a SHA-512 signature", "confirmed", number,
         {"algorithm": RSA_SHA512, "signed_with": hashes.SHA512}),
        ("an RSA algorithm with an EC key", "not-confirmed", plain, {"algorithm": RSA_SHA512}),
        ("content type that is not data", "not-confirmed", plain, {"kind": "1.2.840.113549.1.7.3"}),
        ("content inside", "not-confirmed", plain, {"inside": True}),
        ("a contentType attribute that does not fit", "broken", plain, {"named": "1.2.840.113549.1.7.3"}),
        ("a key usage without signing", "not-confirmed", keyed(key_encipherment=True), {}),
        ("the key usage nonRepudiation", "confirmed", keyed(content_commitment=True), {}),
    ]
    for about, want, signer, options in rows:
        state = pdf_state(root[0], signer, **options)
        if state != want:
            yield f"PDF signature, {about}: {state}, expected {want}"
    state = pdf_state(root[0], plain, hole_first=True)
    if state != "not-confirmed":
        yield f"PDF signature, a hole before the marker: {state}"


def path_faults():
    """The path length limit of basic constraints."""
    key = lambda: ec.generate_private_key(ec.SECP256R1())
    for limit, want in ((0, False), (1, True), (None, True)):
        root = issue("root", key(), None, ca())
        first = issue("first", key(), root, ca(limit))
        second = issue("second", key(), first, ca())
        leaf = issue("leaf", key(), second)
        if verify.chains(leaf[0], [second[0], first[0]], [root[0]], 1_800_000_000) != want:
            yield f"a path length limit of {limit}: expected trusted {want}"


def stamp_faults():
    """What follows the time in TSTInfo is not read."""
    root = issue("root", ec.generate_private_key(ec.SECP256R1()), None, ca())
    usage = x509.ExtendedKeyUsage([x509.ObjectIdentifier("1.3.6.1.5.5.7.3.8")])
    tsa = issue("stamps", ec.generate_private_key(ec.SECP256R1()), root, usage)
    stamped = hashlib.sha256(b"".join(len(x).to_bytes(8) + x
                                      for x in (b"tegas-timestamp-v1-preview", b"s", b"t"))).digest()
    info = seq_of(wrap(0x02, b"\1"), oid_of("1.2.3.4"), seq_of(seq_of(oid_of(SHA256)), wrap(0x04, stamped)),
                  wrap(0x02, b"\x2a"), wrap(0x18, b"20270115080000Z"), b"\x30\x81\x01\x00")
    named = seq_of(seq_of(seq_of(wrap(0x04, tsa[0].fingerprint(hashes.SHA256())))))
    token = cms(tsa, info, kind="1.2.840.113549.1.9.16.1.4", inside=True,
                more=[("1.2.840.113549.1.9.16.2.47", named)])
    s = {"claims": {"iat": 1_800_000_000}, "signature": b"s", "token": b"t", "stamp": token}
    try:
        confirmed = verify.check_timestamp(s, [root[0]])[1]
    except verify.Fail:
        confirmed = None
    if not confirmed:
        yield f"bytes behind the time of a time stamp: confirmed is {confirmed}"


def large_final_faults():
    """A final PDF over the limit of SEAL section 14."""
    out, problems = {"final-pdf": "not-checked"}, []
    o = argparse.Namespace(final=bytes(200 * verify.MB + 1))
    verify.final_pdf(out, problems, o, b"", {})
    if (out["final-pdf"], problems) != ("does-not-match", [("S1001", None)]):
        yield f"a too large final PDF: {out['final-pdf']}, {problems}"


def rule_faults():
    """Rules of SEAL sections 9 and 12.3 that no case reaches."""
    for text in ("20261224100000", "20261224100000+0700", "20261224100000Z0", "2026122410000Z"):
        if not refuses(verify.read_time, (0x18, text.encode())):
            yield f"the time {text!r} is taken"
    if not refuses(verify.der, bytes([0x30, 0x81, 0x01, 0x00])):
        yield "a length that is not in its shortest form is taken"
    if verify.subject_text(certificate().subject) != "Test, signer":
        yield "the subject is not all parts of the name"

    harmless = [lambda _: x509.SubjectAlternativeName([x509.DNSName("a.example")]),
                lambda _: x509.CertificatePolicies([x509.PolicyInformation(x509.ObjectIdentifier("1.2.3"), None)])]
    for extension in [*harmless, x509.SubjectKeyIdentifier.from_public_key]:
        cert = certificate(extension)
        trusted = verify.chains(cert, [], [cert], 1_800_000_000)
        if trusted != (extension in harmless):
            yield f"a critical {cert.extensions[0].oid._name}: trusted is {trusted}"

    # Made with OpenSSL: detached signatures of content.txt, and recorded answers.
    data = HERE.parents[1] / "crates/tegas-seal/tests/data"
    content = (data / "pair-content.txt").read_bytes()
    root = x509.load_der_x509_certificate((data / "pair-root.der").read_bytes())
    for name, listed in (("p256-sha384", False), ("p384-sha256", False), ("p384-sha384", True)):
        signed = verify.Signed((data / f"pair-{name}.der").read_bytes())
        try:
            signed.verify(content)
            confirmed = verify.chains(signed.signer, signed.certificates, [root], 1_900_000_000)
            state = "confirmed" if confirmed else "not-confirmed"
        except verify.InvalidSignature:
            state = "broken"
        except ValueError:
            state = "not-confirmed"
        if state != ("confirmed" if listed else "not-confirmed"):
            yield f"{name} is {state}"

    blob = bytearray((data / "pair-p384-sha384.der").read_bytes())
    at = bytes(blob).rindex(bytes([0x02, 0x01, 0x01, 0x30]))  # the version of SignerInfo
    blob[at + 2] = 3
    if not refuses(verify.Signed, bytes(blob)):
        yield "SignerInfo version 3 is taken"

    # The same certificate with its point compressed. Its signature no longer fits.
    cert = certificate()
    forms = [cert.public_key().public_bytes(serialization.Encoding.X962, form) for form in
             (serialization.PublicFormat.UncompressedPoint, serialization.PublicFormat.CompressedPoint)]
    der = cert.public_bytes(serialization.Encoding.DER)
    # Outer length, tbs length, key info length and bit string length shrink by 32.
    body = verify.der(verify.der(der)[0][1])
    parts = verify.der(body[0][1])
    info = verify.der(parts[6][1])
    key = wrap(0x30, info[0][2] + wrap(0x03, b"\0" + forms[1]))
    tbs = wrap(0x30, b"".join(key if i == 6 else part[2] for i, part in enumerate(parts)))
    small = x509.load_der_x509_certificate(wrap(0x30, tbs + body[1][2] + body[2][2]))
    if not verify.uncompressed(cert) or verify.uncompressed(small) or forms[0][0] != 4:
        yield "a compressed point is not told apart"

    # A recorded answer of freetsa.org: a P-384 signer with SHA-512.
    answer = verify.der((data / "freetsa-answer.der").read_bytes())[0]
    token = verify.seq(answer)[1][2]
    signed = verify.Signed(token)
    root = x509.load_der_x509_certificate((data / "freetsa-root.der").read_bytes())
    at = verify.read_time(verify.seq(verify.der(signed.content)[0])[4])
    if refuses(signed.verify, signed.content) or not verify.chains(signed.signer, signed.certificates, [root], at):
        yield "a P-384 time stamp is not confirmed"


def run(case):
    args = [sys.executable, HERE / "verify.py", "--now", case["now"]]
    args += ["--trusted", SEAL / case["trusted"], "--keys", SEAL / case["keys"]]
    if case["final"]:
        args += ["--final", SEAL / case["final"]]
    for other in case["others"]:
        args += ["--newer", SEAL / other]
    for name in ("expect-author", "require-profile"):
        if case[name] is not None:
            args += [f"--{name}", case[name]]
    for kind, paths in case["roots"].items():
        for path in paths:
            args += [f"--root-{kind.replace('-', '')}", SEAL / path]
    done = subprocess.run([*args, SEAL / case["sealed"]], capture_output=True, text=True, timeout=120)
    return done.returncode, json.loads(done.stdout)


def main():
    folders = sorted((SEAL / "cases").iterdir())
    faults = adjusted = 0
    for folder in folders:
        case = json.loads((folder / "case.json").read_text(encoding="utf-8"))
        expected = json.loads((folder / "expected.json").read_text(encoding="utf-8"))
        status, got = run(case)
        adjusted += expected_here(folder.name, case, expected) != sorted(expected["codes"])
        found = list(differs(folder.name, case, expected, got))
        # 1 if something failed, else 3. A full pass (0) is never right here.
        failed = any(p["result"] == "failed" for p in got["problems"])
        if status != (1 if failed else 3) or (expected["exit-code"] == 1 and not failed
                                              and folder.name not in REBUILT
                                              and not set(expected["codes"]) & ENGINE):
            found.append(f"exit code {status}, the case expects {expected['exit-code']}")
        for text in found:
            print(f"{folder.name}: {text}")
        faults += bool(found)
    for text in [*list_faults(), *rule_faults(), *pdf_faults(), *path_faults(), *stamp_faults(),
                 *large_final_faults()]:
        print(text)
        faults += 1
    print(f"{len(folders)} cases, {faults} differ, {adjusted} with other codes for lack of a document engine.")
    return 1 if faults or not folders else 0


if __name__ == "__main__":
    sys.exit(main())
