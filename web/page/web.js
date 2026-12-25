// Programs from an address on the web, and out of ZIP files.

const MOST = 4.5e6; // what drive C: holds

/** The address of the file itself, for what people copy from the address bar of GitHub. */
export function fileAddress(typed) {
  let u;
  try {
    u = new URL(/^[a-z][a-z0-9+.-]*:/i.test(typed.trim()) ? typed.trim() : 'https://' + typed.trim());
  } catch {
    throw new Error('That is not an address.');
  }
  if (!/^https?:$/.test(u.protocol)) throw new Error('The address has to start with https://');
  // A page that came over https may not ask for less.
  if (globalThis.location?.protocol === 'https:') u.protocol = 'https:';
  const path = u.pathname.split('/');
  if (u.hostname === 'github.com' && /^(blob|raw)$/.test(path[3])) {
    u.hostname = 'raw.githubusercontent.com';
    path.splice(3, 1);
    u.pathname = path.join('/');
    u.search = '';
  } else if (u.hostname === 'gist.github.com' && path.length === 3) {
    u.hostname = 'gist.githubusercontent.com';
    u.pathname += '/raw';
  }
  u.hash = '';
  return u;
}

/** All of a stream, or an error if it is longer than `most`. */
async function readAll(stream, most, tooLong) {
  const pieces = [];
  let length = 0;
  const reader = stream.getReader();
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    length += value.length;
    if (length > most) {
      reader.cancel().catch(() => {});
      throw new Error(tooLong);
    }
    pieces.push(value);
  }
  const all = new Uint8Array(length);
  let at = 0;
  for (const p of pieces) {
    all.set(p, at);
    at += p.length;
  }
  return all;
}

export const isZip = (data) => data[0] === 0x50 && data[1] === 0x4b && data[2] === 3 && data[3] === 4;

/** Gets the file at an address: its name and bytes. */
export async function download(typed) {
  const from = fileAddress(typed);
  let answer;
  try {
    answer = await fetch(from, { credentials: 'omit', referrerPolicy: 'no-referrer', signal: AbortSignal.timeout(20000) });
  } catch {
    throw new Error(`${from.hostname} does not let this page read the file, or it does not answer. Download the file and drop it on this page.`);
  }
  if (!answer.ok) throw new Error(answer.status === 404 ? `There is no such file at ${from.hostname}.` : `${from.hostname} answered with error ${answer.status}.`);
  const data = await readAll(answer.body, MOST, 'The file is too large for drive C:.');
  if (/^\s*<(!doctype|html)/i.test(new TextDecoder('latin1').decode(data.subarray(0, 200))))
    throw new Error('That is a web page, not a program. Use the address of the .BAS or .ZIP file itself.');
  let name = from.pathname.split('/').pop();
  try {
    name = decodeURIComponent(name);
  } catch {}
  if (!name || name === 'raw') name = 'WEB';
  if (!/\.\w+$/.test(name) && !isZip(data)) name += '.BAS';
  return new File([data], name);
}

// What a BASIC program has no use for
const USELESS = /\.(exe|com|dll|zip|pdf|png|jpe?g|gif|html?|md)$|^\./i;

/** The files in a ZIP file that are for BASIC, as [folders and name, bytes], without the folders that all are in. Those it cannot unpack are
 * counted in `left`. */
export async function unzip(data) {
  const v = new DataView(data.buffer, data.byteOffset, data.length);
  const broken = new Error('The ZIP file is damaged.');
  let end = data.length - 22;
  while (end >= 0 && v.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0) throw broken;
  const found = [];
  let [left, size] = [0, 0];
  try {
    let at = v.getUint32(end + 16, true);
    for (let n = v.getUint16(end + 10, true); n > 0; n--) {
      if (v.getUint32(at, true) !== 0x02014b50) throw broken;
      const [flags, method] = [v.getUint16(at + 8, true), v.getUint16(at + 10, true)];
      const [packed, full] = [v.getUint32(at + 20, true), v.getUint32(at + 24, true)];
      const [a, b, c] = [28, 30, 32].map((i) => v.getUint16(at + i, true));
      const path = new TextDecoder('latin1').decode(data.subarray(at + 46, at + 46 + a));
      const names = path.split(/[/\\]/).filter((n, i, all) => i === all.length - 1 || (n && n !== '.' && n !== '..'));
      const name = names.at(-1);
      const local = v.getUint32(at + 42, true);
      at += 46 + a + b + c;
      if (!name || USELESS.test(name) || path.startsWith('__MACOSX')) continue;
      // Encrypted, or packed as PKZIP did before 1993
      if (flags & 1 || (method !== 0 && method !== 8)) {
        left++;
        continue;
      }
      size += full;
      if (size > MOST) throw new Error('What is in the ZIP file is too large for drive C:.');
      const start = local + 30 + v.getUint16(local + 26, true) + v.getUint16(local + 28, true);
      const body = data.subarray(start, start + packed);
      const whole = method === 0 ? body : await readAll(new Blob([body]).stream().pipeThrough(new DecompressionStream('deflate-raw')), full, broken.message);
      if (whole.length !== full) throw broken;
      found.push([names, whole]);
    }
  } catch (e) {
    throw e instanceof RangeError || e instanceof TypeError ? broken : e;
  }
  if (!found.some(([names]) => /\.bas$/i.test(names.at(-1))))
    throw new Error(left ? 'The ZIP file is locked, or packed in a way that is too old for this page.' : 'There is no .BAS file in the ZIP file.');
  while (found.every(([names]) => names.length > 1 && names[0] === found[0][0][0])) for (const [names] of found) names.shift();
  return { found, left };
}
