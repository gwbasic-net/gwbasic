// Builds web/dist/gwbasic.html: one file with everything in it, which needs no server.
//   node web/build.mjs
// Needs Rust with the wasm32-unknown-unknown target, and Binaryen's wasm-opt: the one in
// $WASM_OPT, or npx fetches it.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const web = dirname(fileURLToPath(import.meta.url));
const root = dirname(web);
const run = (cmd, args, env = {}) =>
  execFileSync(cmd, args, { cwd: root, stdio: 'inherit', env: { ...process.env, ...env } });

const target = 'wasm32-unknown-unknown';
const folder = join(root, 'target/web');
// Formulas recurse, and Rust's own stack is only a megabyte. No paths of this computer in the file.
const home = process.env.CARGO_HOME ?? join(process.env.HOME ?? '', '.cargo');
const flags = `-C link-arg=-zstack-size=16777216 --remap-path-prefix=${root}=. --remap-path-prefix=${home}=cargo`;
run('cargo', ['build', '--release', '-p', 'gwbasic-web', '--target', target, '--target-dir', folder],
  { RUSTFLAGS: flags });
const wasm = join(folder, 'gwbasic.wasm');
const opt = process.env.WASM_OPT ? [process.env.WASM_OPT] : ['npx', '-y', '-p', 'binaryen@134.0.0', 'wasm-opt'];
run(opt[0], [...opt.slice(1), join(folder, target, 'release/gwbasic_web.wasm'), '-o', wasm, '-O3',
  '--enable-bulk-memory', '--enable-bulk-memory-opt', '--enable-sign-ext', '--enable-mutable-globals',
  '--enable-nontrapping-float-to-int', '--enable-reference-types', '--enable-multivalue', '--strip-debug', '--strip-producers',
  '--asyncify', '--pass-arg=asyncify-imports@page.sleep', '-O3']);

const read = (name) => readFileSync(join(web, 'page', name), 'utf8');
const samples = Object.fromEntries(
  readdirSync(join(web, 'programs')).sort()
    .map((f) => [f.toUpperCase(), readFileSync(join(web, 'programs', f), 'latin1').replace(/\r?\n/g, '\r\n')]));
// Text inside a script element must not end it.
const safe = (s) => s.replace(/<\/(script)/gi, '<\\/$1').replace(/<!--/g, '<\\!--');
const parts = {
  STYLE: read('page.css'),
  LICENSES: readFileSync(join(root, 'NOTICE'), 'utf8') + '\n' + readFileSync(join(root, 'licenses/OFL-1.1.txt'), 'utf8'),
  WASM: readFileSync(wasm).toString('base64'),
  SAMPLES: safe(JSON.stringify(samples)),
  SCRIPT: safe(read('engine.js') + read('web.js') + read('page.js').replace(/^import .*\n/gm, '')),
};
parts.LICENSES = parts.LICENSES.replace(/&/g, '&amp;').replace(/</g, '&lt;');
const page = read('index.html').replace(/\{\{(\w+)\}\}/g, (_, name) => parts[name]);
mkdirSync(join(web, 'dist'), { recursive: true });
writeFileSync(join(web, 'dist/gwbasic.html'), page);
console.log(`web/dist/gwbasic.html: ${Math.round(page.length / 1024)} KB`);
