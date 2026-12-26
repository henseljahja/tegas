# Tegas for Python

The `tegas` command's engine as a Python module: `check`, `check_against`,
`fmt`, `tree`, `export`, `import_file` and `verify`. Signing is not here.
**Signatures are previews. Do not use them for real sign-offs.**

Python 3.9 or newer. Each
[release](https://github.com/straventa/tegas/releases) holds one wheel for Linux
(x86_64 and arm64), macOS (arm64 and x86_64) and Windows (x86_64); install the
one for your system with `pip install ./FILE.whl`. From PyPI, once it is
published there: `pip install tegas`. To build it from the repository, in a
virtual environment:

```sh
pip install maturin
cd bindings/python
maturin develop --release
```

```python
import tegas

answer = tegas.check(open("report.tegas", "rb").read())
for d in answer["diagnostics"]:
    print(d["line"], d["code"], d["message"])

pdf = tegas.export(open("report.tegas", "rb").read(), "pdf")["output"]
```

`help(tegas)` lists the arguments. The requests behind the functions are in
[`tegas-api`](https://github.com/straventa/tegas/blob/main/crates/tegas-api/README.md). The library reads no files of
its own: give attachments, profiles, trusted lists and keys as arguments.

Test (from the repository root, after `cargo build -p tegas-cli`):

```sh
python -m unittest discover -s bindings/python/tests
```
