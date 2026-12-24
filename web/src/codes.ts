/** Indonesian texts for the codes of sealed files (`spec/SEAL.md` section 13).
 * English is the message of the engine itself. */
export const codeId: Record<string, string> = {
  S1001: "Batas ukuran atau jumlah terlampaui.",
  S1002: "Berkas terpotong atau bukan berkas tersegel.",
  S1003: "Header zip memuat nilai yang tidak diizinkan, atau dua header berbeda.",
  S1004: "Ada byte di dalam zip yang bukan milik berkas mana pun.",
  S1005: "Ada nama berkas yang tidak diizinkan.",
  S1006: "Dua berkas bernama sama, atau hanya beda huruf besar dan kecil.",
  S1007: "Urutan berkas tidak sesuai urutan baku.",
  S1008: "Ada CRC-32 yang salah. Berkas rusak atau diubah.",
  S1009: "Berkas yang wajib ada di setiap berkas tersegel tidak ditemukan.",
  S1010: "Ada berkas yang tidak tercantum dalam pernyataan.",
  S1011: "Ada berkas yang hilang atau berbeda dari pernyataan.",
  S2001: "Pernyataan tidak ditulis dalam bentuk bakunya.",
  S2002: "Versi atau algoritma pernyataan tidak dikenal.",
  S2003: "Ada anggota pernyataan yang nilainya salah.",
  S2004: "Orang yang sama tercantum dua kali sebagai penanda tangan.",
  S2005: "Judul, profil, atau tema berbeda dari dokumennya.",
  S3001: "Dokumen punya galat, atau belum bisa disegel dalam bentuk ini.",
  S3002: "Profil adalah salinan yang diubah atau palsu dari profil resmi, atau tidak bisa dibaca.",
  S3003: "Profil lebih baru daripada program ini.",
  S3004: "Tema adalah salinan yang diubah atau palsu dari tema resmi, atau tidak bisa dibaca.",
  S3005: "Tema lebih baru daripada program ini.",
  S3006: "PDF tidak dibuat dari sumber ini. Jangan ditandatangani.",
  S3007: "PDF tidak bisa dibuat ulang untuk dibandingkan, karena mesinnya tidak ada atau versinya lain.",
  S3008: "Versi mesin ini tidak pernah dirilis.",
  S3009: "Mesin tidak bisa membuat PDF.",
  S3010: "Profilnya bukan yang diminta.",
  S3011: "Penyusunnya bukan yang diharapkan.",
  S4001: "Berkas tanda tangan tidak ditulis dalam bentuk bakunya.",
  S4002: "Nama berkas tanda tangan tidak sama dengan hash isinya.",
  S4003: "Catatan yang ditandatangani tidak diizinkan oleh versi ini.",
  S4004: "Tanda tangan ini untuk pernyataan lain.",
  S4005: "Tanda tangan Ed25519 salah.",
  S4006: "Login tidak dibuat untuk tanda tangan ini.",
  S4007: "Orang yang login tidak disebut dalam pernyataan untuk peran ini.",
  S4008: "Cap waktu salah atau bukan untuk tanda tangan ini.",
  S4009: "Cap waktu tidak bisa ditelusuri ke akar yang tepercaya.",
  S4010: "Penyusun belum tanda tangan.",
  S4011: "Ada penanda tangan wajib yang belum tanda tangan.",
  S4012: "Ada penanda tangan yang menolak.",
  S4013: "Satu orang menandatangani sekaligus menolak.",
  S4014: "Orang ini sudah memberi keputusan di salinan ini.",
  S4015: "Dokumen tidak menyebut sebuah lampiran, padahal tanda tangan Anda ikut mencakupnya. Buka dulu sebelum melanjutkan.",
  S5001: "Token login tidak bisa dibaca.",
  S5002: "Token login memakai algoritma atau header yang tidak diizinkan.",
  S5003: "Penyedia login ini tidak ada dalam daftar tepercaya.",
  S5005: "Penyedia ini tidak boleh menjamin domain email tersebut.",
  S5006: "Login dibuat untuk aplikasi yang tidak ada dalam daftar tepercaya.",
  S5007: "Daftar kunci tidak memuat kunci untuk login ini.",
  S5008: "Login berasal dari organisasi lain.",
  S5009: "Kunci tidak cocok dengan algoritma dalam token.",
  S5010: "Tanda tangan penyedia pada token salah.",
  S5011: "Kunci tidak terlihat dipakai pada waktu login itu.",
  S5012: "Waktu dalam token salah atau berada di masa depan.",
  S5013: "Penyedia tidak mengonfirmasi email ini.",
  S5014: "Email tidak dikonfirmasi oleh domainnya.",
  S5015: "Email atau ID pengguna tidak sama dengan yang ada di pernyataan.",
  S5016: "Token tidak memuat email, padahal penyedia jenis ini wajib mengirimnya.",
  S6001: "Berkas perusahaan tidak bisa dibaca atau nilainya salah.",
  S6002: "Berkas perusahaan untuk domain lain, bukan domain asalnya.",
  S6003: "Domain email publik tidak bisa dijamin siapa pun.",
  S6004: "Berkas perusahaan bertentangan dengan entri yang sudah ada.",
  S6005: "Daftar tepercaya tidak bisa dibaca atau nilainya salah.",
  S6006: "Daftar kunci tidak bisa dibaca atau nilainya salah.",
  S6007: "Dua kunci berbeda memakai penerbit dan ID kunci yang sama.",
  S6008: "Jawaban dari penyedia login tidak bisa dipakai.",
  S6009: "Sidik jari berkas perusahaan tidak sama dengan yang dikonfirmasi.",
  S6010: "Daftar kunci perusahaan memuat kunci penyedia yang bukan hanya milik perusahaan itu.",
  S6011: "Sertifikat akar yang diberikan tidak bisa dipakai.",
  S7001: "Berkas tersegel punya kegagalan, sehingga PDF final tidak bisa dibuat.",
  S7002: "PDF final tidak dibuat dari berkas tersegel ini, atau sudah diubah.",
  S7003: "PDF ini tidak dibuat oleh proses finalisasi.",
  S7004: "PDF final tidak bisa dibuat ulang untuk dibandingkan, karena mesinnya tidak ada atau versinya lain, atau document.pdf tidak dibandingkan dengan sumbernya.",
  S7005: "Ada tambahan setelah PDF difinalisasi.",
  S7006: "PDF final memuat tanda tangan PDF yang salah atau tidak diizinkan.",
  S7007: "Meterai atau tanda tangan tersertifikasi tidak bisa dikonfirmasi.",
  S8001: "Salinan-salinan ini bukan dari dokumen tersegel yang sama.",
};

/** The code that starts an engine message, also after the number of a copy. */
export function codeOf(message: string): string | undefined {
  return /^(?:\d+: )?(S\d{4})\b/.exec(message)?.[1];
}

/** Who vouches for a login, as the engine says it, in Indonesian. */
export function vouchedId(by: string): string {
  return by
    .replace(/^the provider of (.+), by user ID$/, "penyedia milik $1, lewat ID pengguna")
    .replace(/^the admin of (.+) vouches for this address$/, "admin $1 menjamin alamat ini")
    .replace(/^Google, managed by (.+)$/, "Google, dikelola oleh $1");
}

/** Where the entry of a login came from, as the engine says it, in Indonesian. */
export function sourceId(source: string): string {
  return source
    .replace(/^built-in$/, "bawaan")
    .replace(/^company file from (.+)$/, "berkas perusahaan dari $1")
    .replace(/^imported company file of (.+), fingerprint (.+)$/, "berkas perusahaan $1 yang diimpor, sidik jari $2");
}
