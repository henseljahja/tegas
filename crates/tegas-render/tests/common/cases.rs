//! The conformance samples with made-up attached files. Used by the tests and
//! by the wasm byte test, so it reads nothing at run time.

#[allow(unused_imports)]
use crate::{Attachments, SignaturePage, Stamp};
use tegas_core::{check, Options, Report};

macro_rules! sample {
    ($name:literal, [$($file:literal),*]) => {
        (
            $name,
            include_str!(concat!("../../../../conformance/samples/", $name, ".tegas")),
            &[$($file),*] as &[&str],
        )
    };
}

/// Name, text and attached files, as in `samples.json`.
pub const SAMPLES: &[(&str, &str, &[&str])] = &[
    sample!(
        "uat-payment-page-en",
        [
            "login.png",
            "pay-card.png",
            "pay-transfer.png",
            "refund.png",
            "expired.log"
        ]
    ),
    sample!(
        "uat-absensi-id",
        [
            "masuk.png",
            "izin.png",
            "izin-tolak.png",
            "rekap.png",
            "rekap.log"
        ]
    ),
    sample!(
        "uat-warehouse-en",
        [
            "scan-in.png",
            "scan-out.png",
            "count.png",
            "labels/label-a4.png",
            "labels/label-roll.png",
            "count.log"
        ]
    ),
    sample!(
        "deliverable-website-en",
        ["handover.pdf", "speed.png", "guide.pdf"]
    ),
    sample!(
        "deliverable-pelatihan-id",
        ["daftar-hadir.pdf", "modul.pdf", "nilai.pdf"]
    ),
    sample!("deliverable-data-migration-en", ["counts.csv", "diff.log"]),
    sample!("contract-software-en", []),
    sample!("contract-pengadaan-id", []),
    sample!("contract-maintenance-en", []),
    sample!("sprint-shop-en", []),
    sample!("sprint-gudang-id", []),
    sample!("user-guide-invoice-en", ["new-invoice.png"]),
    sample!("panduan-kasir-id", ["layar-kasir.png", "struk.png"]),
    sample!("minutes-weekly-en", []),
    sample!("notulen-rapat-id", []),
    sample!("record-queue-en", []),
    sample!("record-sensor-calibration-en", []),
    sample!("keputusan-penyimpanan-id", []),
    sample!("api-orders-en", []),
    sample!("api-stock-rpc-en", []),
    sample!("config-web-kubernetes-en", []),
    sample!("config-aplikasi-id", []),
    sample!("quotation-booking-en", []),
    sample!("quotation-booking-id", []),
    sample!("invoice-network-en", []),
    sample!("invoice-kasir-id", []),
    sample!("purchase-order-laptops-en", []),
    sample!("purchase-order-laptops-id", []),
    sample!("change-request-booking-en", []),
    sample!("change-request-booking-id", []),
    sample!("statement-of-work-booking-en", []),
    sample!("statement-of-work-booking-id", []),
    sample!("handover-laptops-en", []),
    sample!("handover-laptops-id", []),
    sample!("payment-receipt-en", []),
    sample!("payment-receipt-id", []),
    sample!(
        "expense-claim-perjalanan-id",
        [
            "tiket-kereta.pdf",
            "nota-hotel.pdf",
            "nota-makan.pdf",
            "bukti-uang-muka.pdf"
        ]
    ),
    sample!("incident-review-checkout-en", []),
];

/// Every construct of the subset, one on each line. The Word tests read the
/// same file.
#[allow(dead_code)]
const FORMULAS: &str = include_str!("formulas.txt");

#[allow(dead_code)]
pub fn maths_document() -> String {
    let formulas: String = FORMULAS
        .lines()
        .map(|f| format!("[`{f}`]{{math:block}}\n\n"))
        .collect();
    format!("---\nformat: 1\nprofile: blank@1.0\ntitle: Maths\n---\n\n{formulas}")
}

/// `open` and `close` as many times around `x` as the parser accepts. A command
/// and its braces are two levels.
fn at_limit(open: &str, close: &str) -> String {
    (1..=tegas_core::math::MAX_DEPTH)
        .map(|n| format!("{}x{}", open.repeat(n), close.repeat(n)))
        .take_while(|f| tegas_core::math::parse(f, true).is_ok())
        .last()
        .unwrap()
}

fn blank(body: &str) -> String {
    format!("---\nformat: 1\nprofile: blank@1.0\ntitle: Nested\n---\n\n{body}")
}

/// Binomials at the limit are taller than any page, as each pair of brackets is
/// taller than what it holds.
#[allow(dead_code)]
pub fn tall_document() -> String {
    let binomials = at_limit(r"\binom{n}{", "}");
    blank(&format!("[`{binomials}`]{{math:block}}\n"))
}

/// Each nesting construct at the deepest level that the subset allows, alone,
/// and one also in the deepest list. Binomials are in `tall_document`.
#[allow(dead_code)]
pub fn nested_document() -> String {
    let mut formulas: Vec<String> = [
        ("{", "}"),
        (r"\frac{1}{", "}"),
        (r"\sqrt{", "}"),
        (r"\sqrt[", "]{2}"),
        (r"\hat{", "}"),
        (r"\overline{", "}"),
        (r"\underline{", "}"),
        ("x^{", "}"),
        ("x_{", "}"),
        (r"\left( ", r" \right)"),
    ]
    .iter()
    .map(|(open, close)| at_limit(open, close))
    .collect();
    for env in [
        "matrix", "pmatrix", "bmatrix", "Bmatrix", "vmatrix", "Vmatrix", "cases",
    ] {
        formulas.push(at_limit(
            &format!(r"\begin{{{env}}}"),
            &format!(r"\end{{{env}}}"),
        ));
    }
    let inner = at_limit(r"\begin{matrix}", r"\end{matrix}");
    let deepest = inner.replacen(r"\begin{matrix}", r"\begin{aligned}", 1);
    let at = deepest.rfind(r"\end{matrix}").unwrap();
    formulas.push(format!(r"{}\end{{aligned}}", &deepest[..at]));
    let mut body: String = formulas
        .iter()
        .map(|f| format!("[`{f}`]{{math:block}}\n\n"))
        .collect();
    body.push_str(&format!(
        "- a\n  - b\n    - c\n      - d\n        - e\n          - [`{inner}`]{{math:block}}\n"
    ));
    blank(&body)
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    let mut crc = !0u32;
    for &b in kind.iter().chain(data) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    out.extend((!crc).to_be_bytes());
}

/// A made-up screen: a bar, and some grey lines.
pub fn png(width: u32, height: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..height {
        raw.push(0);
        for x in 0..width {
            let line = y % 40 > 22 && y % 40 < 32 && x > 30 && x < width * 2 / 3;
            let rgb: [u8; 3] = if y < 36 {
                [59, 74, 90]
            } else if line && y > 60 {
                [180, 188, 196]
            } else {
                [238, 241, 244]
            };
            raw.extend(rgb);
        }
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(i + 1 == blocks.len()));
        zlib.extend((block.len() as u16).to_le_bytes());
        zlib.extend((!(block.len() as u16)).to_le_bytes());
        zlib.extend(*block);
    }
    zlib.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(width.to_be_bytes());
    header.extend(height.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &zlib);
    chunk(&mut out, b"IEND", &[]);
    out
}

pub fn attachments(files: &[&str]) -> Attachments {
    files
        .iter()
        .map(|f| {
            let bytes = if f.ends_with(".png") {
                png(320, 200)
            } else {
                b"made up".to_vec()
            };
            (f.to_string(), bytes)
        })
        .collect()
}

/// The released profiles, and `blank@1.0` from the conformance files, which
/// asks for nothing.
fn profiles(id: &str) -> Option<Vec<u8>> {
    match id {
        "blank@1.0" => {
            Some(include_bytes!("../../../../conformance/profiles/blank@1.0.json").to_vec())
        }
        _ => tegas_core::builtin_profile(id),
    }
}

pub fn report(text: &str, files: &Attachments) -> Report {
    let names: Vec<String> = files.keys().cloned().collect();
    check(
        text.as_bytes(),
        &Options {
            attachments: &names,
            profiles: &profiles,
            ..Options::default()
        },
    )
}

#[allow(dead_code)]
pub fn samples() -> impl Iterator<Item = (&'static str, Report, Attachments)> {
    SAMPLES.iter().map(|(name, text, files)| {
        let files = attachments(files);
        let report = report(text, &files);
        (*name, report, files)
    })
}

pub fn stamp() -> Stamp {
    Stamp {
        year: 2026,
        month: 12,
        day: 24,
        hour: 9,
        minute: 30,
        second: 0,
        id: "test-document".into(),
    }
}

#[allow(dead_code)]
pub fn signature_page() -> SignaturePage {
    SignaturePage {
        title: "Signatures (preview)".into(),
        lang: Some("en".into()),
        intro: vec!["These signatures are a preview.".into()],
        columns: ["Name", "Email", "Decision", "Time"]
            .map(String::from)
            .to_vec(),
        rows: vec![vec![
            "Rina Contoh".into(),
            "rina@client.example".into(),
            "sign".into(),
            "2026-12-24T09:30:00Z".into(),
        ]],
        facts: vec![("Statement SHA-256".into(), "0123456789abcdef".repeat(4))],
        notes: vec!["PDF readers do not show these as PDF signatures.".into()],
    }
}
