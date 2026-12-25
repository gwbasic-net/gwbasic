// The finished page in a real browser, opened as a file.   node web/tests/browser.mjs [chromium|firefox|webkit]
// Needs playwright-core and its browsers: PLAYWRIGHT=/path/to/node_modules/playwright-core/index.js
// With URL it opens that instead of the file. With PICTURES=folder it leaves screenshots there. With WAV=file it compares tune.bas's sound with
// what `cargo run --example tones web/tests/tune.bas file` wrote.
import assert from 'node:assert';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { crc32, deflateRawSync } from 'node:zlib';

const { default: browsers } = await import(pathToFileURL(process.env.PLAYWRIGHT ?? 'playwright-core'));
const here = dirname(fileURLToPath(import.meta.url));
const kind = process.argv[2] ?? 'chromium';
const browser = await browsers[kind].launch({ executablePath: process.env[kind.toUpperCase()] });
const context = await browser.newContext({ viewport: { width: 1200, height: 900 } });
// Records what goes to the speaker.
await context.addInitScript(() => {
  Object.defineProperty(navigator, 'clipboard', { value: { writeText: async (t) => (window.copied = t) } });
  window.heard = [];
  const connect = AudioNode.prototype.connect;
  AudioNode.prototype.connect = function (to, ...rest) {
    if (to instanceof AudioDestinationNode && !this.tapped) {
      const tap = this.context.createScriptProcessor(4096, 1, 1);
      tap.tapped = true;
      tap.onaudioprocess = (e) => window.heard.push(e.inputBuffer.getChannelData(0).slice());
      connect.call(this, tap);
      connect.call(tap, to);
    }
    return connect.call(this, to, ...rest);
  };
});
const page = await context.newPage();
const problems = [];
page.on('pageerror', (e) => problems.push(String(e)));
page.on('console', (m) => m.type() === 'error' && problems.push(m.text()));
const requests = [];
page.on('request', (r) => requests.push(r.url()));
const url = process.env.URL ?? pathToFileURL(join(here, '../dist/gwbasic.html')).href;
await page.goto(url);

const picture = (name) => process.env.PICTURES && page.screenshot({ path: join(process.env.PICTURES, `${kind}-${name}.png`) });
/** The screen's text, as the button copies it */
const text = () => page.evaluate(() => {
  window.copied = '';
  document.getElementById('copy').click();
  return window.copied;
});
async function until(what, ms = 15000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    last = await text();
    if (what.test(last)) return last;
    await page.waitForTimeout(30);
  }
  throw new Error(`never ${what}:\n${last}`);
}
const line = async (s) => {
  await page.keyboard.type(s);
  await page.keyboard.press('Enter');
};

await until(/Ok/);
await page.waitForTimeout(200);
await picture('start');

// Typing, editing a line on the screen, and characters that are not ASCII
await line('10 PRINT "HELLO"');
await page.keyboard.press('ArrowUp');
for (let i = 0; i < 10; i++) await page.keyboard.press('ArrowRight');
await line('JELLO é');
await line('cls');
await line('list');
await until(/10 PRINT "JELLO é/);

// Speed, and the page goes on meanwhile
await line('new');
await line('10 T=TIMER:FOR I=1 TO 300000:A=A+I*2:NEXT:PRINT "LOOP";TIMER-T');
await line('20 T=TIMER:FOR I=1 TO 100000:A$=INKEY$:NEXT:PRINT "INKEY$";TIMER-T');
await line('cls:run');
const speed = await until(/INKEY\$ .*\d/, 60000);
console.log(kind, speed.match(/(LOOP|INKEY\$) .*/g).join(', '));
await line('new');
await line('10 GOTO 10');
await line('run');
const frames = await page.evaluate(() => new Promise((done) => {
  let n = 0;
  const count = () => { n++; requestAnimationFrame(count); };
  count();
  setTimeout(() => done(n), 1000);
}));
console.log(kind, frames, 'frames in a second of GOTO 10');
assert(frames > 20);
await page.keyboard.press('Control+c');
await until(/Break in 10/);

// Files stay, and come back
await line('new');
await line('10 A$=INKEY$:PRINT "x";:GOTO 10');
await line('save "loop');
await line('open "data.txt" for output as 1:print #1,"kept":close');
await line('mkdir "sub"');
await page.waitForTimeout(300);
await page.reload();
await until(/Ok/);
await line('cls:files');
const files = await until(/LOOP/);
assert(/DATA {4}\.TXT/.test(files) && /SUB +<DIR>/.test(files), files);

// The Files panel, also while a program runs that eats keys
await page.click('#show-files');
await page.click('[aria-label="Run LOOP.BAS"]');
await until(/xxxxxxxxxx/);
await picture('files');
await page.setInputFiles('#pick', [
  { name: 'my long name.bas', mimeType: 'text/plain', buffer: Buffer.from('10 PRINT "ADDED";6*7\n') },
  { name: 'my long names.bas', mimeType: 'text/plain', buffer: Buffer.from('10 PRINT "OTHER"\n') },
]);
await page.waitForSelector('text=MYLONG~1.BAS');
await page.click('[aria-label="Run MYLONGNA.BAS"]');
await until(/ADDED 42/);
await line('cls:kill "loop.bas');
await page.waitForSelector('[aria-label="Run LOOP.BAS"]', { state: 'detached' });
const [download] = await Promise.all([page.waitForEvent('download'), page.click('[aria-label="Download DATA.TXT"]')]);
assert.equal(readFileSync(await download.path(), 'latin1'), 'kept\r\n\x1a');
await page.click('[aria-label="Delete DATA.TXT"]');
await page.click('[aria-label="Delete DATA.TXT"]');
await page.waitForSelector('text=DATA.TXT', { state: 'detached' });

// ZIP files and programs from the web. The web is played here.
const zip = (files) => {
  const [parts, list] = [[], []];
  let at = 0;
  for (const [name, text, method = 8] of files) {
    const [n, full] = [Buffer.from(name), Buffer.from(text)];
    const body = method === 8 ? deflateRawSync(full) : full;
    const h = Buffer.alloc(30), c = Buffer.alloc(46);
    h.writeUInt32LE(0x04034b50); h.writeUInt16LE(method, 8); h.writeUInt32LE(crc32(full), 14); h.writeUInt32LE(body.length, 18); h.writeUInt32LE(full.length, 22); h.writeUInt16LE(n.length, 26);
    c.writeUInt32LE(0x02014b50); h.copy(c, 6, 4, 28); c.writeUInt32LE(at, 42);
    parts.push(h, n, body); list.push(c, n); at += 30 + n.length + body.length;
  }
  const e = Buffer.alloc(22), dir = Buffer.concat(list);
  e.writeUInt32LE(0x06054b50); e.writeUInt16LE(files.length, 8); e.writeUInt16LE(files.length, 10); e.writeUInt32LE(dir.length, 12); e.writeUInt32LE(at, 16);
  return Buffer.concat([...parts, dir, e]);
};
const packed = zip([['games/', '', 0], ['games/ONE.BAS', '10 OPEN "ART\\ONE.DAT" FOR INPUT AS 1:INPUT #1,A$:PRINT "ASSET ";A$:CLOSE\r\n'], ['games/MYLONGNA.BAS', '10 PRINT "ZIPPED"\r\n', 0], ['games/art/one.dat', 'found\r\n'], ['RUN.EXE', 'MZ'], ['OLD.BAS', 'x', 6]]);
const web = {
  '/me/x/main/a%20game.bas': ['10 PRINT "FROM THE WEB"\n20 PRINT 6*7\n'], '/me/x/main/all.zip': [packed],
  '/me/x/main/page.bas': ['<!DOCTYPE html><p>no'], '/me/x/main/bad.zip': [packed.subarray(0, 90)], '/me/123/raw': ['10 PRINT "GIST"\n'],
};
await context.route(/^https:/, (r) => {
  const u = new URL(r.request().url());
  if (u.hostname === 'closed.example') return r.abort();
  const [body] = web[u.pathname] ?? [];
  return r.fulfill(body ? { body, headers: { 'access-control-allow-origin': '*' } } : { status: 404, headers: { 'access-control-allow-origin': '*' } });
});
const fromWeb = async (address) => {
  await page.click('#open-web');
  await page.fill('#web input', address);
  await page.click('#web button >> nth=0');
};
const refused = async (address, what) => {
  await fromWeb(address);
  await page.waitForFunction((w) => new RegExp(w).test(document.querySelector('#web [role=alert]').textContent), what);
  await page.click('#web button >> nth=1');
};
await line('cls');
await fromWeb('github.com/me/x/blob/main/a%20game.bas');
const listed = await until(/20 PRINT 6\*7\s+Ok/);
assert(!/^ 42/m.test(listed), 'it must not run by itself');
await line('run');
await until(/FROM THE WEB\s+42/);
await line('cls');
await fromWeb('https://gist.github.com/me/123');
await until(/10 PRINT "GIST"\s+Ok/);
await fromWeb('https://raw.githubusercontent.com/me/x/main/all.zip');
await page.waitForSelector('text=ALL\\ART\\ONE.DAT');
await page.waitForSelector('#web', { state: 'hidden' });
assert.match(await page.textContent('#status'), /1 could not be unpacked/);
assert.equal(await page.locator('#files b', { hasText: /RUN\.EXE|OLD\.BAS/ }).count(), 0);
// The file that was there is still the old one.
await line('cls:run "mylongna');
await until(/ADDED 42/);
await page.click('[aria-label="Run ALL\\\\MYLONGNA.BAS"]');
await until(/ZIPPED/);
await page.click('[aria-label="Run ALL\\\\ONE.BAS"]');
await until(/ASSET found/);
// The same again is not another folder, and after a change it is.
await fromWeb('https://raw.githubusercontent.com/me/x/main/all.zip');
await page.waitForSelector('#web', { state: 'hidden' });
assert.equal(await page.locator('#files b', { hasText: '~' }).count(), 1);
await line('cls:chdir "\\all":open "one.bas" for output as 1:print #1,"10 REM MINE":close');
await until(/^\s*Ok/);
await fromWeb('https://raw.githubusercontent.com/me/x/main/all.zip');
await page.waitForSelector('text=ALL~1\\ONE.BAS');
await page.waitForSelector('#web', { state: 'hidden' });
await line('cls:load "one');
await line('list');
await until(/10 REM MINE/);
await line('chdir "\\"');
await page.setInputFiles('#pick', [{ name: 'mine.zip', mimeType: 'application/zip', buffer: zip([['TWO.BAS', '10 PRINT "SECOND"\r\n']]) }]);
await page.click('[aria-label="Run TWO.BAS"]');
await until(/SECOND/);
await refused('https://github.com/me/x/blob/main/page.bas', 'web page');
await refused('https://github.com/me/x/blob/main/none.bas', 'no such file');
await refused('https://github.com/me/x/blob/main/bad.zip', 'damaged');
await refused('https://closed.example/a.bas', 'does not let this page');
await refused('ftp://closed.example/a.bas', 'https://');
await picture('web');
await context.unroute(/^https:/);
problems.splice(0, problems.length, ...problems.filter((p) => !/Failed to load resource|CORS|access control/i.test(p)));
requests.splice(0, requests.length, ...requests.filter((r) => !/githubusercontent|closed\.example/.test(r)));

// Pasting
await line('new:cls');
await page.evaluate(() => {
  const from = document.createElement('textarea');
  from.id = 'from';
  from.value = '10 FOR I=1 TO 3\n20 PRINT "P";I\n30 NEXT\nRUN\n';
  document.body.append(from);
  from.select();
});
await page.keyboard.press('ControlOrMeta+c');
await page.evaluate(() => document.getElementById('from').remove());
await page.click('#screen');
await page.keyboard.press('ControlOrMeta+v');
await until(/P 3\s+Ok/);

// The samples
await page.click('[aria-label="Run HELLO.BAS"]');
await until(/What is your name\?/);
await line('Ada');
await until(/Hello, Ada![\s\S]+Ok/);
await picture('hello');
await page.click('[aria-label="Run FLOWER.BAS"]');
await page.waitForTimeout(6500);
await picture('flower');
await page.keyboard.press('Space');
await until(/Ok/);
await page.click('[aria-label="Run MUSIC.BAS"]');
await page.waitForTimeout(3000);
await until(/Ode to Joy/);
await picture('music');
await page.keyboard.press('x');
await until(/Ok/);
await page.click('[aria-label="Run PIANO.BAS"]');
await until(/Play with/);
await page.keyboard.type('asdf');
await page.keyboard.press('Escape');
await until(/Ok/);
await page.click('#show-files');

// The sound
if (process.env.WAV) {
  await page.setInputFiles('#pick', join(here, 'tune.bas'));
  await page.waitForSelector('text=TUNE.BAS');
  // The wave starts where the last one ended, so it has to be the first.
  await page.reload();
  await until(/Ok/);
  await line('cls:load "tune');
  await until(/Ok/);
  await page.evaluate(() => (window.heard = []));
  await line('run');
  // Looking at the screen all the time would hold the page up.
  await page.waitForTimeout(6000);
  await until(/run\s+Ok/);
  const heard = (await page.evaluate(() => window.heard.map((p) => [...p].map((v) => Math.round(v * 32768))))).flat();
  const wav = readFileSync(process.env.WAV);
  const want = [];
  for (let i = 44; i + 1 < wav.length; i += 2) want.push(wav.readInt16LE(i));
  const trim = (a) => a.slice(a.findIndex((v) => v), a.findLastIndex((v) => v) + 1);
  const [h, w] = [trim(heard), trim(want)];
  if (process.env.HEARD) writeFileSync(process.env.HEARD, JSON.stringify(h));
  const wrong = w.filter((v, i) => Math.abs(v - (h[i] ?? 0)) > 1).length;
  console.log(kind, `sound: ${h.length} samples, should be ${w.length}, ${wrong} differ`);
  assert(h.length === w.length && wrong === 0);
}

// SYSTEM, and starting again
await line('system');
await page.waitForSelector('text=BASIC has ended.');
await picture('ended');
await page.click('text=Start again');
await until(/Ok/);
await line('cls:files');
await until(/HELLO/);

// Firefox says this when a page is loaded again while its sound was about to start.
assert.deepEqual(problems.filter((p) => !p.includes('Navigated away from page')), []);
assert.deepEqual(requests.filter((r) => r !== url && !/^(blob|data):/.test(r)), []);
await browser.close();
console.log(kind, 'passed');
