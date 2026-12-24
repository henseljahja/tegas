"""Turn a JSON document of format B into Markdown (A) and Tegas (C), for the tests of the scorer.

Only the tests use this. Writers never see it. The Markdown is made to look local: grouped
numbers, written months, translated headings and status words.
"""
import re

HEADINGS = {
    "id": {"summary": "Ringkasan", "results": "Hasil pengujian", "defects": "Temuan", "signers": "Penanda tangan",
           "deliverables": "Hasil yang diserahkan", "acceptance": "Syarat penerimaan", "cost": "Biaya", "parties": "Para pihak",
           "definitions": "Definisi", "scope": "Lingkup pekerjaan", "payment": "Pembayaran", "term": "Jangka waktu",
           "termination": "Pengakhiran", "disputes": "Penyelesaian sengketa", "goal": "Tujuan", "items": "Daftar pekerjaan",
           "attendees": "Peserta", "agenda": "Agenda", "decisions": "Keputusan", "actions": "Tindak lanjut",
           "open_questions": "Pertanyaan terbuka"},
    "en": {"items": "Items"},
}
LABELS = {
    "client": "Klien", "vendor": "Vendor", "project": "Proyek", "version": "Versi", "date": "Tanggal", "period": "Periode",
    "contract_number": "Nomor kontrak", "number": "Nomor", "effective_date": "Berlaku mulai", "end_date": "Tanggal berakhir",
    "value": "Nilai kontrak", "team": "Tim", "sprint": "Sprint", "start": "Mulai", "end": "Selesai", "place": "Tempat",
    "id": "Kode", "scenario": "Skenario", "expected": "Harapan", "actual": "Kenyataan", "result": "Hasil", "evidence": "Bukti",
    "test": "Uji", "severity": "Tingkat", "status": "Status", "name": "Nama", "organisation": "Perusahaan", "email": "Surel",
    "role": "Peran", "address": "Alamat", "representative": "Diwakili oleh", "milestone": "Tahap", "amount": "Jumlah",
    "item": "Uraian", "qty": "Banyak", "unit_price": "Harga satuan", "story": "Cerita", "points": "Poin", "reason": "Alasan",
    "present": "Hadir", "owner": "Penanggung jawab", "due": "Tenggat", "action": "Tugas", "decision": "Keputusan",
    "description": "Uraian", "note": "Catatan", "term": "Istilah", "meaning": "Arti", "npwp": "NPWP",
}
WORDS = {"pass": "Lulus", "fail": "Gagal", "blocked": "Terhambat", "not-run": "Belum dijalankan", "delivered": "Diserahkan",
         "partial": "Sebagian", "not-delivered": "Belum diserahkan", "done": "Selesai", "not-done": "Belum selesai",
         "dropped": "Dibatalkan", "open": "Terbuka", "cancelled": "Dibatalkan", "critical": "Kritis", "high": "Tinggi",
         "medium": "Sedang", "low": "Rendah", "fixed": "Sudah diperbaiki", "closed": "Ditutup", "deferred": "Ditunda"}
MONTHS = {"en": "January February March April May June July August September October November December".split(),
          "id": "Januari Februari Maret April Mei Juni Juli Agustus September Oktober November Desember".split()}
TOTALS = {"cost": "amount", "payment": "amount", "items": "points"}
HEAD = ("format", "kind", "title", "lang")


def local(text, lang):
    """Money and dates as people write them."""
    def money(m):
        whole, _, part = m[2].partition(".")
        whole = f"{int(whole):,}"
        if m[1] == "USD":
            return f"${whole}.{part or '00'}"
        return f"IDR {whole}" if lang == "en" else "Rp " + whole.replace(",", ".")
    text = re.sub(r"\b(IDR|USD) (\d+(?:\.\d+)?)", money, text)
    text = re.sub(r"(\d{4}-\d\d-\d\d)/(\d{4}-\d\d-\d\d)", r"\1 – \2", text)
    return re.sub(r"\b(\d{4})-(\d\d)-(\d\d)\b", lambda m: f"{int(m[3])} {MONTHS[lang][int(m[2]) - 1]} {m[1]}", text)


def parts(section):
    if isinstance(section, dict):
        return section["rows"], section.get("total")
    return section, None


def markdown(data):
    lang = data["lang"]
    name = lambda key: LABELS[key] if lang == "id" and key in LABELS else key.replace("_", " ").capitalize()

    def cell(key, value):
        if value is None:
            return ""
        if isinstance(value, bool):
            return {"en": ("No", "Yes"), "id": ("Tidak", "Ya")}[lang][value]
        if isinstance(value, list):
            return ", ".join(value)
        if key in ("result", "status", "severity"):
            return WORDS[value] if lang == "id" else value.replace("-", " ").capitalize()
        return local(str(value), lang).replace("|", "\\|")

    out = [f"# {data['title']}", ""]
    for key, value in data.items():
        if key not in HEAD and not isinstance(value, (list, dict)) and key not in HEADINGS["id"]:
            out.append(f"- **{name(key)}:** {local(str(value), lang)}")
    for key, value in data.items():
        if key == "other_sections":
            for section in value:
                out += ["", f"## {section['heading']}", "", local(section["text"], lang)]
        elif key in HEADINGS["id"]:
            out += ["", f"## {HEADINGS[lang].get(key, key.replace('_', ' ').capitalize())}", ""]
            rows, total = parts(value)
            if isinstance(rows, str):
                out.append(local(rows, lang))
            elif rows and isinstance(rows[0], str):
                out += [f"- {local(row, lang)}" for row in rows]
            else:
                keys = [k for k in dict.fromkeys(k for row in rows for k in row) if k not in ("label", "subtotal")]
                out += ["| " + " | ".join(map(name, keys)) + " |", "|" + "---|" * len(keys)]
                for row in rows:
                    if "subtotal" in row:
                        row = {keys[0]: "Subtotal", TOTALS[key]: row["subtotal"]}
                    out.append("| " + " | ".join(cell(k, row.get(k)) for k in keys) + " |")
                if total is not None:
                    label = "Jumlah" if lang == "id" else "Total"
                    out.append("| " + " | ".join(f"**{label}**" if k == keys[0] else f"**{cell(k, total)}**" if k == TOTALS[key] else ""
                                                 for k in keys) + " |")
    return "\n".join(out) + "\n"


def tegas(data):
    lang, kind = data["lang"], data["kind"]
    types = {"id": "id", "result": "enum:result", "evidence": "evidence list", "test": "ref", "severity": "enum:severity",
             "email": "email", "organisation": "text", "qty": "count", "unit_price": "money", "amount": "money sum",
             "points": "count sum", "npwp": "npwp", "present": "bool", "due": "date", "item": "text"}
    status = {"defects": "enum:defect-status", "deliverables": "enum:delivery-status", "items": "enum:item-status",
              "actions": "enum:action-status"}

    def escape(text):
        return re.sub(r"([\\`*\[\]{}|])", r"\\\1", str(text))

    def cell(value):
        if value is None:
            return ""
        if isinstance(value, bool):
            return str(value).lower()
        return ", ".join(value) if isinstance(value, list) else escape(value)

    out = ["---", "format: 1", f"profile: {kind}@1.0", f"title: {data['title']}", f"lang: {lang}"]
    for key, value in data.items():
        if key not in HEAD and not isinstance(value, (list, dict)) and key not in HEADINGS["id"]:
            out.append(f"{key.replace('_', '-')}: {value}")
    out.append("---")
    for key, value in data.items():
        if key == "other_sections":
            for section in value:
                out += ["", f"## {section['heading']}", "", escape(section["text"])]
        elif key in HEADINGS["id"]:
            title = HEADINGS[lang].get(key, key.replace("_", " ").capitalize())
            out += ["", f"## {title}" + (f" {{#{key.replace('_', '-')}}}" if lang == "id" else ""), ""]
            rows, total = parts(value)
            if isinstance(rows, str):
                out.append(escape(rows))
            elif rows and isinstance(rows[0], str):
                out += [f"- {escape(row)}" for row in rows]
            elif key == "definitions":
                out += [f"- [{row['term']}]{{term}}: {escape(row['meaning'])}." for row in rows]
                # A term that nothing uses is a warning, so use each one once.
                out += ["", ", ".join(f"[{row['term']}]{{ref}}" for row in rows)]
            else:
                data_rows = [row for row in rows if "subtotal" not in row]
                keys = list(dict.fromkeys(k for row in data_rows for k in row))
                header = []
                for k in keys:
                    kind_of = status.get(key) if k == "status" else "text" if k == "name" and key in ("signers", "attendees", "parties") else types.get(k)
                    if kind_of and any(row.get(k) is None for row in data_rows):
                        kind_of += " optional"
                    title = LABELS.get(k, k) if lang == "id" else k.replace("_", " ").capitalize()
                    spec = " ".join(filter(None, [kind_of, "#" + k.replace("_", "-") if lang == "id" else None]))
                    header.append(title + (f" {{{spec}}}" if spec else ""))
                out += ["| " + " | ".join(header) + " |", "|" + "---|" * len(keys)]

                def marked(tag, label, amount):
                    return "| " + " | ".join(f"[{label}]{{{tag}}}" if k == keys[0] else str(amount) if k == TOTALS[key] else "" for k in keys) + " |"
                for row in rows:
                    out.append(marked("subtotal", row.get("label", "Subtotal"), row["subtotal"]) if "subtotal" in row
                               else "| " + " | ".join(cell(row.get(k)) for k in keys) + " |")
                if total is not None:
                    out.append(marked("total", "Total", total))
    return "\n".join(out) + "\n"
