# Laporan UAT Aplikasi Presensi Karyawan

- **Klien:** PT Contoh Tekstil
- **Vendor:** CV Sampel Digital
- **Proyek:** Aplikasi presensi karyawan
- **Versi:** 2.3.0
- **Tanggal:** 8 Februari 2027
- **Periode uji:** 1 Februari 2027 sampai 5 Februari 2027

## Ringkasan

Sebanyak 28 skenario diuji atau direncanakan untuk diuji, dengan hasil berikut.

| Hasil | Jumlah |
|---|---:|
| pass | 21 |
| fail | 4 |
| blocked | 1 |
| not-run | 2 |
| **Total** | **28** |

- Gagal: PR-05, PR-07, PR-13, dan PR-18. PR-13 menjadi gagal pada uji ulang.
- Terblokir: PR-22, karena akses ke server penggajian belum diberikan.
- Belum dijalankan: PR-15 dan PR-28.
- Ada 5 temuan. Yang berstatus `open` adalah TM-01 (`critical`), TM-03 (`high`), dan TM-05 (`medium`). TM-04 (`low`) ditunda. TM-02 (`high`) ditandai sudah diperbaiki oleh tim vendor, tetapi menurut klien masih terbuka dan belum dicek ulang.

## Hasil Uji

### Masuk dan pulang

| ID | Skenario | Diharapkan | Aktual | Hasil | Bukti |
|---|---|---|---|---|---|
| PR-01 | Absen masuk dengan lokasi di dalam pabrik | Absen tercatat | Sesuai harapan | pass | masuk.png |
| PR-02 | Absen di luar pabrik | Absen ditolak | Sesuai harapan | pass | luar-area.png |
| PR-03 | Absen pulang | Jam kerja terhitung | Sesuai harapan | pass | pulang.png |
| PR-04 | Absen dua kali | Hanya dihitung sekali | Sesuai harapan | pass | ganda.png |
| PR-05 | Absen tanpa sinyal | Data disimpan lalu dikirim | Data hilang setelah aplikasi ditutup | fail | tanpa-sinyal.log |
| PR-06 | Absen dengan foto wajah | Foto wajah diambil saat absen | Sesuai harapan | pass | wajah.png |
| PR-07 | Shift malam yang lewat tengah malam | Dihitung satu hari kerja | Terpecah jadi dua hari | fail | shift-malam.png |
| PR-08 | Terlambat lebih dari 10 menit | Diberi tanda | Sesuai harapan | pass | terlambat.png |

### Cuti dan izin

| ID | Skenario | Diharapkan | Aktual | Hasil | Bukti |
|---|---|---|---|---|---|
| PR-09 | Ajukan cuti | Atasan dapat pemberitahuan | Sesuai harapan | pass | ajukan-cuti.png |
| PR-10 | Atasan menyetujui cuti | Sisa cuti berkurang | Sesuai harapan | pass | setuju-cuti.png |
| PR-11 | Atasan menolak cuti | Cuti ditolak dengan alasan | Sesuai harapan | pass | tolak-cuti.png |
| PR-12 | Izin sakit | Surat dokter dapat diunggah | Sesuai harapan | pass | surat-sakit.pdf |
| PR-13 | Ajukan cuti melebihi sisa | Pengajuan ditolak | Pada uji ulang, sisa cuti jadi minus | fail | cuti-minus.png |
| PR-14 | Batalkan pengajuan sebelum disetujui | Pengajuan dibatalkan | Sesuai harapan | pass | batal-cuti.png |
| PR-15 | Cuti bersama oleh HRD | Cuti bersama diisi massal | Belum dijalankan: daftar cuti bersama 2027 belum dikirim klien | not-run | |

### Lembur

| ID | Skenario | Diharapkan | Aktual | Hasil | Bukti |
|---|---|---|---|---|---|
| PR-16 | Ajukan lembur sebelum jam pulang | Pengajuan lembur dapat dibuat | Sesuai harapan | pass | ajukan-lembur.png |
| PR-17 | Lembur tanpa persetujuan | Tidak dihitung | Sesuai harapan | pass | lembur-tanpa-izin.png |
| PR-18 | Upah lembur hari libur | Dihitung dua kali lipat | Hanya dihitung 1,5 kali | fail | lembur-libur.csv |
| PR-19 | Batas lembur 4 jam per hari | Muncul peringatan | Sesuai harapan | pass | batas-lembur.png |

### Laporan dan akun

| ID | Skenario | Diharapkan | Aktual | Hasil | Bukti |
|---|---|---|---|---|---|
| PR-20 | Rekap bulanan | Rekap tersaji per bagian | Sesuai harapan | pass | rekap-bagian.pdf |
| PR-21 | Unduh rekap untuk penggajian | Rekap dapat diunduh | Sesuai harapan | pass | gaji-januari.csv |
| PR-22 | Sambungan ke program penggajian | Aplikasi tersambung ke program penggajian | Terblokir: akses ke server penggajian belum diberikan | blocked | |
| PR-23 | Akses data oleh karyawan | Karyawan hanya melihat datanya sendiri | Sesuai harapan | pass | hak-akses.png |
| PR-24 | HRD mengubah jam absen | Perubahan disertai catatan alasan | Sesuai harapan | pass | ubah-jam.png |
| PR-25 | Hapus riwayat perubahan | Riwayat tidak bisa dihapus | Sesuai harapan | pass | riwayat.png |
| PR-26 | Karyawan keluar | Akun dinonaktifkan | Sesuai harapan | pass | |
| PR-27 | Ganti ponsel | Perlu persetujuan HRD | Sesuai harapan | pass | ganti-ponsel.png |
| PR-28 | 500 orang absen dalam 10 menit | Semua absen tertangani | Belum dijalankan | not-run | |

## Temuan

| ID | Uji | Temuan | Tingkat | Status |
|---|---|---|---|---|
| TM-01 | PR-05 | Data absen tanpa sinyal hilang | critical | open |
| TM-02 | PR-07 | Shift malam terpecah | high | fixed |
| TM-03 | PR-18 | Upah lembur libur salah | high | open |
| TM-04 | PR-01 | Tombol absen tertutup di layar kecil | low | deferred |
| TM-05 | PR-13 | Cuti melebihi sisa tidak ditolak, sisa cuti jadi minus | medium | open |

- TM-01: perbaikan direncanakan dikirim sekitar pertengahan Februari 2027.
- TM-02: status `fixed` adalah tanda dari tim vendor dan belum dicek ulang (lihat Pertanyaan Terbuka).

## Penanda Tangan

| Nama | Jabatan | Organisasi | Surel |
|---|---|---|---|
| Bayu Sampel | Manajer proyek | CV Sampel Digital | bayu@digital.example |
| Ratna Contoh | Kepala HRD | PT Contoh Tekstil | |

## Pertanyaan Terbuka

- Status TM-02 bertentangan: tim CV Sampel Digital menandai sudah diperbaiki, sedangkan Ibu Ratna dari PT Contoh Tekstil menyatakan di perangkatnya masih terbuka. Belum dicek ulang.
- Surel Ibu Ratna Contoh belum dicatat.
- Bukti PR-26 tidak sempat disimpan, padahal hasilnya `pass`.
- Alasan PR-28 belum dijalankan tidak disebutkan.
- Tanggal pasti pengiriman perbaikan TM-01 belum ditentukan.
- Daftar cuti bersama 2027 belum dikirim klien, sehingga PR-15 belum dapat dijalankan.
- Akses ke server penggajian belum diberikan, sehingga PR-22 masih terblokir.
