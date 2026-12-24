import { Engine, pcKey, dosName, CHAR, BREAK, RATE } from './engine.js';

const $ = (id) => document.getElementById(id);
const status = (text) => ($('status').textContent = text);

// ---- drive C: ----

const PREFIX = 'gwbasic:';
/** Full names, such as \GAMES\CHESS.BAS, with their bytes, or null for a directory. */
const disk = new Map();
const isDrive = (key) => key?.startsWith(PREFIX + '\\');
const latin = (bytes) => {
  let s = '';
  for (let i = 0; i < bytes.length; i += 8192) s += String.fromCharCode(...bytes.subarray(i, i + 8192));
  return s;
};
const bytes = (s) => Uint8Array.from(s, (c) => c.charCodeAt(0));

function keep(name, data, kind) {
  if (kind === 2) disk.delete(name);
  else disk.set(name, kind === 1 ? null : data);
  listFiles();
  try {
    const key = PREFIX + name;
    if (kind === 2) return localStorage.removeItem(key);
    const value = kind === 1 ? 'D' : 'F' + latin(data);
    if (localStorage.getItem(key) !== value) localStorage.setItem(key, value);
  } catch {
    status(`The browser does not keep ${name.slice(1)}. Download it from Files before you close the page.`);
  }
}

function kept() {
  const files = [];
  try {
    for (let i = 0; i < localStorage.length; i++) {
      const key = localStorage.key(i);
      if (isDrive(key)) files.push([key.slice(PREFIX.length), localStorage.getItem(key)]);
    }
    if (!localStorage.getItem(PREFIX + 'seen')) {
      for (const [name, text] of Object.entries(SAMPLES)) files.push(['\\' + name, 'F' + text]);
      localStorage.setItem(PREFIX + 'seen', '1');
      status('New here? There are a few programs to try under Files.');
    }
  } catch {
    for (const [name, text] of Object.entries(SAMPLES)) files.push(['\\' + name, 'F' + text]);
    status('This browser does not let the page keep files. Download what you want to keep.');
  }
  return files;
}

const putKept = (name, value) =>
  value[0] === 'D' ? engine.put(name, new Uint8Array(), 1) : engine.put(name, bytes(value.slice(1)), 0);

// Another tab has changed a file.
addEventListener('storage', (e) => {
  if (!engine || !isDrive(e.key)) return;
  const name = e.key.slice(PREFIX.length);
  if (e.newValue === null) engine.put(name, new Uint8Array(), 2);
  else putKept(name, e.newValue);
  engine.x.save();
});

let listing = false;
function listFiles() {
  if (listing) return;
  listing = true;
  requestAnimationFrame(() => {
    listing = false;
    const rows = [...disk].filter(([, data]) => data).sort(([a], [b]) => (a < b ? -1 : 1)).map(fileRow);
    $('files').querySelector('ul').replaceChildren(...rows);
  });
}

function fileRow([name, data]) {
  const row = document.createElement('li');
  const top = document.createElement('div');
  const [title, size] = [document.createElement('b'), document.createElement('span')];
  title.textContent = name.slice(1);
  size.textContent = `${data.length.toLocaleString('en')} bytes`;
  top.append(title, size);
  row.append(top);
  const button = (label, act) => {
    const b = document.createElement('button');
    b.textContent = label;
    b.setAttribute('aria-label', `${label} ${name.slice(1)}`);
    b.onclick = () => act(b);
    row.append(b);
  };
  if (/\.BAS$/.test(name)) {
    button('Run', () => type(`RUN"${name}"\r`));
    button('Load', () => type(`LOAD"${name}"\r`));
  }
  button('Download', () => {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([data]));
    a.download = name.slice(name.lastIndexOf('\\') + 1);
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 60000);
  });
  button('Delete', (b) => {
    if (b.textContent === 'Delete') return void (b.textContent = 'Really delete?');
    engine.put(name, new Uint8Array(), 2);
    engine.x.save();
  });
  return row;
}

/** A name that is not taken by another file, if the file's own had to be cut or it must `never` take another's place. */
function freeName(file, data, never = false) {
  const name = dosName(file);
  const same = (n) => {
    const old = disk.get('\\' + n);
    return old === undefined || (old && latin(old) === latin(data));
  };
  if ((name === file.toUpperCase() && !never) || same(name)) return name;
  const [stem, ext] = name.split('.');
  for (let n = 1; ; n++) {
    const other = `${stem.slice(0, 7 - String(n).length)}~${n}${ext ? '.' + ext : ''}`;
    if (same(other)) return other;
  }
}

async function add(files) {
  const names = [];
  for (const f of files) {
    const data = new Uint8Array(await f.arrayBuffer());
    const name = freeName(f.name, data);
    if (!engine.put('\\' + name, data, 0)) {
      status(`${f.name} does not fit on drive C:.`);
      return;
    }
    engine.x.save();
    names.push(name);
  }
  if (!names.length) return;
  showFiles(true);
  status(`Added ${names.join(', ')}.`);
}

// ---- keys ----

let wake = null;
function press(key) {
  engine.key(key);
  wake?.();
}

/** Stop what runs, and type this at the prompt. */
function type(text) {
  press([BREAK, 0]);
  engine.paste(text);
  wake?.();
  $('keys').focus();
}

const keys = $('keys');
// Something for a phone's Backspace to delete
const refill = () => {
  keys.value = '  ';
  keys.setSelectionRange(1, 1);
};
refill();
keys.addEventListener('keydown', (e) => {
  sound.allow();
  const key = pcKey(e);
  // Phones say "Unidentified" and then send the text.
  if (!key || e.key === 'Unidentified') return;
  e.preventDefault();
  press(key);
});
keys.addEventListener('beforeinput', (e) => {
  if (e.isComposing || e.inputType === 'insertCompositionText' || e.inputType === 'insertFromPaste') return;
  e.preventDefault();
  if (e.inputType.startsWith('deleteContent')) press([CHAR, 8]);
  else if (e.inputType === 'insertLineBreak' || e.inputType === 'insertParagraph') press([CHAR, 13]);
  else for (const c of e.data ?? '') press([CHAR, c.codePointAt(0)]);
});
keys.addEventListener('compositionend', (e) => {
  for (const c of e.data) press([CHAR, c.codePointAt(0)]);
  refill();
});
keys.addEventListener('paste', (e) => {
  e.preventDefault();
  engine.paste(e.clipboardData.getData('text/plain'));
  wake?.();
});
keys.addEventListener('copy', (e) => {
  e.preventDefault();
  e.clipboardData.setData('text/plain', engine.text());
});

/** For a site that shows this page in a frame of its own. */
let begun;
window.gwbasic = {
  ready: new Promise((done) => (begun = done)),
  /** Stops what runs and types this at the prompt. */
  type(text) {
    sound.allow();
    type(text);
  },
  /** Puts a program on drive C: and runs it. A file there that is not the same keeps its name. */
  run(file, data) {
    const name = freeName(file, data, true);
    if (!engine.put('\\' + name, data, 0)) return void status(`${name} does not fit on drive C:.`);
    engine.x.save();
    this.type(`RUN"${name}"\r`);
  },
  stop: () => press([BREAK, 0]),
};

// ---- sound ----

const sound = {
  context: null,
  /** Sample number in the context's time where the next samples go */
  next: -RATE,
  /** Samples of silence before the first tone: 50 ms */
  lead: RATE / 20,
  playing: new Set(),
  /** Browsers want a key or a click first. */
  allow() {
    if (!this.context) {
      this.context = new AudioContext({ sampleRate: RATE });
      this.volume = this.context.createGain();
      this.volume.gain.value = $('mute').ariaPressed === 'true' ? 0 : 1;
      this.volume.connect(this.context.destination);
    }
    if (this.context.state === 'running') return;
    this.asked = performance.now();
    this.context.resume();
  },
  /** Hands over what is to be heard soon. */
  pump() {
    const c = this.context;
    // Without a speaker the music only takes its time. It must not come later.
    const none = !c || (c.state !== 'running' && performance.now() - this.asked > 1000);
    if (none) return void engine.sound(1 << 16);
    const now = Math.ceil(c.currentTime * RATE);
    // Timers are slow in a tab that is not seen.
    const until = now + RATE * (document.hidden ? 2.5 : 0.25);
    while (this.next < until) {
      const samples = engine.sound(4800);
      if (!samples.length) return;
      // Late enough that the next samples are there in time, also when the page is busy. If they
      // came too late in the middle of the music, there is more room from now on.
      if (this.next < now + RATE / 100) {
        if (now - this.next < RATE / 10) this.lead = Math.min(this.lead * 2, RATE / 5);
        this.next = now + this.lead;
      }
      const piece = c.createBuffer(1, samples.length, RATE);
      const to = piece.getChannelData(0);
      for (let i = 0; i < samples.length; i++) to[i] = samples[i] / 32768;
      const source = c.createBufferSource();
      source.buffer = piece;
      source.connect(this.volume);
      // Rounding must not move it to the sample behind.
      source.start((this.next - 1e-6) / RATE);
      source.onended = () => this.playing.delete(source);
      this.playing.add(source);
      this.next += samples.length;
    }
  },
  silence() {
    for (const s of this.playing) s.stop();
    this.playing.clear();
    this.next = -RATE;
  },
};
setInterval(() => engine && sound.pump(), 50);

// ---- screen ----

const canvas = $('screen');
const small = document.createElement('canvas');
const sharp = document.createElement('canvas');

/** As large as fits, 4 to 3 as on the PC's monitor, with every point the same size to the eye. */
function paint() {
  if (!small.width) return;
  const room = $('monitor').getBoundingClientRect();
  const wide = Math.max(1, Math.floor(Math.min(room.width, (room.height * 4) / 3)));
  const ratio = devicePixelRatio || 1;
  const [w, h] = [Math.round(wide * ratio), Math.round(wide * 0.75 * ratio)];
  if (canvas.width !== w || canvas.height !== h) {
    [canvas.width, canvas.height] = [w, h];
    canvas.style.width = `${w / ratio}px`;
    canvas.style.height = `${h / ratio}px`;
  }
  // Whole multiples first, then smoothly down to the size: sharp, without uneven rows.
  const [x, y] = [Math.ceil(w / small.width), Math.ceil(h / small.height)];
  const [sw, sh] = [small.width * x, small.height * y];
  if (sharp.width !== sw || sharp.height !== sh) [sharp.width, sharp.height] = [sw, sh];
  const middle = sharp.getContext('2d');
  middle.imageSmoothingEnabled = false;
  middle.drawImage(small, 0, 0, sw, sh);
  const to = canvas.getContext('2d');
  to.imageSmoothingEnabled = sw !== w || sh !== h;
  to.imageSmoothingQuality = 'high';
  to.drawImage(sharp, 0, 0, w, h);
}

let blink = -1;
let drawn = 0;
/** Called after the next frame */
let afterFrame = null;
function frame(time) {
  requestAnimationFrame(frame);
  drawn = performance.now();
  if (afterFrame) setTimeout(afterFrame);
  afterFrame = null;
  if (!engine) return;
  // The EGA's: the cursor changes every 16 frames of its 60 a second, and characters every 32.
  const phase = Math.floor(time / 267) % 4;
  const p = engine.draw(phase % 2 === 0, phase < 2, phase !== blink);
  blink = phase;
  if (!p) return;
  if (small.width !== p.width || small.height !== p.height) [small.width, small.height] = [p.width, p.height];
  small.getContext('2d').putImageData(new ImageData(p.data, p.width, p.height), 0, 0);
  paint();
}
requestAnimationFrame(frame);
new ResizeObserver(paint).observe($('monitor'));

// ---- BASIC ----

let engine = null;
const channel = new MessageChannel();
let turn = null;
channel.port1.onmessage = () => turn();

const host = {
  now: () => performance.now(),
  today: () => Date.now(),
  local(ms) {
    const d = new Date(ms);
    return [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes(), d.getSeconds()];
  },
  epoch: ([y, m, d, h, min, s]) => new Date(y, m - 1, d, h, min, s).getTime(),
  sleep(ms) {
    sound.pump();
    return new Promise((done) => {
      // Timers take 4 ms at least.
      if (ms < 1) {
        // A browser may put off drawing as long as there are messages.
        if (!document.hidden && performance.now() - drawn > 30) {
          afterFrame = done;
          setTimeout(done, 40);
          return;
        }
        turn = done;
        channel.port2.postMessage(0);
        return;
      }
      const timer = setTimeout(done, ms);
      wake = () => {
        clearTimeout(timer);
        wake = null;
        done();
      };
    });
  },
  store: keep,
  silence: () => sound.silence(),
  failed: (text) => (host.problem = text),
};

const program = WebAssembly.compile(Uint8Array.from(atob(WASM), (c) => c.charCodeAt(0)));

async function start() {
  $('over').hidden = true;
  host.problem = null;
  const next = await Engine.start(await program, host);
  const files = engine ? [...disk].map(([n, d]) => [n, d ? 'F' + latin(d) : 'D']) : kept();
  engine = next;
  for (const [name, value] of files) {
    if (!putKept(name, value)) status('Drive C: is full. Some files are not on it.');
  }
  engine.x.save();
  keys.focus();
  begun();
  let end = 'BASIC has ended.';
  try {
    await engine.run();
  } catch (e) {
    console.error(e);
    end = `BASIC has stopped because of an error in it, and the program in memory is gone. Drive C: is still there. (${host.problem ?? e})`;
  }
  sound.silence();
  $('over').hidden = false;
  $('over').querySelector('p').textContent = end;
  $('over').querySelector('button').focus();
}
$('over').querySelector('button').onclick = start;
addEventListener('pagehide', () => engine?.x.save());

// ---- buttons ----

const typing = () => keys.focus({ preventScroll: true });
$('monitor').addEventListener('pointerup', (e) => {
  sound.allow();
  if (!e.target.closest('button')) typing();
});
document.addEventListener('pointerdown', () => sound.allow());
$('stop').onclick = () => {
  press([BREAK, 0]);
  typing();
};
$('copy').onclick = async () => {
  const text = engine.text();
  if (!text) return status('There is no text to copy in the graphics modes.');
  try {
    await navigator.clipboard.writeText(text);
    status('Copied the text on the screen.');
  } catch {
    status('The browser did not allow copying. Click the screen and use Cmd-C or Ctrl-Insert.');
  }
  typing();
};
$('mute').onclick = (e) => {
  const on = e.target.ariaPressed !== 'true';
  e.target.ariaPressed = String(on);
  if (sound.volume) sound.volume.gain.value = on ? 0 : 1;
  typing();
};
$('full').onclick = async () => {
  try {
    await $('monitor').requestFullscreen();
  } catch {
    status('This browser has no full screen for pages.');
  }
  typing();
};
$('show-help').onclick = () => $('help').showModal();
$('help').onclose = typing;
function showFiles(on) {
  $('files').hidden = !on;
  $('show-files').ariaExpanded = String(on);
}
$('show-files').onclick = () => {
  showFiles($('files').hidden);
  typing();
};
$('add').onclick = () => $('pick').click();
$('pick').onchange = async (e) => {
  await add([...e.target.files]);
  e.target.value = '';
};
addEventListener('dragover', (e) => {
  e.preventDefault();
  document.body.classList.add('drop');
});
addEventListener('dragleave', (e) => e.relatedTarget ?? document.body.classList.remove('drop'));
addEventListener('drop', (e) => {
  e.preventDefault();
  document.body.classList.remove('drop');
  add([...e.dataTransfer.files]);
});

start();
