# 0001: PDF engine

Date: 2026-12-24
Status: in use in `crates/tegas-render`, based on a throwaway test (`spikes/pdf`, commit bb0b73b)

## Decision

Use **Typst 0.15.1 as a library** (`typst`, `typst-layout`, `typst-pdf`, all pinned with `=`).
Use **lopdf 0.48.0** to add the signature page to the sealed PDF without changing its earlier bytes.

The same input gave the same bytes on every build we tried. The price is size: about 6 to 8 MB compressed in the browser.

## Rules that follow

1. Pin exact versions and commit `Cargo.lock`. Write the engine version into the statement. We did not test whether another version gives the same bytes. Assume it does not.
2. Always set the date, `ident` and `creator`. Never read the clock. Make `World::today` return nothing.
3. Built-in fonts only. Never use system fonts.
4. Use **PDF/A-3b** for the sealed and final PDF. It allows attached files. PDF/A-2 does not in Typst. Do not claim an "a" level (tagged) for a PDF with an appended page.
5. In the browser, load the engine only when someone seals, finalizes or verifies.
6. Keep a test that compares native and wasm bytes.

## What we measured

Machine: Apple arm64 Mac (11 cores), rustc 1.96.0, node 24.14.1. Every build used at most 4 jobs.

### Same bytes

32 cases. 26 made a PDF, 6 were refused as expected. For all 26, these five runs gave identical bytes:

- native release
- native release again, in another folder, with another time zone and locale, `RAYON_NUM_THREADS=1`
- native built for small size (`opt-level = "z"`)
- `wasm32-wasip1` under node
- `wasm32-unknown-unknown` under node

The cases were: a 4 page made-up UAT report (table of 60 rows, three fonts, justified text, a picture, a code block), a page heavy in floating point maths (trigonometry, powers, rotation, gradients, curves, SVG), every standard below, and the appended page.

**Not tested:** x86 (none available here), Windows, Linux, a second Mac, real browsers (Safari, Chrome), phones, and other Typst versions. Node uses the V8 engine, so Safari's engine is unproven.

### Date and document ID

| What | Result |
|---|---|
| Date | `PdfOptions.timestamp` controls it. `set document(date: ..)` in the source wins over it. With neither, no date is written and the bytes stay stable |
| First half of `/ID` | Comes from `PdfOptions.ident`. A different `ident` changes it |
| Second half of `/ID` | A hash of the content. It cannot be set. It changes when the content changes, including the date |
| Creator | `PdfOptions.creator`. The default contains the Typst version |

### PDF standards

"Made" means Typst's own checks passed. **No outside validator (such as veraPDF) was run.**

| Level | Without attachment | With attachment |
|---|---|---|
| Default (PDF 1.7) | made | made |
| A-1b, A-1a | made | refused |
| A-2b, A-2u, A-2a | made | refused |
| A-3b, A-3u, A-3a | made | made |
| A-4 | made | refused |
| A-4f, A-4e | made | made |
| UA-1 | made | made |

The refusal message is "document contains an attached file".

### Attached files

Yes. `pdf.attach` with data given in memory works. `pdfdetach -list` showed the file. Attaching the sealed file after the PDF is made (`finalize --attach`) was **not** tested.

### Size

The program is the test harness: Typst, the PDF exporter, lopdf, three fonts and three small sample sources. The real `tegas` program will be bigger. Sizes in bytes.

| Build | Raw | gzip -9 | brotli 11 |
|---|---|---|---|
| native, release (`opt-level = 3`) | 27,574,048 | 12,757,540 | 9,040,383 |
| native, small (`opt-level = "z"`) | 18,880,672 | 9,660,781 | 7,596,095 |
| `wasm32-wasip1`, release | 30,742,289 | 10,679,163 | 7,507,914 |
| `wasm32-wasip1`, small | 22,647,742 | 8,525,706 | 6,353,162 |
| `wasm32-unknown-unknown`, release | 30,673,959 | 10,598,764 | 7,497,107 |

All use LTO, one codegen unit, stripped symbols and `panic = "abort"`. The small build for `wasm32-unknown-unknown` and `wasm-opt` were not tried. The three fonts are 353,256 bytes, so fonts are not why it is big.

### Speed and memory (rough)

The laptop was heavily loaded (load average about 70), so treat these as upper bounds, not benchmarks.

- Native, 4 page report: 0.11 to 0.34 s, about 50 MB peak memory.
- wasm under node, same report, 5 runs: 800, 190, 274, 304, 198 ms. About 38 MB of wasm memory.

A first full native build took 13 minutes on the loaded laptop.

### Adding a page with lopdf

Yes. We made the signature page as its own Typst PDF, then added it as an incremental update (`IncrementalDocument`). Tested on default, A-2b and A-3b with attachment:

- The first N bytes of the result equal the original file (N = 117,244, 120,501 and 120,947).
- Page count went from 4 to 5. The 4 old pages rendered to identical images with `pdftoppm`.
- The attached file was still listed.
- Native and both wasm builds gave the same bytes.

Limits:

- The new page is **not tagged**. It is not in the old structure tree. So the result is not accessible, and cannot claim PDF/A "a" levels or PDF/UA.
- The result was **not validated** as PDF/A.
- The document ID and XMP metadata are left as they were. PDF rules expect the second half of the ID to change on update.
- Fonts are stored again for the new page (13 to 17 KB more).
- Anyone can undo an update by cutting the file. `verify` must rebuild and compare, as the design already says.
- Only PDFs made by Typst were tested.

### Raw results

`sha256` is the first 16 hex digits. All other builds matched the native one.

| Case | Bytes | sha256 |
|---|---|---|
| plain | 117244 | 988d09c235d82f23 |
| attach | 117656 | 36e1c55197e12902 |
| stress | 23882 | 1a80b0829bc69063 |
| nodate | 117069 | f0a9e1dd0400e08b |
| otherident | 117244 | 614c87048fa01f90 |
| a-1b | 104860 | 608485e8738dc39d |
| a-1a | 104860 | 0ab5da38e5506ec2 |
| a-2b | 120501 | 42ca06a0a295f090 |
| a-2u | 120501 | 75af3e7fe453f816 |
| a-2a | 120529 | f51089111da5d684 |
| a-3b | 120501 | 11153f2b77ecf353 |
| a-3b+attach | 120947 | 7993b942fd1f3e81 |
| a-3u | 120501 | 4d11cac13624f6f4 |
| a-3u+attach | 120947 | c55c642778af0e0f |
| a-3a | 120529 | 5d37119b29ce0e0a |
| a-3a+attach | 120975 | c94cf5173fc6a43f |
| a-4 | 120821 | 6a07cba811c7b6bd |
| a-4f | 120899 | 97435dbb7d6e977e |
| a-4f+attach | 121309 | aefee7e32a4dad78 |
| a-4e | 120863 | c218d4eac90e5865 |
| a-4e+attach | 121309 | 3db064d370f8f5d0 |
| ua-1 | 117417 | e936acc1d016ba29 |
| ua-1+attach | 117829 | e6493751f27a5da5 |
| append:plain | 130738 | a24d2910a620616d |
| append:a-2b | 137677 | a6450e4e4063284b |
| append:a-3b+attach | 138123 | 432aeca6212eeb22 |

Refused: every `+attach` case for A-1b, A-1a, A-2b, A-2u, A-2a and A-4.

## Fonts

Both are under the SIL Open Font License 1.1. We checked `OFL.txt` in the upstream repository and in `google/fonts`. Neither header declares a Reserved Font Name. The licence lets us build them into the program and share them. We must ship the licence text and copyright line, and must not sell the fonts on their own.

| Font | Upstream | Copyright |
|---|---|---|
| Host Grotesk | github.com/Element-Type/HostGrotesk | 2023 The Host Grotesk Project Authors |
| JetBrains Mono | github.com/JetBrains/JetBrainsMono | 2020 The JetBrains Mono Project Authors |

We took the variable fonts from `github.com/google/fonts` at commit `ba5b6e57f9ba58c967fbe54dafb5eaa12fcc77c9`, folders `ofl/hostgrotesk` and `ofl/jetbrainsmono`. Copy them into the repository with their `OFL.txt`. Do not download them during a build.

| File (renamed, without `[wght]`) | Bytes | sha256 |
|---|---|---|
| HostGrotesk.ttf | 81,784 | `74c77b8e850d58dd3d8b22e39111a73bef3450de9fb57018ef99119f2d484f5d` |
| HostGrotesk-Italic.ttf | 84,264 | `8e16d5b25106332b4330ab02f59bfeb7bb40ba0c060c3053f4c08d4ca8ae4d22` |
| JetBrainsMono.ttf | 187,208 | `48715a42ec242c21e9f02692891e147d022299a52e48d5e413e1a942193ffeda` |

Regular and bold text looked right when rendered. One oddity: the embedded Host Grotesk is named `HostGrotesk-Light` in the PDF for both weights, because Light is the file's default name. We did not take a JetBrains Mono italic, so italic code is untested.

## Fonts for the other styles

Added 2026-12-25. Same repository and commit as above, folders `ofl/stixtwotext`, `ofl/archivonarrow` and `ofl/atkinsonhyperlegiblenext`. All under the SIL Open Font License 1.1; the licence text of each is beside the files. The STIX licence reserves only the name "TM Math", so a cut-down file keeps its own name. The other two declare no reserved name.

| Font | Upstream | Copyright |
|---|---|---|
| STIX Two Text | github.com/stipub/stixfonts | 2001-2021 The STIX Fonts Project Authors |
| Archivo Narrow | github.com/Omnibus-Type/ArchivoNarrow | 2019 The Archivo Narrow Project Authors |
| Atkinson Hyperlegible Next | github.com/googlefonts/atkinson-hyperlegible-next | 2020-2024 The Atkinson Hyperlegible Next Project Authors |

| File (renamed, without `[wght]`) | Bytes | sha256 |
|---|---|---|
| STIXTwoText.ttf, cut | 109,872 | `3f850f6580a81af929d2c7ec395295cb6a71ade33c58fb6a82302da11cd9e5e5` |
| STIXTwoText-Italic.ttf, cut | 119,652 | `69ecb8782b2fe2185337d224d270363103d6fda224576d48ac7821f24b68b0db` |
| ArchivoNarrow.ttf | 93,304 | `adbe027f625c8393ae0f6e174e32e233dda485bc3eda5153ce428275394ef97f` |
| ArchivoNarrow-Italic.ttf | 98,456 | `147c09214be086bf1c70311ffb66f4f5a252e48f828f1d49e35ae56951016cc6` |
| AtkinsonHyperlegibleNext.ttf | 114,552 | `5a455d1cfa099b601ab70751bb9673e8fe1854dc4500c80e1a220d0d75e31745` |
| AtkinsonHyperlegibleNext-Italic.ttf | 123,916 | `ce9cffed32742ad2d9238c561a93220385e5934cdc02b8eb4097a50efa957dc6` |

STIX Two Text is cut to Latin and the signs documents use, from the upstream files (`STIXTwoText[wght].ttf`, 418,956 bytes, sha256 `7962b8b7811e6a896c9a91a0bccbb5241047770eb24d4997c5cb5fe21d5c0df2`; `STIXTwoText-Italic[wght].ttf`, 454,368 bytes, sha256 `88c0e2e316eaff56eddc9e51e4850317e2a1e490bbf758b2dec4793aedba9c74`). The result is committed; a build never cuts a font. It was made with `hb-subset` of HarfBuzz 14.2.1, for each of the two files:

```sh
hb-subset 'STIXTwoText[wght].ttf' \
  --unicodes=20-7E,A0-17F,218-21B,2C6-2DD,300-308,1E00-1EFF,2009-2015,2018-201E,2020-2022,2026,202F,2030,2032,2033,2039,203A,2044,2070-209C,20A0-20BF,2116,2122,2190-2193,2212,2248,2260,2264,2265 \
  --layout-features='kern,liga,mark,mkmk,ccmp,lnum,tnum' -o STIXTwoText.ttf
```

What was checked (fontTools 4.63.0): all of printable ASCII is in every file. Spaces are 0.225 to 0.235 em in STIX Two Text, 0.228 em in Archivo Narrow and 0.28 em in Atkinson Hyperlegible Next. Digits have one width in STIX Two Text and Archivo Narrow. In Atkinson Hyperlegible Next they differ unless the `tnum` feature is on, so tables turn it on. Some signs are not in a family (for example the won, baht and peso signs); they come from the symbols font, as SPEC section 15 says.

## Not decided here

Other engines were not measured. If 6 MB is too much for phones, the design's fallback applies: seal and finalize on desktop only. A test on real phones decides.

## Run it again

The test program is gone from the tree. Its lesson is kept by the tests of `crates/tegas-render`, which compare native and `wasm32-unknown-unknown` bytes:

```sh
cargo build -p tegas-render --release --example wasm_bytes --target wasm32-unknown-unknown
cargo test -p tegas-render --release --test wasm -- --ignored
```
