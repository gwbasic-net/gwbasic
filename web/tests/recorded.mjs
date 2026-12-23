// The finished module in Node, compared with what GW-BASIC 3.23 showed and wrote: tests/screens,
// tests/graphics and tests/programs.   node web/tests/recorded.mjs
import assert from 'node:assert';
import { readdirSync, readFileSync, existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { Engine, pcKey, dosName, CHAR, SCAN, BREAK } from '../page/engine.js';

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');
const wasm = await WebAssembly.compile(readFileSync(join(root, 'target/web/gwbasic.wasm')));
const list = (dir, ext) => readdirSync(join(root, 'tests', dir)).filter((f) => f.endsWith(ext)).sort()
  .map((f) => join(root, 'tests', dir, f.slice(0, -ext.length)));
const latin = (p) => readFileSync(p, 'latin1');

/** Types keys, one whenever BASIC waits, and collects the files. The format is that of gwkeys. */
async function play(keys, files = {}) {
  const disk = new Map(), copies = [];
  let at = 0, over;
  const ended = new Promise((r) => (over = r));
  const engine = await Engine.start(wasm, {
    now: () => performance.now(),
    today: () => Date.UTC(2026, 11, 23, 7, 2, 58) + 500,
    local: () => [2026, 12, 23, 7, 2, 58],
    epoch: () => 0,
    store: (name, data, kind) => (kind === 0 ? disk.set(name, data) : disk.delete(name)),
    silence() {},
    failed: (t) => over(t),
    async sleep(ms) {
      if (ms < 1) return new Promise((r) => setImmediate(r));
      if (ms < 100) return new Promise((r) => setTimeout(r, ms));
      while (keys[at] === 0 && keys[at + 1] === 0xff) {
        copies.push(engine.cells());
        at += 2;
      }
      if (at >= keys.length) return over(), new Promise(() => {});
      if (keys[at] === 0) {
        engine.key(keys[at + 1] === 0 ? [BREAK, 0] : [SCAN, keys[at + 1]]);
        at += 2;
      } else {
        const c = keys[at++];
        // The page has characters, not bytes. The tests have none above 127 to type.
        assert(c < 128);
        engine.key(c === 3 ? [BREAK, 0] : [CHAR, c === 10 ? 13 : c]);
      }
    },
  });
  for (const [name, data] of Object.entries(files)) assert(engine.put(name, data, 0));
  engine.run().then(() => over(), (e) => over(String(e.stack)));
  const error = await ended;
  if (error) throw new Error(error);
  engine.x.save();
  return { disk, copies, engine };
}

// As in crates/gw-core/tests/screens.rs
function screens(copies) {
  let out = '';
  for (const c of copies) {
    const width = c[0];
    out += `screen ${width} cursor ${c[2] + 1},${c[1] + 1}\n`;
    for (let r = 0; r < 25; r++) {
      const colors = [];
      let chars = '';
      for (let i = 0; i < width; i++) {
        const [ch, attr] = c.subarray(3 + (r * width + i) * 2);
        if (colors.at(-1)?.[1] === attr) colors.at(-1)[0]++;
        else colors.push([1, attr]);
        chars += ch === 0 ? ' ' : ch === 92 ? '\\5c' : ch >= 32 && ch < 127 ? String.fromCharCode(ch)
          : '\\' + ch.toString(16).padStart(2, '0');
      }
      chars = chars.replace(/ +$/, '');
      if (!chars && colors.length === 1 && colors[0][1] === 7) continue;
      const list = colors.map(([n, a]) => `${n}*${a.toString(16).padStart(2, '0')}`).join(' ');
      out += `${String(r + 1).padStart(2)} ${list} |${chars}\n`;
    }
  }
  return out;
}

const crcTable = Array.from({ length: 256 }, (_, n) => {
  for (let i = 0; i < 8; i++) n = (n >>> 1) ^ (n & 1 ? 0xedb88320 : 0);
  return n;
});
const crc = (b) => (~b.reduce((c, x) => (c >>> 8) ^ crcTable[(c ^ x) & 255], -1) >>> 0).toString(16).padStart(8, '0');

let failed = 0, passed = 0;
const compare = (name, got, want) => {
  if (got === want) return void passed++;
  failed++;
  const [g, w] = [got.split('\n'), want.split('\n')];
  const n = w.findIndex((l, i) => l !== g[i]);
  console.log(`${name}:${n + 1}\n  3.23 ${JSON.stringify(w[n])}\n  web  ${JSON.stringify(g[n])}`);
};
const text = (disk) => Buffer.from(disk.get('\\R.TXT') ?? '').toString('latin1').replace(/\r/g, '').replace(/\x1a+$/, '');

for (const p of list('screens', '.keys')) {
  const { copies } = await play(readFileSync(p + '.keys'));
  compare(p, screens(copies), latin(p + '.out'));
}
for (const p of list('programs', '.bas')) {
  const answers = existsSync(p + '.keys') ? latin(p + '.keys') : '';
  const { disk } = await play(Buffer.from('RUN"P.BAS"\n' + answers, 'latin1'), { '\\P.BAS': readFileSync(p + '.bas') });
  compare(p, text(disk), latin(p + '.out'));
}
for (const p of list('graphics', '.bas')) {
  const { disk } = await play(Buffer.from('RUN"P.BAS"\n'), { '\\P.BAS': readFileSync(p + '.bas') });
  let got = text(disk).replace(/\n*$/, '\n');
  for (let n = 0; disk.has(`\\P${n}.BAS`); n++) got += `P${n} ${crc(disk.get(`\\P${n}.BAS`).slice(7, -1))}\n`;
  compare(p, got.trim(), latin(p + '.out').replace(/\r/g, '').trim());
}

// Deep formulas and a stack for them, which the browser's own stack has to hold.
{
  const deep = '('.repeat(100);
  const { engine } = await play(Buffer.from(
    `CLEAR ,,30000\n10 DEF FNA(X)=X+1\n20 PRINT ${deep}7${')'.repeat(100)}\n30 PRINT ${'FNA('.repeat(40)}1${')'.repeat(40)}\nCLS\nRUN\n`));
  compare('deep', engine.text().split('\n').filter((l) => /^ \d+$/.test(l)).join('\n'), ' 7\n 41');
}

const e = (key, code, m = '') => ({ key, code, ctrlKey: m.includes('c'), altKey: m.includes('a'), shiftKey: m.includes('s'), metaKey: m.includes('m') });
const keys = [
  [e('a', 'KeyA'), [CHAR, 97]], [e('F10', 'F10'), [SCAN, 68]], [e('F2', 'F2', 's'), [SCAN, 85]],
  [e('c', 'KeyC', 'c'), [BREAK, 0]], [e('e', 'KeyE', 'c'), [CHAR, 5]], [e('v', 'KeyV', 'c'), null],
  [e('c', 'KeyC', 'm'), null], [e('π', 'KeyP', 'a'), [SCAN, 25]], [e('µ', 'KeyM', 'a'), [SCAN, 50]],
  [e('º', 'Digit0', 'a'), [SCAN, 129]], [e('[', 'Digit5', 'a'), [CHAR, 91]], [e('@', 'KeyQ', 'ca'), [CHAR, 64]],
  [e('ArrowLeft', 'ArrowLeft', 'c'), [SCAN, 115]], [e('Shift', 'ShiftLeft', 's'), null], [e('Dead', 'KeyE', 'a'), [SCAN, 18]],
  [e('é', 'KeyE'), [CHAR, 233]], [e('Tab', 'Tab', 's'), null],
];
for (const [event, want] of keys) compare(`key ${event.key}`, JSON.stringify(pcKey(event)), JSON.stringify(want));
for (const [a, b] of [['my long program.bas', 'MYLONGPR.BAS'], ['a.b.txt', 'AB.TXT'], ['.x', 'X'], ['ü.bas', 'FILE.BAS']]) compare(a, dosName(a), b);

console.log(`${passed} as they should be, ${failed} not`);
process.exit(failed ? 1 : 0);
