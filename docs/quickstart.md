# Quickstart

These commands were run on macOS from the root of this repository.

## Install

[Install](../README.md#install) the program of a release, or build it here with Rust:

```sh
cargo install --path crates/tegas-cli
```

## Take some examples

```sh
mkdir try
cp conformance/samples/sprint-shop-en.tegas try/report.tegas
cp conformance/samples/config-web-kubernetes-en.tegas try/config.tegas
cp conformance/samples/api-orders-en.tegas try/api.tegas
cp conformance/samples/contract-software-en.tegas try/contract.tegas
cd try
```

## Check

```sh
tegas check report.tegas
```

```text
report.tegas: 0 format errors. Facts, names and legal terms were not checked. 0 warnings.
```

Now make a total wrong. In `contract.tegas`, change `USD 48000` in the `[Total]{total}` row to `USD 49000`, save it as `wrong.tegas`, and check:

```text
wrong.tegas:47:44: error T1602: The rows add up to USD 48000, but the cell says USD 49000. Check the rows and the total.
wrong.tegas:47:44: error T2013: The total is not the same as `value`. Make the total and the front matter value the same.
wrong.tegas: 2 errors. 0 warnings.
```

## Export and import

```sh
tegas export pdf report.tegas -o report.pdf
tegas export docx report.tegas -o report.docx
tegas import report.docx -o draft.tegas
```

`import` lists what it guessed and dropped. Read the list.

## Styles

```sh
tegas themes
sed 's/^lang: en$/&\
theme: formal@1.0/' report.tegas > formal.tegas
tegas export pdf formal.tegas -o formal.pdf
```

`theme` in the front matter picks the style. In the editor, the Style tab writes this line for you.

## Configuration and API files

```sh
tegas export k8s config.tegas
tegas export json config.tegas --section service
tegas export openapi api.tegas
printf '%s\n' '{"id":"ord-1","status":"open","lines":[{"sku":"ABC-0001","qty":1}],"total":"IDR 1000","created":"2026-12-24T10:00:00Z"}' > response.json
tegas check response.json --against Order --schema api.tegas
```

```text
response.json: fits the record Order.
```

## Look around

```sh
tegas rules
tegas trust list
tegas help seal
```

## Next

Signing needs an app registration at a login provider, which you make yourself. Follow [Sign in the README](../README.md#sign). Signatures are previews. Then see [time stamps](timestamps.md) and [e-Meterai](e-meterai.md).
