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

/// Every construct of the maths subset. It is not a sample: it only has to give
/// the same bytes everywhere.
#[allow(dead_code)]
const FORMULAS: &[&str] = &[
    r"E = mc^2 - 3.5*x/2",
    r"\alpha \varepsilon \Gamma \infty \partial \to \le \Vert \{ \} \% \# \_ \& \$ a|b",
    r"\frac{a+1}{2} + \sqrt{x} + \sqrt[3]{8} + \binom{n}{k}",
    r"\sum_{i=1}^{n} i^2 \prod_k \int_0^1 x\,dx \oint_C \bigcup_i \bigcap^n",
    r"\lim_{n \to \infty} a_n \max_x f \sin x \operatorname{rank} A",
    r"f'(x) + y''^2_0 + {}^{14}C + x_{i_j}",
    r"\left( \frac{a}{b} \right] \left\{ x \right. \left. x \right| \left\langle y \right\rangle \left\Vert z \right\Vert",
    r"\mathbb{R2} \mathcal{AB} \mathbf{v1} \mathrm{d} \mathrm{AB} \text{if café 100\%} x",
    r"\hat{x} \bar{y} \vec{v} \tilde{n} \dot{q} \ddot{q} \overline{AB} \underline{x+y}",
    r"a \, b \; c \quad d \qquad e",
    r"\begin{matrix} a & b \\ c & d \end{matrix} \begin{pmatrix} 1 \end{pmatrix} \begin{bmatrix} & 1 \end{bmatrix}",
    r"\begin{Bmatrix} 1 \end{Bmatrix} \begin{vmatrix} 1 \end{vmatrix} \begin{Vmatrix} 1 \end{Vmatrix}",
    r"|x| = \begin{cases} x & x \ge 0 \\ -x & \text{otherwise} \end{cases}",
    r"\begin{aligned} a &= b & c &= d \\ e &= f & g &= h \end{aligned}",
];

#[allow(dead_code)]
pub fn maths_document() -> String {
    let formulas: String = FORMULAS
        .iter()
        .map(|f| format!("[`{f}`]{{math:block}}\n\n"))
        .collect();
    format!("---\nformat: 1\nprofile: blank@1.0\ntitle: Maths\n---\n\n{formulas}")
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
