/** The templates of the editor are the sample documents. These are their titles
 * in the language of the page. */
import type { Lang } from "./i18n.ts";

/** By file name without the language of the document: English, Indonesian. */
const titles: Record<string, [string, string]> = {
  "uat-payment-page": ["User acceptance test: payment page", "Uji terima pengguna: halaman pembayaran"],
  "uat-absensi": ["User acceptance test: attendance", "Uji terima pengguna: absensi"],
  "uat-warehouse": ["User acceptance test: warehouse", "Uji terima pengguna: gudang"],
  "deliverable-website": ["Deliverable handover: website", "Serah terima hasil kerja: situs web"],
  "deliverable-pelatihan": ["Deliverable handover: training", "Serah terima hasil kerja: pelatihan"],
  "deliverable-data-migration": ["Deliverable handover: data migration", "Serah terima hasil kerja: migrasi data"],
  "contract-software": ["Contract: software", "Kontrak: perangkat lunak"],
  "contract-pengadaan": ["Contract: procurement", "Kontrak: pengadaan"],
  "contract-maintenance": ["Contract: maintenance", "Kontrak: pemeliharaan"],
  "sprint-shop": ["Sprint report: online shop", "Laporan sprint: toko daring"],
  "sprint-gudang": ["Sprint report: warehouse", "Laporan sprint: gudang"],
  "user-guide-invoice": ["User guide: invoices", "Panduan pengguna: faktur"],
  "panduan-kasir": ["User guide: cashier", "Panduan pengguna: kasir"],
  "minutes-weekly": ["Meeting minutes: weekly", "Notulen rapat: mingguan"],
  "notulen-rapat": ["Meeting minutes: team", "Notulen rapat: tim"],
  "record-queue": ["Decision record: queue", "Catatan keputusan: antrean"],
  "record-sensor-calibration": ["Record: sensor calibration", "Catatan: kalibrasi sensor"],
  "keputusan-penyimpanan": ["Decision record: storage", "Catatan keputusan: penyimpanan"],
  "api-orders": ["API description: orders", "Deskripsi API: pesanan"],
  "api-stock-rpc": ["API description: stock (RPC)", "Deskripsi API: stok (RPC)"],
  "config-web-kubernetes": ["Configuration: web on Kubernetes", "Konfigurasi: web di Kubernetes"],
  "config-aplikasi": ["Configuration: application", "Konfigurasi: aplikasi"],
  "quotation-booking": ["Quotation: booking system", "Penawaran harga: sistem pemesanan"],
  "invoice-network": ["Invoice: network work", "Faktur: pekerjaan jaringan"],
  "invoice-kasir": ["Invoice: cashier system", "Faktur: sistem kasir"],
  "purchase-order-laptops": ["Purchase order: laptops", "Pesanan pembelian: laptop"],
  "change-request-booking": ["Change request: booking system", "Permintaan perubahan: sistem pemesanan"],
  "statement-of-work-booking": ["Statement of work: booking system", "Lingkup kerja: sistem pemesanan"],
  "handover-laptops": ["Handover record: laptops", "Berita acara serah terima: laptop"],
  "payment-receipt": ["Payment receipt", "Kuitansi pembayaran"],
  "expense-claim-perjalanan": ["Expense claim: travel", "Klaim biaya: perjalanan"],
  "incident-review-checkout": ["Incident review: checkout", "Tinjauan insiden: pembayaran toko"],
};

/** What the document is written in. */
const written: Record<string, [string, string]> = {
  en: ["English document", "dokumen bahasa Inggris"],
  id: ["Indonesian document", "dokumen bahasa Indonesia"],
};

/** `file` is `NAME-en.tegas` or `NAME-id.tegas`. An unknown name is shown as it
 * is, and the tests refuse that. */
export function templateTitle(file: string, lang: Lang): string {
  const [, base, own] = /^(.*)-(en|id)\.tegas$/.exec(file) ?? [];
  const at = lang === "id" ? 1 : 0;
  const title = titles[base ?? ""]?.[at];
  return title ? `${title} (${written[own!]![at]})` : file;
}
