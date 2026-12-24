import { readFileSync, existsSync, statSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { gzipSync, brotliCompressSync, constants } from 'node:zlib';
const out = process.argv[2];
const read = p => existsSync(p) && statSync(p).size ? readFileSync(p) : null;
const sha = b => b ? createHash('sha256').update(b).digest('hex').slice(0, 16) : '-';
const cases = readFileSync(`${out}/cases.txt`, 'utf8').trim().split('\n');
console.log('case | bytes | sha256 (native) | again | small | wasip1 | unknown');
cases.forEach((c, i) => {
  const a = read(`${out}/native1/${i}.pdf`);
  if (!a) return console.log(`${c} | ${readFileSync(`${out}/native1/${i}.err`, 'utf8').trim()}`);
  const same = d => { const b = read(`${out}/${d}/${i}.pdf`); return !b ? 'none' : b.equals(a) ? 'same' : `DIFF(${b.length})`; };
  console.log(`${c} | ${a.length} | ${sha(a)} | ${same('native2')} | ${same('native-small')} | ${same('wasip1')} | ${same('unknown')}`);
});
console.log('\nfile | raw | gzip -9 | brotli 11');
for (const f of ['release/pdf-spike', 'small/pdf-spike', 'wasm32-wasip1/release/pdf-spike.wasm',
  'wasm32-wasip1/small/pdf-spike.wasm', 'wasm32-unknown-unknown/release/pdf_spike.wasm']) {
  const b = readFileSync(`target/${f}`);
  const br = brotliCompressSync(b, { params: { [constants.BROTLI_PARAM_SIZE_HINT]: b.length } });
  console.log(`${f} | ${b.length} | ${gzipSync(b, { level: 9 }).length} | ${br.length}`);
}
