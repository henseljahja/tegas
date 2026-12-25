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
        named=None, inside=False, more=(), extra_certificates=b""):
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
                  wrap(0xA0, extra_certificates + cert.public_bytes(serialization.Encoding.DER)), wrap(0x31, info))
    return seq_of(oid_of("1.2.840.113549.1.7.2"), wrap(0xA0, data))


def pdf_state(root, signer, hole_first=False, changed=False, **options):
    """The state that pdf_signature gives for one signature made with cms()."""
    return pdf_answer(root, signer, hole_first, changed, **options)["state"]


def pdf_without_signer(root, signer, beside, changed):
    """The signature of `signer`, with `beside` in the place of its certificate."""
    return pdf_answer(root, signer, changed=changed, shown=beside)


def pdf_answer(root, signer, hole_first=False, changed=False, shown=None, **options):
    size = 8192
    spot = b"<" + b"0" * size + b">"
    head, between = b"%PDF\n", b"\n/ByteRange [0 %010d %010d %010d]\n"
    length = len(between % (0, 0, 0))
    b = len(head) if hole_first else len(head) + length
    c = b + len(spot)
    d = length if hole_first else 1
    line = between % (b, c, d)
    final = head + spot + line if hole_first else head + line + spot + b"\n"
    blob = cms(signer, final[:b] + final[c:c + d] + b"x" * changed, **options)
    if shown:
        blob = edited(blob, [1, 0, 3], lambda _: wrap(0xA0, public_der(shown)))
    blob = blob.hex().encode()
    final = final[:b + 1] + blob.ljust(size, b"0") + final[c - 1:]
    start = c if hole_first else 0
    match = re.search(rb"/ByteRange", final[start:])
    return verify.pdf_signature(match, final, start, {"other": [root], "certified": [root]}, 1_800_000_000)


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
        ("a contentType attribute that is there twice", "broken", plain,
         {"more": [("1.2.840.113549.1.9.3", oid_of(DATA))]}),
        ("a signingTime that cannot be read", "confirmed", plain,
         {"more": [("1.2.840.113549.1.9.5", wrap(0x18, b"soon"))]}),
        ("a wrong digest and a signingTime that cannot be read", "broken", plain,
         {"more": [("1.2.840.113549.1.9.5", wrap(0x18, b"soon"))], "changed": True}),
        ("a certificate that cannot be read beside the signer's", "confirmed", plain,
         {"extra_certificates": seq_of()}),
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
    """The form of a time stamp token and its TSTInfo (section 9)."""
    root = issue("root", ec.generate_private_key(ec.SECP256R1()), None, ca())
    usage = x509.ExtendedKeyUsage([x509.ObjectIdentifier("1.3.6.1.5.5.7.3.8")])
    tsa = issue("stamps", ec.generate_private_key(ec.SECP256R1()), root, usage)
    stamped = hashlib.sha256(b"".join(len(x).to_bytes(8) + x
                                      for x in (b"tegas-timestamp-v1-preview", b"s", b"t"))).digest()
    named = seq_of(seq_of(seq_of(wrap(0x04, tsa[0].fingerprint(hashes.SHA256())))))

    def state(version=b"\1", parameters=b"", time=(0x18, b"20270115080000Z"), behind_info=b"",
              behind_token=b"", extra=b""):
        imprint = seq_of(seq_of(oid_of(SHA256), parameters), wrap(0x04, stamped))
        # What follows the time is not read, even if it is not DER.
        info = seq_of(wrap(0x02, version), oid_of("1.2.3.4"), imprint, wrap(0x02, b"\x2a"), wrap(*time),
                      b"\x30\x81\x01\x00")
        token = cms(tsa, info + behind_info, kind="1.2.840.113549.1.9.16.1.4", inside=True,
                    more=[("1.2.840.113549.1.9.16.2.47", named)], extra_certificates=extra)
        s = {"claims": {"iat": 1_800_000_000}, "signature": b"s", "token": b"t", "stamp": token + behind_token}
        try:
            return verify.check_timestamp(s, [root[0]])[1]
        except verify.Fail as fail:
            return fail.code

    for about, want, options in (
        ("bytes behind the time", True, {}),
        ("NULL as hash parameters", True, {"parameters": wrap(0x05, b"")}),
        ("a certificate that cannot be read", True, {"extra": seq_of()}),
        ("another TSTInfo version", "S4008", {"version": b"\2"}),
        ("hash parameters", "S4008", {"parameters": seq_of()}),
        ("a UTCTime", "S4008", {"time": (0x17, b"270115080000Z")}),
        ("a value behind TSTInfo", "S4008", {"behind_info": seq_of()}),
        ("a value behind the token", "S4008", {"behind_token": seq_of()}),
    ):
        got = state(**options)
        if got != want:
            yield f"time stamp, {about}: {got}, expected {want}"


def resigned(cert, key, algorithm):
    """The certificate of an RSA issuer, signed again with another hash."""
    number = {hashes.SHA1: "1.2.840.113549.1.1.5", hashes.MD5: "1.2.840.113549.1.1.4"}[algorithm]
    old, new = oid_of("1.2.840.113549.1.1.11"), oid_of(number)
    tbs = cert.tbs_certificate_bytes.replace(old, new)
    signature = key.sign(tbs, padding.PKCS1v15(), algorithm())
    der = seq_of(tbs, seq_of(new, wrap(0x05, b"")), wrap(0x03, b"\0" + signature))
    return x509.load_der_x509_certificate(der)


def chain_faults():
    """Which certificates and links of a chain are taken (section 12.3)."""
    at = 1_800_000_000
    key = lambda: ec.generate_private_key(ec.SECP256R1())
    for exponent, hash_name, want in ((65537, None, True), (65537, hashes.SHA1, False),
                                      (65537, hashes.MD5, False), (3, None, False)):
        root = issue("root", rsa.generate_private_key(exponent, 2048), None, ca())
        leaf = issue("leaf", key(), root)[0]
        if hash_name:
            leaf = resigned(leaf, root[1], hash_name)
        if verify.chains(leaf, [], [root[0]], at) != want:
            yield f"an RSA link, exponent {exponent}, {hash_name}: expected trusted {want}"

    root = issue("root", key(), None, ca())
    for length, want in ((4, True), (5, False)):
        cas = [root]
        for n in range(length):
            cas.append(issue(f"ca {n}", key(), cas[-1], ca()))
        leaf = issue("leaf", key(), cas[-1])[0]
        if verify.chains(leaf, [c[0] for c in cas[1:]], [root[0]], at) != want:
            yield f"a chain of {length + 2} certificates: expected trusted {want}"

    # Many CAs with one name and key: each step takes one, and none twice.
    same = key()
    loop = [issue("loop", same, None, ca())]
    others = [loop[0][0]] + [issue("loop", same, loop[0], ca(n))[0] for n in range(19)]
    leaf = issue("leaf", key(), loop[0])[0]
    checked, check_with = [], verify.check_with
    verify.check_with = lambda *args: (checked.append(1), check_with(*args))
    try:
        trusted = verify.chains(leaf, others, [root[0]], at)
    finally:
        verify.check_with = check_with
    if trusted or len(checked) > 6 * len(others):
        yield f"certificates of one name: trusted {trusted} after {len(checked)} checks"

    one = root[0].public_bytes(serialization.Encoding.DER)
    read = len(verify.read_certificates([seq_of()] + [one] * 25))
    if read != 20:
        yield f"{read} certificates are read, expected 20"


def edited(data, path, change):
    """`data` with the value at `path` changed, and the lengths around it made new."""
    if not path:
        return change(data)
    tag, body, _ = verify.der(data)[0]
    parts = [part[2] for part in verify.der(body)]
    parts[path[0]] = edited(parts[path[0]], path[1:], change)
    return wrap(tag, b"".join(parts))


def outer_form_faults():
    """Each value of the CMS has its tag, and nothing else follows (section 12.3)."""
    signer = issue("signer", ec.generate_private_key(ec.SECP256R1()))
    token = cms(signer, b"content", kind="1.2.840.113549.1.9.16.1.4", inside=True)
    verify.Signed(token)
    more = lambda value: wrap(value[0], verify.der(value)[0][1] + wrap(0x05, b""))
    # SignedData is at 1, 0: its content at 2, its signer at 4, 0.
    for about, path, change in (
        ("a value in ContentInfo", [], more),
        ("a value behind SignedData", [1], more),
        ("a value in SignedData", [1, 0], more),
        ("a value in the content info", [1, 0, 2], more),
        ("a value behind the content", [1, 0, 2, 1], more),
        ("a second SignerInfo", [1, 0, 4], more),
        ("a value behind the signature", [1, 0, 4, 0], more),
        ("a value in the signer's name", [1, 0, 4, 0, 1], more),
        ("content that is no OCTET STRING", [1, 0, 2, 1, 0], lambda value: b"\x0c" + value[1:]),
        ("a signature that is no OCTET STRING", [1, 0, 4, 0, 5], lambda value: b"\x03" + value[1:]),
    ):
        if not refuses(verify.Signed, edited(token, path, change)):
            yield f"a time stamp with {about} is read"


def public_der(pair):
    return pair[0].public_bytes(serialization.Encoding.DER)


def certificate_faults():
    """What makes a certificate unreadable, and which links and roots count (sections 9, 12.3)."""
    at = 1_800_000_000
    key = lambda: ec.generate_private_key(ec.SECP256R1())
    bad = lambda name: x509.UnrecognizedExtension(x509.ObjectIdentifier(name), b"\x05\x00")
    root = issue("root", key(), None, ca())

    # A value that no rule uses is not read, also in the certificate of the signer.
    signer = issue("signer", key(), root, bad("2.5.29.17"))
    if (state := pdf_state(root[0], signer)) != "confirmed":
        yield f"PDF signature, a bad subject alternative name of the signer: {state}"
    # A value that a rule uses and that cannot be read allows nothing.
    signer = issue("signer", key(), root, bad("2.5.29.15"))
    if (state := pdf_state(root[0], signer)) != "not-confirmed":
        yield f"PDF signature, a bad key usage of the signer: {state}"
    broken_ca = issue("broken", key(), None, bad("2.5.29.19"))
    if verify.chains(issue("leaf", key(), broken_ca)[0], [], [broken_ca[0]], at):
        yield "a CA with basic constraints that cannot be read issued a certificate"

    # A signature whose own certificate is absent is read. It cannot be checked, but its digest can.
    absent = issue("meterai absent", key(), root)
    beside = issue("Root CA Indonesia", key())
    for changed, want in ((False, "not-confirmed"), (True, "broken")):
        got = pdf_without_signer(root[0], absent, beside, changed)
        if (got["kind"], got["state"], got["subject"], got["covers-whole-file"]) != ("certified", want, None, True):
            yield f"PDF signature without its certificate: {got}"

    # An RSA link that names ECDSA is no link.
    issuer = issue("rsa root", rsa.generate_private_key(65537, 2048), None, ca())
    leaf = issue("leaf", key(), issuer)[0]
    new = seq_of(oid_of(ECDSA_SHA256))
    tbs = edited(leaf.tbs_certificate_bytes, [2], lambda _: new)
    signature = issuer[1].sign(tbs, padding.PKCS1v15(), hashes.SHA256())
    labelled = x509.load_der_x509_certificate(seq_of(tbs, new, wrap(0x03, b"\0" + signature)))
    if verify.chains(labelled, [], [issuer[0]], at):
        yield "an RSA link that names ECDSA is taken"

    # An expired root beside its renewal: the order does not matter.
    data = HERE.parents[1] / "crates/tegas-seal/tests/data"
    old, new = (verify.read_root((data / f"renewed-{n}-root.der").read_bytes()) for n in ("old", "new"))
    signed = verify.Signed((data / "renewed-signed.der").read_bytes())
    for roots, want in (([old, new], True), ([new, old], True), ([old], False)):
        if verify.chains(signed.signer, signed.certificates, roots, at) != want:
            yield f"an expired root, {len(roots)} supplied: expected trusted {want}"

    # Certificates signed with RSASSA-PSS are read, and no link rests on such a signature.
    content = (data / "pair-content.txt").read_bytes()
    pss_root = verify.read_root((data / "pss-root.der").read_bytes())
    for name, want in (("pss-leaf-signed", False), ("pss-root-leaf-signed", True)):
        signed = verify.Signed((data / f"{name}.der").read_bytes())
        if signed.signer is None or refuses(signed.verify, content):
            yield f"{name} cannot be read"
        elif verify.chains(signed.signer, signed.certificates, [pss_root], at) != want:
            yield f"{name}: expected trusted {want}"
    signed = verify.Signed((data / "pss-token.der").read_bytes())
    if refuses(signed.verify, signed.content) or verify.chains(signed.signer, signed.certificates, [pss_root], at):
        yield "a time stamp of a certificate signed with RSASSA-PSS is not just unconfirmed"

    # A root that cannot be used is S6011, never another error.
    good = public_der(root)
    unknown = good.replace(oid_of("1.2.840.10045.2.1"), oid_of("1.2.840.10045.2.9"))
    for about, bytes_ in (("an unknown key algorithm", unknown), ("PEM text", b"-----BEGIN")):
        try:
            verify.read_root(bytes_)
            code = None
        except Exception as error:
            code = getattr(error, "code", type(error).__name__)
        if code != "S6011":
            yield f"a root with {about}: {code}"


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
                 *chain_faults(), *outer_form_faults(), *certificate_faults(), *large_final_faults()]:
        print(text)
        faults += 1
    print(f"{len(folders)} cases, {faults} differ, {adjusted} with other codes for lack of a document engine.")
    return 1 if faults or not folders else 0


if __name__ == "__main__":
    sys.exit(main())
