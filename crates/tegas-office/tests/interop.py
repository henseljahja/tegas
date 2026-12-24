"""Opens every output with python-docx and openpyxl. Run by interop.sh."""

import pathlib
import sys

import docx
import openpyxl

out = pathlib.Path(sys.argv[1])
for path in sorted(out.glob("*.docx")):
    document = docx.Document(path)
    assert document.paragraphs[0].style.name == "Title", path
    assert document.core_properties.title, path
    assert document.sections[0].header.paragraphs[0].text, path
for path in sorted(out.glob("*.xlsx")):
    book = openpyxl.load_workbook(path)
    cached = openpyxl.load_workbook(path, data_only=True)
    for sheet in book:
        for row in sheet.iter_rows():
            for cell in row:
                if cell.data_type == "f":
                    assert cell.value.startswith("=SUBTOTAL(9,"), (path, cell.value)
                    assert cached[sheet.title][cell.coordinate].value is not None

path = out / "office-features.docx"
document = docx.Document(path)
styles = [p.style.name for p in document.paragraphs]
for name in ("Heading 1", "List Paragraph", "Tegas Code", "List Continue"):
    assert name in styles, (name, styles)
assert len(document.tables) == 3
assert len(document.inline_shapes) == 1
assert "lang" in document.part.styles.element.xml and 'w:val="en"' in document.part.styles.element.xml
assert "tblHeader" in document.tables[1].rows[0]._tr.xml
assert "Office output check" in document.sections[0].footer.paragraphs[0].text

book = openpyxl.load_workbook(out / "office-features.xlsx")
assert book.sheetnames == ["Decision", "Consequences"], book.sheetnames
sheet = book["Decision"]
assert sheet["A2"].value == "=SUM(A1:A9)" and sheet["A2"].data_type == "s"
assert sheet["B2"].value == "007" and sheet["B3"].value == "12345678901234567"
assert sheet["C2"].value == 1 and sheet["D2"].value == 1000000
assert '"Rp "' in sheet["D2"].number_format, sheet["D2"].number_format
assert sheet["E2"].value == 0.025 and sheet["E2"].number_format.endswith("%")
assert sheet["G2"].is_date and sheet["G2"].value.isoformat().startswith("2026-12-24")
assert sheet["G3"].value == "1899-12-31"
assert sheet["H2"].value.isoformat() == "09:30:00"
assert sheet["I2"].value is True
assert sheet["J4"].value == "=SUBTOTAL(9,J2:J3)", sheet["J4"].value
assert sheet["J6"].value == "=SUBTOTAL(9,J2:J5)"
values = openpyxl.load_workbook(out / "office-features.xlsx", data_only=True)["Decision"]
assert values["J4"].value == 1500000 and values["J6"].value == 1750000
print("python-docx and openpyxl: all files read")
