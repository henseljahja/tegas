# From an invoice to PDF, Excel and Word

You check a sample invoice, break a total, fix it, and make a PDF, a styled PDF, an Excel file and a Word file. Then you read the Word file back. It takes 10 minutes.

This is a commercial invoice. It is not a tax invoice. All names are made up.

Install Tegas first: see [Install](../../README.md#install).

## 1. Take the sample

If you have a clone of Tegas, run this in its folder:

```sh
mkdir my-invoice
cp conformance/samples/invoice-network-en.tegas my-invoice/invoice.tegas
cd my-invoice
tegas check invoice.tegas
```

```text
invoice.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
```

With a downloaded program and no clone, do this instead. The check gives the same line:

```sh skip
mkdir my-invoice
cd my-invoice
curl -fsSLo invoice.tegas https://raw.githubusercontent.com/straventa/tegas/main/conformance/samples/invoice-network-en.tegas
tegas check invoice.tegas
```

## 2. Make a total wrong

This copy says `USD 3794.91` in the `[Total]{total}` row, in place of `USD 3704.91`. You can also change it in a text editor.

```sh
sed '/\[Total\]/s/USD 3704.91/USD 3794.91/' invoice.tegas > wrong.tegas
tegas check wrong.tegas
```

```text
wrong.tegas:62:166: error T1602: The rows add up to USD 3704.91, but the cell says USD 3794.91. Check the rows and the total.
wrong.tegas:62:166: error T2013: The total is not the same as `total`. Make the total and the front matter value the same.
wrong.tegas: 2 errors. 0 warnings.
```

`62:166` is the line and the column. A file with an error gives no PDF:

```sh
tegas export pdf wrong.tegas -o wrong.pdf
```

```text
wrong.tegas:62:166: error T1602: The rows add up to USD 3704.91, but the cell says USD 3794.91. Check the rows and the total.
wrong.tegas:62:166: error T2013: The total is not the same as `total`. Make the total and the front matter value the same.
```

## 3. Fix it

Put the right total back:

```sh
sed '/\[Total\]/s/USD 3794.91/USD 3704.91/' wrong.tegas > fixed.tegas
tegas check fixed.tegas
```

```text
fixed.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
```

## 4. Make the PDF

```sh
tegas export pdf fixed.tegas -o invoice.pdf
```

No output means that it worked. Open `invoice.pdf`.

## 5. Choose a style

A line `theme: formal@1.0` in the front matter changes the look. The words stay the same. `tegas themes` lists the styles.

```sh
sed 's/^lang: en$/&\
theme: formal@1.0/' fixed.tegas > formal.tegas
tegas export pdf formal.tegas -o formal.pdf
```

Compare `formal.pdf` with `invoice.pdf`.

## 6. Make the Excel file

An Excel file holds tables, not running text. Ask for the tables only:

```sh
tegas export xlsx fixed.tegas --tables-only -o invoice.xlsx
```

## 7. Make the Word file

```sh
tegas export docx fixed.tegas --embed-source -o invoice.docx
```

`--embed-source` puts the whole source inside the Word file. Whoever gets the file also gets the source.

## 8. Import the Word file back

```sh
tegas import invoice.docx --use-source -o back.tegas
cmp back.tegas fixed.tegas && echo "Same as the source."
```

```text
guess: table 2, column Qty: count (95% sure, used). Every cell fits this type
guess: table 2, column Unit price: money (95% sure, used). Every cell fits this type
guess: table 2, column Amount: money (95% sure, used). Every cell fits this type
changed or dropped: The fields under the title became a table. Move them to the front matter
changed or dropped: Bold or italic was left out
changed or dropped: Text of a footer was left out: Commercial invoice for network installation |  / 
changed or dropped: Text of a header was left out: Commercial invoice for network installation
The file holds a source that shows the same content. --use-source writes it.
not compared: Heading ids, tags and column types are not shown in the file
not compared: Colours, sizes, fonts and number styles of lists were not compared, except text made invisible by hiding, colour or size
This is a draft made from another file. Check it before you use it, and run `tegas check`.
Same as the source.
```

`--use-source` works only when the embedded source shows the same content as the Word file. Read the `not compared` lines.

Without `--use-source`, or for a Word file from somewhere else, `import` guesses a draft from what the page shows. It does not restore the profile or the front matter. You must fix such a draft by hand before it passes `tegas check`.

## Next

[Check, export, import](../../README.md#check-and-export) lists the other outputs.
