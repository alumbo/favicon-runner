// End-to-end check of the built module: drive the game from Node, decode every
// PNG it emits with zlib and compare the pixels with the wasm framebuffer.
// Usage: node scripts/verify.mjs [web/favicon_run.wasm]
import { readFileSync } from 'node:fs';
import { crc32, inflateSync } from 'node:zlib';
import assert from 'node:assert/strict';

const path = process.argv[2] ?? new URL('../web/favicon_run.wasm', import.meta.url);
const { instance } = await WebAssembly.instantiate(readFileSync(path));
const w = instance.exports;
const GLOW = 17; // fury aura: background, like the sky
const W = 16, SCALE = 2, OUT = W * SCALE;

function decode(url) {
  const prefix = 'data:image/png;base64,';
  assert.ok(url.startsWith(prefix));
  const png = Buffer.from(url.slice(prefix.length), 'base64');
  assert.deepEqual([...png.subarray(0, 8)], [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  let off = 8, ihdr, plte, idat;
  while (off < png.length) {
    const len = png.readUInt32BE(off);
    const type = png.toString('latin1', off + 4, off + 8);
    const body = png.subarray(off + 8, off + 8 + len);
    assert.equal(png.readUInt32BE(off + 8 + len), crc32(png.subarray(off + 4, off + 8 + len)), `${type} CRC`);
    if (type === 'IHDR') ihdr = body;
    if (type === 'PLTE') plte = body;
    if (type === 'IDAT') idat = body;
    off += 12 + len;
  }
  assert.equal(ihdr.readUInt32BE(0), OUT);
  assert.equal(ihdr.readUInt32BE(4), OUT);
  assert.equal(ihdr[9], 3, 'indexed colour');
  assert.ok(plte.length % 3 === 0 && plte.length >= 12, 'palette');
  const raw = inflateSync(idat); // also checks the adler32
  assert.equal(raw.length, (OUT + 1) * OUT);
  return { raw, bytes: png.length };
}

const ascii = new TextDecoder('ascii');
let frames = 0, maxBytes = 0, totalBytes = 0, deaths = 0, maxScore = 0;

function renderAndCheck() {
  const len = w.fr_render();
  if (!len) return;
  const url = ascii.decode(new Uint8Array(w.memory.buffer, w.fr_url_ptr(), len));
  const { raw, bytes } = decode(url);
  const fb = new Uint8Array(w.memory.buffer, w.fr_fb_ptr(), W * W);
  for (let y = 0; y < OUT; y++) {
    assert.equal(raw[y * (OUT + 1)], 0, 'filter byte');
    for (let x = 0; x < OUT; x++) {
      const got = raw[y * (OUT + 1) + 1 + x];
      const want = fb[((y / SCALE) | 0) * W + ((x / SCALE) | 0)];
      if (got !== want) assert.fail(`frame ${frames}: pixel ${x},${y} = ${got}, expected ${want}`);
    }
  }
  frames++;
  maxBytes = Math.max(maxBytes, bytes);
  totalBytes += bytes;
}

w.fr_init(1234);
renderAndCheck();
assert.equal(frames, 1, 'first frame is always emitted');
assert.equal(w.fr_render(), 0, 'unchanged frame is skipped');

// A bot that jumps at random, restarting after each crash.
let seed = 99;
const rnd = () => ((seed = (seed * 1103515245 + 12345) >>> 0) >>> 16) / 65536;
let prevState = w.fr_state();
for (let t = 0; t < 20000; t++) {
  const input = rnd() < 0.08 ? 1 : rnd() < 0.02 ? 2 : 0;
  w.fr_tick(input);
  const state = w.fr_state();
  if (state === 2 && prevState !== 2) deaths++;
  maxScore = Math.max(maxScore, w.fr_score());
  prevState = state;
  if (t % 2 === 0) renderAndCheck();
}

assert.ok(deaths > 0, 'the random bot should crash at some point');

// Fairness: a bot that only looks at the framebuffer and jumps when something
// low gets close must be able to survive two minutes, whatever the seed.
for (let s = 1; s <= 10; s++) {
  w.fr_init(s); w.fr_tick(1); w.fr_tick(0);
  let hold = 0;
  for (let t = 0; t < 30 * 120; t++) {
    w.fr_render();
    const fb = new Uint8Array(w.memory.buffer, w.fr_fb_ptr(), W * W);
    let near = 99;
    for (let x = 8; x < W; x++) for (let y = 11; y < 15; y++) if (fb[y * W + x] !== 0 && fb[y * W + x] !== GLOW) near = Math.min(near, x);
    if (near <= 10 && hold === 0) hold = 20;
    w.fr_tick(hold > 0 ? 1 : 0);
    if (hold) hold--;
    assert.equal(w.fr_state(), 1, `seed ${s}: the jump bot crashed at tick ${t}, score ${w.fr_score()}`);
  }
}

// Replays: record runs (restarts included) with the page's recorder, then
// play each one back in a fresh instance: same score, same last picture.
const { Recorder, replayer, encodeInputs, decodeInputs } = await import('../web/replay.js');
const mod = await WebAssembly.compile(readFileSync(path));
{
  const sample = [0, 0, 1, 1, 1, 3, 0, 2];
  assert.deepEqual(decodeInputs(encodeInputs(sample)), sample);
  w.fr_init(77);
  const rec = new Recorder();
  let pilot = 1, replayed = 0, keys = 0;
  for (let t = 0; t < 30 * 60 * 3 && replayed < 8; t++) {
    pilot = (pilot * 1103515245 + 12345) >>> 0;
    if (pilot % 7 === 0) keys = (pilot >>> 16) % 4;
    w.fr_tick(keys);
    const run = rec.tick(keys, w.fr_state(), w.fr_run_seed());
    if (!run) continue;
    w.fr_invalidate(); w.fr_render();
    const fb = new Uint8Array(w.memory.buffer, w.fr_fb_ptr(), 256).slice();
    const r = await replayer(mod, { ...run });
    r.toEnd();
    r.w.fr_invalidate(); r.w.fr_render();
    assert.equal(r.w.fr_state(), 2, 'replay ends with a crash');
    assert.equal(r.w.fr_score(), w.fr_score(), 'replay score');
    assert.deepEqual(new Uint8Array(r.w.memory.buffer, r.w.fr_fb_ptr(), 256).slice(), fb, 'replay last frame');
    replayed++;
  }
  assert.ok(replayed >= 5, `only ${replayed} runs replayed`);
  console.log(`ok: ${replayed} recorded runs replayed identically`);
}

console.log(`ok: ${frames} frames decoded, PNG ${Math.round(totalBytes / frames)} B avg / ${maxBytes} B max, ${deaths} runs, best score ${maxScore}; jump bot survived 2 min × 10 seeds`);
