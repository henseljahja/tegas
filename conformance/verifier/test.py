"""Runs verify.py over every case in conformance/seal.

verify.py has no document engine, so for each case the expected codes are
adjusted by the fixed rules below, and nothing else. Every case is run.
"""

import datetime
import json
import pathlib
import subprocess
import sys

from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec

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
        if field in NEEDS_ENGINE:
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
    wrap = lambda tag, value: bytes([tag]) + (bytes([len(value)]) if len(value) < 128 else
                                              bytes([0x81, len(value)]) if len(value) < 256 else
                                              b"\x82" + len(value).to_bytes(2)) + value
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
    for text in [*list_faults(), *rule_faults()]:
        print(text)
        faults += 1
    print(f"{len(folders)} cases, {faults} differ, {adjusted} with other codes for lack of a document engine.")
    return 1 if faults or not folders else 0


if __name__ == "__main__":
    sys.exit(main())
