# Laporan UAT Aplikasi Presensi Karyawan

- **Klien:** PT Contoh Tekstil
- **Vendor:** CV Sampel Digital
- **Proyek:** Aplikasi presensi karyawan
- **Versi:** 2.3.0
- **Tanggal:** 8 Februari 2027
- **Periode uji:** 1 Februari 2027 – 5 Februari 2027

## Ringkasan

Versi 2.3.0 diuji pada 1 sampai 5 Februari 2027. Dari 28 skenario uji, 21 lulus, 4 gagal, 1 terblokir, dan 2 belum dijalankan.

- **Gagal:** PR-05 (absen tanpa sinyal), PR-07 (shift malam), PR-13 (cuti melebihi sisa), PR-18 (upah lembur hari libur).
- **Terblokir:** PR-22 (sambungan ke program penggajian), karena akses ke server penggajian belum diberikan.
- **Belum dijalankan:** PR-15 (cuti bersama) dan PR-28 (500 orang absen dalam 10 menit).

Temuan yang masih terbuka: TM-01 (kritis), TM-03 (tinggi), dan TM-05 (sedang). TM-02 ditandai sudah diperbaiki, tetapi belum dicek ulang. TM-04 ditunda.

## Hasil

Hasil per bagian dari daftar uji. Nama berkas adalah bukti yang disimpan.

### Masuk dan pulang

| ID | Skenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| PR-01 | Absen masuk dengan lokasi di dalam pabrik, tercatat | | | pass | masuk.png |
| PR-02 | Absen di luar pabrik ditolak | | | pass | luar-area.png |
| PR-03 | Absen pulang, jam kerja terhitung | | | pass | pulang.png |
| PR-04 | Absen dua kali hanya dihitung sekali | | | pass | ganda.png |
| PR-05 | Absen tanpa sinyal disimpan lalu dikirim | | Data hilang setelah aplikasi ditutup | fail | tanpa-sinyal.log |
| PR-06 | Foto wajah diambil saat absen | | | pass | wajah.png |
| PR-07 | Shift malam yang lewat tengah malam dihitung satu hari kerja | | Terpecah jadi dua hari | fail | shift-malam.png |
| PR-08 | Terlambat lebih dari 10 menit diberi tanda | | | pass | terlambat.png |

### Cuti dan izin

| ID | Skenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| PR-09 | Ajukan cuti, atasan dapat pemberitahuan | | | pass | ajukan-cuti.png |
| PR-10 | Atasan menyetujui cuti, sisa cuti berkurang | | | pass | setuju-cuti.png |
| PR-11 | Atasan menolak cuti dengan alasan | | | pass | tolak-cuti.png |
| PR-12 | Unggah surat dokter untuk izin sakit | | | pass | surat-sakit.pdf |
| PR-13 | Cuti melebihi sisa ditolak | | Sisa cuti jadi minus | fail | cuti-minus.png |
| PR-14 | Batalkan pengajuan sebelum disetujui | | | pass | batal-cuti.png |
| PR-15 | Cuti bersama diisi massal oleh HRD | | Belum dijalankan. Daftar cuti bersama 2027 belum dikirim klien. | not-run | |

PR-13 awalnya dicatat lulus dengan bukti sisa-cuti.png. Pada uji ulang, sisa cuti menjadi minus, sehingga hasilnya diubah menjadi gagal dan bukti sisa-cuti.png diganti dengan cuti-minus.png. Temuan TM-05 dibuat dari PR-13.

### Lembur

| ID | Skenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| PR-16 | Ajukan lembur sebelum jam pulang | | | pass | ajukan-lembur.png |
| PR-17 | Lembur tanpa persetujuan tidak dihitung | | | pass | lembur-tanpa-izin.png |
| PR-18 | Upah lembur hari libur dua kali lipat | | Hanya dihitung 1,5 kali | fail | lembur-libur.csv |
| PR-19 | Batas lembur 4 jam per hari diperingatkan | | | pass | batas-lembur.png |

### Laporan dan akun

| ID | Skenario | Expected | Actual | Result | Evidence |
|---|---|---|---|---|---|
| PR-20 | Rekap bulanan per bagian | | | pass | rekap-bagian.pdf |
| PR-21 | Unduh rekap untuk penggajian | | | pass | gaji.csv atau gaji-januari.csv |
| PR-22 | Sambungan ke program penggajian | | Terblokir. Akses ke server penggajian belum diberikan. | blocked | |
| PR-23 | Karyawan hanya melihat datanya sendiri | | | pass | hak-akses.png |
| PR-24 | HRD mengubah jam absen dengan catatan alasan | | | pass | ubah-jam.png |
| PR-25 | Riwayat perubahan tidak bisa dihapus | | | pass | riwayat.png |
| PR-26 | Akun karyawan keluar dinonaktifkan | | | pass | |
| PR-27 | Ganti ponsel perlu persetujuan HRD | | | pass | ganti-ponsel.png |
| PR-28 | 500 orang absen dalam 10 menit | | Belum dijalankan. | not-run | |

## Temuan

| ID | Uji | Severity | Status |
|---|---|---|---|
| TM-01 | PR-05 | critical | open |
| TM-02 | PR-07 | high | fixed |
| TM-03 | PR-18 | high | open |
| TM-04 | PR-01 | low | deferred |
| TM-05 | PR-13 | medium | open |

- **TM-01:** data absen tanpa sinyal hilang. Perbaikan direncanakan dikirim sekitar pertengahan Februari 2027.
- **TM-02:** shift malam terpecah. Tim menandai sudah diperbaiki. Ibu Ratna Contoh dari klien menyatakan masih terbuka di perangkatnya. Belum dicek ulang.
- **TM-03:** upah lembur hari libur salah.
- **TM-04:** tombol absen tertutup di layar kecil.
- **TM-05:** sisa cuti menjadi minus pada uji ulang PR-13.

## Penandatangan

| Nama | Organisasi | Email | Peran |
|---|---|---|---|
| Bayu Sampel | CV Sampel Digital | bayu@digital.example | manajer proyek |
| Ratna Contoh | PT Contoh Tekstil | | kepala HRD |

## Pertanyaan terbuka

- **Nama berkas PR-21:** daftar hasil uji menulis gaji.csv, sedangkan catatan tambahan menulis gaji-januari.csv. Belum dipastikan yang benar.
- **Status TM-02:** tim menandai fixed, tetapi Ibu Ratna Contoh dari klien menyatakan masih terbuka di perangkatnya. Belum dicek ulang.
- **Email penandatangan Ratna Contoh:** belum dicatat.
- **Bukti PR-26:** tidak disimpan, sehingga kolom evidence kosong.
- **Expected dan Actual:** tidak dicatat terpisah per skenario. Kolom Actual hanya diisi untuk skenario yang tidak lulus, sesuai catatan yang diberikan.
- **PR-22:** pihak yang akan memberi akses ke server penggajian belum disebut.
- **PR-15 dan PR-28:** belum dijalankan. PR-15 menunggu daftar cuti bersama 2027 dari klien. Alasan PR-28 belum dijalankan tidak disebut.
