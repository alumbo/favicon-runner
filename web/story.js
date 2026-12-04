// Instagram story (1080×1920) of a recorded run: a still picture of a moment
// picked from the run, or an H.264 MP4 of the end of the run, encoded faster than real time
// with WebCodecs and packed by the tiny MP4 writer at the bottom of this file.

import { replayer } from './replay.js';

export const STORY_W = 1080, STORY_H = 1920;
const FPS = 30;                 // one game tick per video frame at ×1
const MAX_SECONDS = 30;         // the end of the run is what matters; phones run out of memory on long ones
const END_HOLD = 2 * FPS;       // frames held on the knocked-out dog
const AFTER_CRASH = 10;         // ticks to play past the red flash

const SITE = 'faviconrun.com';
const MONO = '"Courier New", Courier, monospace';

/// `frame` is { fb, pal }: 256 palette indices and the RGB palette.
function draw(g, { fb, pal }, { score, name, speed, at, last }) {
  g.fillStyle = '#fff';
  g.fillRect(0, 0, STORY_W, STORY_H);
  g.fillStyle = '#000';
  g.textAlign = 'center';
  g.textBaseline = 'alphabetic';
  g.font = `bold 60px ${MONO}`;
  g.fillText('FAVICON RUN', 540, 330);
  g.font = `36px ${MONO}`;
  g.fillText('an endless runner inside the browser favicon', 540, 390);

  // The game screen, 54 px per pixel, in a black frame.
  const px = 54, size = 16 * px, x0 = (STORY_W - size) / 2, y0 = 470;
  g.fillRect(x0 - 12, y0 - 12, size + 24, size + 24);
  for (let i = 0; i < 256; i++) {
    const p = fb[i] * 3;
    g.fillStyle = `rgb(${pal[p]},${pal[p + 1]},${pal[p + 2]})`;
    g.fillRect(x0 + (i % 16) * px, y0 + ((i / 16) | 0) * px, px, px);
  }
  if (speed > 1) {
    g.fillStyle = '#000';
    g.fillRect(x0 + size - 112, y0 + 12, 100, 56);
    g.fillStyle = '#fff';
    g.font = `bold 40px ${MONO}`;
    g.fillText(`×${speed}`, x0 + size - 62, y0 + 54);
  }

  g.fillStyle = '#000';
  g.font = `bold 220px ${MONO}`;
  g.fillText(String(score), 540, 1560);
  g.font = `44px ${MONO}`;
  const who = name.length > 24 ? name.slice(0, 23) + '…' : name;
  g.fillText(`${who}'s ${last ? 'run' : 'best run'}`, 540, 1640);
  if (at) {
    g.font = `32px ${MONO}`;
    g.fillText(new Date(at).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' }), 540, 1692);
  }
  g.font = `bold 36px ${MONO}`;
  g.fillText(`Beat it → ${SITE}`, 540, 1770);
}

function canvas() {
  const c = document.createElement('canvas');
  c.width = STORY_W; c.height = STORY_H;
  return [c, c.getContext('2d')];
}

/// Live view of the picture an instance just drew.
const frameOf = (w) => ({
  fb: new Uint8Array(w.memory.buffer, w.fr_fb_ptr(), 256),
  pal: new Uint8Array(w.memory.buffer, w.fr_palette_ptr(), w.fr_palette_len() * 3),
});
const snapshot = (w) => {
  const f = frameOf(w);
  return { fb: f.fb.slice(), pal: f.pal.slice() };
};

/// Four moments of the run to pick the story picture from: around 30 %, 60 %
/// and 85 % of it (a jump if there is one nearby, they look best), and the
/// knocked-out dog at the end. Each is { fb, pal, tick, score, end }.
export async function storyMoments(module, rec) {
  const r = await replayer(module, rec);
  const w = r.w;
  const n = r.length;
  const moments = [];
  for (const f of [0.3, 0.6, 0.85]) {
    const target = Math.floor(n * f);
    const from = Math.max(target - 45, moments.at(-1)?.tick + 30 || 1, r.index + 1);
    const to = Math.min(target + 45, n - 15);
    if (from > to) continue;
    r.skipTo(from - 1);
    let best = null;
    for (let t = from; t <= to; t++) {
      r.step();
      w.fr_invalidate();
      w.fr_render();
      const { fb } = frameOf(w);
      let dogTop = 99, near = false;
      for (let i = 0; i < 256; i++) {
        const x = i % 16, y = (i / 16) | 0, c = fb[i];
        if (c === 2) dogTop = Math.min(dogTop, y); // dog fur
        else if (y >= 9 && y < 15 && x < 10 && c !== 0 && ![1, 8, 9, 17].includes(c)) near = true;
      }
      const value = (dogTop <= 8 ? 2 : 0) + (near ? 1 : 0) - Math.abs(t - target) / 100;
      if (!best || value > best.value) best = { value, tick: t, score: w.fr_score(), ...snapshot(w) };
    }
    moments.push(best);
  }
  r.toEnd();
  for (let i = 0; i < AFTER_CRASH; i++) w.fr_tick(0);
  w.fr_invalidate();
  w.fr_render();
  moments.push({ tick: n, score: w.fr_score(), end: true, ...snapshot(w) });
  return moments;
}

/// PNG story of one moment, with the run's final score.
export async function storyImage(moment, rec, name) {
  const [c, g] = canvas();
  draw(g, moment, { score: rec.score, name, speed: 1, at: rec.at, last: rec.last });
  return new Promise((ok) => c.toBlob(ok, 'image/png'));
}

/// The moment as a tiny 16×16 picture (data URL), for the picker.
export function thumbnail({ fb, pal }) {
  const c = document.createElement('canvas');
  c.width = c.height = 16;
  const g = c.getContext('2d');
  const img = g.createImageData(16, 16);
  for (let i = 0; i < 256; i++) {
    img.data.set([pal[fb[i] * 3], pal[fb[i] * 3 + 1], pal[fb[i] * 3 + 2], 255], i * 4);
  }
  g.putImageData(img, 0, 0);
  return c.toDataURL();
}

const CODECS = ['avc1.640028', 'avc1.4d0028', 'avc1.42e028'];
async function encoderConfig() {
  if (typeof VideoEncoder === 'undefined') return null;
  for (const codec of CODECS) {
    const config = { codec, width: STORY_W, height: STORY_H, bitrate: 2_500_000, framerate: FPS, avc: { format: 'avc' } };
    try { if ((await VideoEncoder.isConfigSupported(config)).supported) return config; } catch { /* next */ }
  }
  return null;
}
export const canEncodeVideo = () => encoderConfig().then(Boolean);

/// MP4 (H.264) of the end of the run, up to the crash, at most 30 s long.
/// `speed` game ticks per video frame. Returns null when the browser can't encode
/// or when `signal` (an AbortSignal) is aborted.
export async function storyVideo(module, rec, name, speed = 1, onProgress = () => {}, signal) {
  const config = await encoderConfig();
  if (!config) return null;
  const r = await replayer(module, rec);
  const w = r.w;
  const playFrames = Math.min(Math.ceil(r.length / speed), MAX_SECONDS * FPS - END_HOLD);
  r.skipTo(r.length - playFrames * speed);
  const total = playFrames + END_HOLD;

  const samples = [];
  let description = null, failed = null;
  const enc = new VideoEncoder({
    output(chunk, meta) {
      if (meta?.decoderConfig?.description) description = new Uint8Array(meta.decoderConfig.description);
      const data = new Uint8Array(chunk.byteLength);
      chunk.copyTo(data);
      samples.push({ data, key: chunk.type === 'key' });
    },
    error(e) { failed = e; },
  });
  enc.configure(config);

  const [c, g] = canvas();
  for (let f = 0; f < total; f++) {
    if (failed) throw failed;
    if (signal?.aborted) { enc.close(); return null; }
    if (f < playFrames) for (let k = 0; k < speed; k++) r.step();
    else if (f - playFrames < AFTER_CRASH) w.fr_tick(0);
    w.fr_invalidate();
    w.fr_render();
    draw(g, frameOf(w), { score: w.fr_score(), name, speed, at: rec.at, last: rec.last });
    const frame = new VideoFrame(c, { timestamp: Math.round((f * 1e6) / FPS), duration: Math.round(1e6 / FPS) });
    enc.encode(frame, { keyFrame: f % (2 * FPS) === 0 });
    frame.close();
    // Let the encoder drain (few frames in flight: phones have little memory)
    // and the page breathe.
    if (f % 15 === 0) onProgress(f / total);
    if (enc.encodeQueueSize > 2 || f % 15 === 0) {
      do await new Promise((ok) => setTimeout(ok, 0)); while (enc.encodeQueueSize > 2 && !failed);
    }
  }
  await enc.flush();
  enc.close();
  if (failed) throw failed;
  onProgress(1);
  return new Blob(mp4(samples, description, STORY_W, STORY_H, FPS), { type: 'video/mp4' });
}

// ---- minimal MP4 writer: one H.264 track, all samples in one chunk, moov
// before mdat so it plays while downloading.

function box(type, ...parts) {
  const size = 8 + parts.reduce((n, p) => n + p.length, 0);
  const out = new Uint8Array(size);
  new DataView(out.buffer).setUint32(0, size);
  for (let i = 0; i < 4; i++) out[4 + i] = type.charCodeAt(i);
  let o = 8;
  for (const p of parts) { out.set(p, o); o += p.length; }
  return out;
}
function u(bits, ...values) { // big-endian integers of `bits` width
  const n = bits / 8, out = new Uint8Array(values.length * n), dv = new DataView(out.buffer);
  values.forEach((v, i) => (n === 4 ? dv.setUint32(i * 4, v) : n === 2 ? dv.setUint16(i * 2, v) : dv.setUint8(i, v)));
  return out;
}
const full = (type, version, flags, ...parts) => box(type, u(32, (version << 24) | flags), ...parts);
const zeros = (n) => new Uint8Array(n);
const MATRIX = u(32, 0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x40000000);

function mp4(samples, avcC, width, height, fps) {
  const timescale = fps * 1000, delta = 1000, duration = samples.length * delta;
  const ftyp = box('ftyp', new TextEncoder().encode('isom'), u(32, 0x200), new TextEncoder().encode('isomiso2avc1mp41'));
  const moovFor = (offset) => {
    const stsd = full('stsd', 0, 0, u(32, 1), box('avc1',
      zeros(6), u(16, 1),                    // reserved, data reference index
      zeros(16), u(16, width, height),
      u(32, 0x480000, 0x480000, 0), u(16, 1), // 72 dpi, frame count
      zeros(32), u(16, 0x18, 0xffff),        // compressor name, depth, pre-defined
      box('avcC', avcC)));
    const keys = samples.flatMap((s, i) => (s.key ? [i + 1] : []));
    const stbl = box('stbl', stsd,
      full('stts', 0, 0, u(32, 1, samples.length, delta)),
      full('stss', 0, 0, u(32, keys.length, ...keys)),
      full('stsc', 0, 0, u(32, 1, 1, samples.length, 1)),
      full('stsz', 0, 0, u(32, 0, samples.length, ...samples.map((s) => s.data.length))),
      full('stco', 0, 0, u(32, 1, offset)));
    const minf = box('minf', full('vmhd', 0, 1, zeros(8)),
      box('dinf', full('dref', 0, 0, u(32, 1), full('url ', 0, 1))), stbl);
    const mdia = box('mdia',
      full('mdhd', 0, 0, u(32, 0, 0, timescale, duration), u(16, 0x55c4, 0)), // language "und"
      full('hdlr', 0, 0, u(32, 0), new TextEncoder().encode('vide'), zeros(12), new TextEncoder().encode('Favicon Run\0')),
      minf);
    const tkhd = full('tkhd', 0, 3, u(32, 0, 0, 1, 0, duration), zeros(8), u(16, 0, 0, 0, 0), MATRIX, u(32, width << 16, height << 16));
    const mvhd = full('mvhd', 0, 0, u(32, 0, 0, timescale, duration, 0x10000), u(16, 0x100), zeros(10), MATRIX, zeros(24), u(32, 2));
    return box('moov', mvhd, box('trak', tkhd, mdia));
  };
  const moovSize = moovFor(0).length;
  const moov = moovFor(ftyp.length + moovSize + 8);
  // The parts of the file, for a Blob: the samples are not copied once more.
  const mdatSize = 8 + samples.reduce((n, s) => n + s.data.length, 0);
  const mdatHead = new Uint8Array(8);
  new DataView(mdatHead.buffer).setUint32(0, mdatSize);
  mdatHead.set([0x6d, 0x64, 0x61, 0x74], 4); // "mdat"
  return [ftyp, moov, mdatHead, ...samples.map((s) => s.data)];
}
