// The module's other half: web/src/host.rs says what each call does. Works in a page and in Node.

export const CHAR = 0, SCAN = 1, BREAK = 2;
export const RATE = 48000;

export class Engine {
  /**
   * module: a compiled WebAssembly.Module
   * host: now(), today(), local(ms) -> [y, m, d, h, min, s], epoch([y, m, d, h, min, s]) -> ms,
   * sleep(ms) -> a promise, store(name, bytes or null, kind), silence(), failed(text)
   */
  static async start(module, host) {
    const e = new Engine();
    const view = (at, n) => new Uint8Array(e.x.memory.buffer, at, n);
    const text = (at, n) => new TextDecoder().decode(view(at, n));
    const page = {
      sleep(ms) {
        // Coming back: Asyncify has led the program to this call again.
        if (e.x.asyncify_get_state() === 2) return e.x.asyncify_stop_rewind();
        e.pause = ms;
        e.x.asyncify_start_unwind(e.room);
      },
      now: () => host.now(),
      today: () => host.today(),
      local: (ms, to) => new Int32Array(e.x.memory.buffer, to, 6).set(host.local(ms)),
      epoch: (from) => host.epoch([...new Int32Array(e.x.memory.buffer, from, 6)]),
      store: (name, n, data, len, kind) => host.store(text(name, n), view(data, len).slice(), kind),
      silence: () => host.silence(),
      failed: (at, n) => host.failed(text(at, n)),
    };
    const instance = await WebAssembly.instantiate(module, { page });
    e.x = instance.exports;
    e.host = host;
    e.room = e.x.stack_room(8 << 20);
    return e;
  }

  /** Runs BASIC until SYSTEM. */
  async run() {
    this.x.basic();
    while (this.x.asyncify_get_state() === 1) {
      this.x.asyncify_stop_unwind();
      await this.host.sleep(this.pause);
      this.x.asyncify_start_rewind(this.room);
      this.x.basic();
    }
  }

  key([kind, code]) {
    this.x.key(kind, code);
  }

  #give(bytes) {
    const at = this.x.buffer(bytes.length);
    new Uint8Array(this.x.memory.buffer, at, bytes.length).set(bytes);
    return at;
  }

  paste(text) {
    const bytes = new TextEncoder().encode(text);
    if (bytes.length) this.x.paste(this.#give(bytes), bytes.length);
  }

  /** False if the disk is full. */
  put(name, data, kind) {
    const n = new TextEncoder().encode(name);
    const all = new Uint8Array(n.length + data.length);
    all.set(n);
    all.set(data, n.length);
    this.#give(all);
    return Boolean(this.x.put(n.length, data.length, kind));
  }

  /** The picture if it is another one, as { width, height, data }. */
  draw(cursor, letters, blinked) {
    const size = this.x.draw(cursor, letters, blinked);
    if (!size) return null;
    const [width, height] = [size >> 16, size & 0xffff];
    const data = new Uint8ClampedArray(this.x.memory.buffer, this.x.pixels(), width * height * 4);
    return { width, height, data };
  }

  /** At most `most` samples of 16 bits. */
  sound(most) {
    const n = this.x.sound(most);
    return new Int16Array(this.x.memory.buffer, this.x.sample_place(), n);
  }

  #taken(n) {
    return new Uint8Array(this.x.memory.buffer, this.x.buffer(0), n).slice();
  }

  text() {
    return new TextDecoder().decode(this.#taken(this.x.text()));
  }

  cells() {
    return this.#taken(this.x.cells());
  }
}

const NAMED = {
  Enter: [CHAR, 13], Tab: [CHAR, 9], Backspace: [CHAR, 8], Escape: [CHAR, 27],
  Home: [SCAN, 71, 119], ArrowUp: [SCAN, 72], PageUp: [SCAN, 73, 132],
  ArrowLeft: [SCAN, 75, 115], ArrowRight: [SCAN, 77, 116], End: [SCAN, 79, 117],
  ArrowDown: [SCAN, 80], PageDown: [SCAN, 81, 118], Insert: [SCAN, 82], Delete: [SCAN, 83],
  Pause: [BREAK, 0], Cancel: [BREAK, 0],
};
const ROWS = [[16, 'QWERTYUIOP'], [30, 'ASDFGHJKL'], [44, 'ZXCVBNM']];

/** A key event as a PC's key, or null if the browser should have it. */
export function pcKey(e) {
  const { key, code, ctrlKey: ctrl, altKey: alt, shiftKey: shift } = e;
  if (e.metaKey || e.isComposing) return null;
  // The way out of the screen for those who have no mouse
  if (key === 'Tab' && shift) return null;
  const named = NAMED[key];
  if (named) return [named[0], ctrl && named[2] ? named[2] : named[1]];
  const f = /^F([1-9]|10)$/.exec(key);
  if (f) return [SCAN, (shift ? 84 : ctrl ? 94 : alt ? 104 : 59) + Number(f[1]) - 1];
  const one = [...key].length === 1;
  // [ ] { } @ \ need Option or AltGr on many keyboards.
  if (alt && one && /[!-/:-@[-`{-~]/.test(key)) return [CHAR, key.charCodeAt(0)];
  const letter = /^Key([A-Z])$/.exec(code)?.[1];
  const digit = /^Digit([0-9])$/.exec(code)?.[1];
  if (alt) {
    if (digit) return [SCAN, digit === '0' ? 129 : 119 + Number(digit)];
    for (const [first, row] of ROWS) {
      if (letter && row.includes(letter)) return [SCAN, first + row.indexOf(letter)];
    }
    return null;
  }
  if (ctrl) {
    // Where letters are in other places, Ctrl goes with what the key says.
    const c = /^[a-z]$/i.test(key) ? key.toUpperCase() : letter;
    // Ctrl-V is to paste, and with Shift the browser has its own.
    if (shift && c) return null;
    if (c === 'C') return [BREAK, 0];
    if (c === 'V') return null;
    if (c) return [CHAR, c.charCodeAt(0) & 31];
    return { BracketLeft: [CHAR, 27], Backslash: [CHAR, 28], BracketRight: [CHAR, 29] }[code] ?? null;
  }
  return one ? [CHAR, key.codePointAt(0)] : null;
}

/** A file name as DOS has it: 8 characters and 3, in upper case. */
export function dosName(name) {
  const good = (s, n) => s.toUpperCase().replace(/[^A-Z0-9!#$%&'()@^_`{}~-]/g, '').slice(0, n);
  const at = name.lastIndexOf('.');
  const [stem, ext] = at > 0 ? [name.slice(0, at), name.slice(at + 1)] : [name, ''];
  const end = good(ext, 3);
  return (good(stem, 8) || 'FILE') + (end && '.' + end);
}
