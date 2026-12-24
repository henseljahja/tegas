// Made-up UAT report. No real people or companies.
#set document(title: "Payment page UAT", author: "Sari Example")
#set page(paper: "a4", margin: 2cm, numbering: "1 / 1")
#set text(font: "Host Grotesk", size: 10.5pt, lang: "en")
#show raw: set text(font: "JetBrains Mono")
#set par(justify: true)
#set heading(numbering: "1.")

= Payment page UAT
Prepared by _Sari Example_ (sari\@buyer.example) for *PT Contoh Jaya*. Build `a1b2c3d`.
The quick report covers ligatures (office, affluent), accents (Jose, Zoë, Ångström)
and digits 0123456789. Total agreed: *Rp 1.500.000*.

== Results
#table(
  columns: (auto, 1fr, auto, auto),
  table.header[*ID*][*Test*][*Result*][*Amount*],
  ..range(1, 61).map(i => (
    raw("uat-" + str(i)),
    [Pay with saved card, step #i. The page shows the same total as the order and keeps it after a reload.],
    if calc.rem(i, 7) == 0 [fail] else [pass],
    [Rp #(i * 2500)],
  )).flatten()
)

== Evidence
#figure(
  image(
    bytes(range(160 * 90).map(i => (calc.rem(i, 160), calc.rem(int(i / 160) * 2, 256), 140)).flatten()),
    format: (encoding: "rgb8", width: 160, height: 90),
    width: 60%,
    alt: "Screenshot of the payment page",
  ),
  caption: [Screenshot uat-01],
)

```rust
fn total(rows: &[u64]) -> u64 { rows.iter().sum() }
```

#if "attach" in sys.inputs {
  pdf.attach(
    "report.tegas",
    bytes("---\nformat: 1\nprofile: uat@1.0\n---\n\n# Payment page UAT\n"),
    relationship: "source",
    mime-type: "text/plain",
    description: "Source of this report",
  )
}
