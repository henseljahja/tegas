// Conformance cases for check and fmt, compared with the `tegas` command.
// Set TEGAS_BIN to the command if it is not at target/debug/tegas.
"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { spawnSync } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const tegas = require("..");

const root = path.resolve(__dirname, "../../..");
const conformance = path.join(root, "conformance");
const bin = process.env.TEGAS_BIN || path.join(root, "target/debug/tegas");
const read = (...parts) => fs.readFileSync(path.join(...parts));
const json = (...parts) => JSON.parse(read(...parts).toString("utf8"));

const profileDir = path.join(conformance, "profiles");
const profiles = Object.fromEntries(
  fs.readdirSync(profileDir).map((f) => [f.replace(/\.json$/, ""), read(profileDir, f)]),
);
const folders = (dir) =>
  fs
    .readdirSync(dir, { withFileTypes: true })
    .filter((e) => e.isDirectory())
    .map((e) => path.join(dir, e.name));
const cases = folders(path.join(conformance, "cases")).flatMap(folders).sort();

// This case hands the checker a list with a file that the document does not
// name, `A.png` beside `a.png`. Neither the command nor this library passes such
// a file on, so here it is compared with the command alone. The tests of
// tegas-core hold the checker to its expected result.
const checkerList = "T1704-bad-case";

function command(args, input) {
  const done = spawnSync(bin, args, { input, maxBuffer: 1 << 28 });
  assert.ifError(done.error);
  return { code: done.status, out: done.stdout };
}

const plain = (list) =>
  list.map(({ code, severity, line, column, fix }) => ({ code, severity, line, column, fix }));

test("check: conformance cases, as the command", () => {
  assert.ok(cases.length > 100);
  for (const dir of cases) {
    const about = json(dir, "case.json");
    const names = about.attachments || [];
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), "tegas-"));
    try {
      for (const name of names) {
        fs.mkdirSync(path.dirname(path.join(folder, name)), { recursive: true });
        fs.writeFileSync(path.join(folder, name), "");
      }
      const args = ["check", "--format", "json", "--attachments", folder];
      args.push("--profile-dir", profileDir);
      let baseline;
      if (fs.existsSync(path.join(dir, "baseline.tegas"))) {
        baseline = read(dir, "baseline.tegas");
        args.push("--baseline", path.join(dir, "baseline.tegas"));
      }
      const theirs = command([...args, path.join(dir, "input.tegas")]);
      const report = JSON.parse(theirs.out);
      const ours = tegas.check(read(dir, "input.tegas"), {
        attachments: Object.fromEntries(names.map((n) => [n, ""])),
        baseline,
        profiles,
      });
      assert.equal(ours["exit-code"], theirs.code, dir);
      const { file, ...rest } = report.files[0];
      for (const key of Object.keys(rest)) assert.deepEqual(ours[key], rest[key], `${dir} ${key}`);
      assert.equal(ours.note, report.note ?? null, dir);
      if (path.basename(dir) !== checkerList) {
        assert.deepEqual(plain(ours.diagnostics), plain(json(dir, "diagnostics.json")), dir);
      }
    } finally {
      fs.rmSync(folder, { recursive: true, force: true });
    }
  }
});

test("fmt: conformance cases, as the command", () => {
  for (const dir of cases) {
    const source = read(dir, "input.tegas");
    const ours = tegas.fmt(source);
    const theirs = command(["fmt", "-"], source);
    assert.equal(ours["exit-code"], theirs.code, dir);
    assert.deepEqual(Buffer.from(ours.text ?? ""), theirs.out, dir);
    const report = JSON.parse(command(["fmt", "--check", "--format", "json", "-"], source).out);
    for (const key of ["changed", "refused", "diagnostics"]) {
      assert.deepEqual(ours[key], report.files[0][key], `${dir} ${key}`);
    }
    const expected = json(dir, "case.json").format;
    if (expected === "refused") assert.equal(ours.text, null, dir);
    else {
      const wanted = expected === "changed" ? read(dir, "formatted.tegas") : source;
      assert.deepEqual(Buffer.from(ours.text), wanted, dir);
    }
  }
});

test("tree, export, import and verify, as the command", () => {
  const sample = path.join(conformance, "samples/config-aplikasi-id.tegas");
  const source = read(sample);
  assert.deepEqual(tegas.tree(source).tree, JSON.parse(command(["tree", sample]).out));

  // The sample holds secret references, which yaml cannot say.
  assert.equal(command(["export", "yaml", sample]).code, 2);
  assert.throws(() => tegas.export(source, "yaml"), tegas.TegasError);
  const plainText =
    "---\nformat: 1\nprofile: config@1.0\ntitle: A\n---\n\n## App {data}\n\n" +
    "| Key | Type | Value |\n|---|---|---|\n| on | text | no |\n";
  const yaml = command(["export", "yaml", "-"], plainText);
  assert.equal(yaml.code, 0);
  assert.deepEqual(tegas.export(plainText, "yaml").output, yaml.out);

  const folder = fs.mkdtempSync(path.join(os.tmpdir(), "tegas-"));
  try {
    for (const to of ["pdf", "docx"]) {
      const out = path.join(folder, `out.${to}`);
      assert.equal(command(["export", to, sample, "-o", out]).code, 0);
      assert.deepEqual(tegas.export(source, to).output, read(out), to);
    }
    const given = path.join(folder, "out.docx");
    const draft = path.join(folder, "draft.tegas");
    assert.equal(command(["import", given, "-o", draft]).code, 0);
    assert.deepEqual(tegas.importFile("out.docx", read(given)).draft, read(draft));
  } finally {
    fs.rmSync(folder, { recursive: true, force: true });
  }
});

test("verify: every sealed case, as the command", () => {
  const seal = path.join(conformance, "seal");
  const all = folders(path.join(seal, "cases")).sort();
  assert.ok(all.length > 80);
  const home = fs.mkdtempSync(path.join(os.tmpdir(), "tegas-"));
  let withFinal = 0;
  try {
    for (const dir of all) {
      const about = json(dir, "case.json");
      const at = (file) => path.join(seal, file);
      const args = ["verify", "--format", "json", "--home", home];
      args.push("--trusted", at(about.trusted), "--keys", at(about.keys));
      const options = { trusted: read(at(about.trusted)), keys: read(at(about.keys)) };
      if (about.final) {
        withFinal += 1;
        options.finalPdf = read(at(about.final));
        args.push(at(about.final));
      }
      args.push(at(about.sealed));
      options.newer = {};
      for (const file of about.others) {
        args.push("--newer", at(file));
        options.newer[at(file)] = read(at(file));
      }
      options.roots = {};
      for (const [kind, files] of Object.entries(about.roots)) {
        const flag = kind === "e-meterai" ? "--root-emeterai" : `--root-${kind}`;
        for (const file of files) args.push(flag, at(file));
        options.roots[kind] = files.map((file) => read(at(file)));
      }
      if (about["expect-author"]) {
        args.push("--expect-author", (options.expectAuthor = about["expect-author"]));
      }
      if (about["require-profile"]) {
        args.push("--require-profile", (options.requireProfile = about["require-profile"]));
      }
      const theirs = command(args);
      const ours = tegas.verify(read(at(about.sealed)), options);
      assert.equal(ours["exit-code"], theirs.code, dir);
      assert.deepEqual(ours, JSON.parse(theirs.out), dir);
    }
  } finally {
    fs.rmSync(home, { recursive: true, force: true });
  }
  assert.ok(withFinal > 10);
});

test("checkAgainst a wrong schema gives both lists", () => {
  const ours = tegas.checkAgainst("nope", "x", "a.json", "{}");
  assert.deepEqual(ours.diagnostics, []);
  assert.ok(ours["schema-diagnostics"].length > 0);
});

test("a call that cannot run throws", () => {
  assert.throws(() => tegas.export("", "exe"), tegas.TegasError);
});
