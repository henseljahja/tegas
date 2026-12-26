---
source-hash: c5320e6cf9a8197e
title: Tegas: format dokumen yang diperiksa dan bisa ditandatangani
description: Tegas adalah format dokumen bertipe yang ketat dan terbaca seperti Markdown. Diperiksa sekali, diekspor ke banyak format, dan ditandatangani dengan login Anda sendiri.
headline: Satu sumber yang diperiksa untuk semua keluaran, dan bisa ditandatangani.
lead: Tegas (artinya mantap dan jelas) adalah format dokumen bertipe yang ketat. Berkas .tegas terbaca seperti Markdown, tetapi setiap nilai punya tipe dan diperiksa. Sumber terbuka, Apache 2.0, ditulis dengan Rust.
try: Coba editor
install: Pasang
open: Buka berkas tersegel
status: Masih tahap awal, dibangun secara terbuka. Tanda tangan masih pratinjau. Jangan dipakai untuk persetujuan sungguhan.
status-link: Apa yang belum terbukti
docs-language: Dokumentasinya dalam bahasa Inggris.
demo: Total yang salah adalah kesalahan. Coba sendiri.
demo-amount: Total yang tertulis di berkas, IDR
demo-break: Tulis total yang salah
demo-fix: Kembalikan total yang benar
demo-source: Sumbernya: tabel di quote.tegas
demo-document: Dokumennya
demo-ok: Tidak ada kesalahan. Jumlah barisnya cocok. Fakta, nama, dan istilah hukum tidak diperiksa.
demo-bad: Pemeriksaan menolak berkas ini.
demo-none: Tidak ada dokumen yang dibuat. Tegas tidak mengekspor berkas yang punya kesalahan.
demo-wait: Memeriksa
demo-old: Peramban ini tidak bisa membuka program pemeriksa. Pakai versi terbaru Safari, Chrome, Edge, atau Firefox.
demo-failed: Program pemeriksa tidak bisa dimuat.
demo-noscript: Contoh ini butuh JavaScript untuk menjalankan pemeriksa. Kalau totalnya diubah menjadi IDR 1600000, pesannya:
picture-alt: Halaman pertama contoh
word-title: Pekerjaan situs web, Desember
word-costs: Harga
word-decision: Keputusan
word-decision-text: Kami menerima penawaran ini.
word-after: Akibat
word-after-text: Pekerjaan mulai bulan Januari.
word-item: Uraian
word-amount: Jumlah
word-setup: Pemasangan
word-testing: Pengujian
word-total: Jumlah
---

## Satu sumber, banyak keluaran

Berkas yang sama menghasilkan dokumen, berkas data, dan berkas API.

| Hasilnya | Format |
|---|---|
| Dokumen | PDF, HTML, Word, Excel (tabel) |
| Data dan pengaturan | JSON, YAML, TOML, env, properties, Compose, Kubernetes |
| Deskripsi API | OpenAPI, JSON Schema, proto |

```sh
tegas export pdf report.tegas -o report.pdf
tegas export docx report.tegas -o report.docx
tegas export xlsx report.tegas --tables-only -o report.xlsx
tegas export k8s config.tegas
tegas export openapi api.tegas
```

Kalau sebuah format tidak bisa menyatakan sesuatu di dokumen Anda, ekspor berhenti dengan pesan kesalahan. Berkas data dan API butuh bagian data atau API. Yang diperiksa adalah tipe, total, dan bagian wajib, bukan benar tidaknya sebuah pernyataan.

[Lihat jenis dokumen](../../profiles)

## Gaya, rumus, dan berkas lain

Sebelas gaya siap pakai mengubah tampilan dokumen tanpa mengubah isinya. [Lihat gayanya](../../themes)

Tegas sekarang punya rumus dengan notasi LaTeX, bisa mengimpor dan mengekspor Markdown, serta mengekspor tabel sebagai CSV dan dokumen sebagai `.tex`.

## Tanda tangan dengan login sendiri

Beberapa orang bisa menandatangani dengan login mereka di Google, Microsoft, atau penyedia OpenID Connect lain. Tidak ada server kami yang terlibat dalam penandatanganan.

| Orang | Peran | Keadaan |
|---|---|---|
| `hana@vendor.example` | pembuat | **sudah tanda tangan** |
| `budi@client.example` | penanda tangan | **sudah tanda tangan** |
| `rina@client.example` | penanda tangan | *menunggu* |

Ini contoh dengan orang rekaan. Tidak ada pendaftaran login bawaan: seseorang harus mendaftarkannya di penyedia. Login baru diuji dengan penyedia tiruan.

[Cara kerja tanda tangan](../../README.md#sign)

## Di peramban

Halaman tanda tangan membuka, membaca, menandatangani, menggabungkan, memeriksa, dan memfinalkan berkas tersegel. Editor memeriksa teks `.tegas` saat Anda mengetik, menampilkan pratinjau, dan mengekspor satu blok. Tidak ada berkas yang diunggah dan tidak ada analitik. Demo di sini belum punya login, jadi jangan menandatangani di situ.

## Yang tidak diklaim Tegas

- Tegas tidak mengklaim membuat AI lebih akurat. Dalam [uji kami sendiri](../../bench/RESULTS.md), dokumen yang ditulis dengan Tegas punya lebih banyak kesalahan daripada Markdown biasa atau JSON yang diperiksa.
- Tidak ada klaim hukum. Belum ada ahli hukum yang meninjaunya.
- Belum ada tinjauan keamanan dari pihak luar.

[Daftar lengkap yang belum terbukti](../../README.md#not-proven-yet)

## Pasang

Di macOS dan Linux, perintah ini memasang program dari rilis terbaru dan memeriksa jumlah SHA-256-nya:

```sh
curl -fsSL https://raw.githubusercontent.com/straventa/tegas/main/install.sh | sh
```

Panduan berisi cara untuk Windows, GitHub Actions, paket Python dan Node, serta cara membangun dari kode sumber.

[Pasang dan pakai](../../README.md#install)

## Ikut membangun

Baca [cara berkontribusi](../../CONTRIBUTING.md), tanda tangani commit Anda (DCO), dan laporkan masalah keamanan [secara pribadi](../../SECURITY.md).
