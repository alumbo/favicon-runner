// Thin glue: input → wasm, wasm → <link rel="icon">, plus a local leaderboard.
// All the game itself is in Rust.

const TICK_MS = 1000 / 30;
const JUMP = 1, DOWN = 2;
const READY = 0, RUNNING = 1, DEAD = 2;
const MAX_RUNS = 500;
// Announces the next obstacle at the start of the tab title (index = fr_next_obstacle()).
const NEXT = ['', '💩', '🌳', '🌼', '🌸', '🚧', '🐦‍⬛', '🦇'];

import { Recorder, replayer } from './replay.js';
import { storyImage, storyMoments, storyVideo, canEncodeVideo, thumbnail } from './story.js';

const module = await WebAssembly.compileStreaming(fetch('favicon_run.wasm'));
const wasm = (await WebAssembly.instantiate(module)).exports;
const VERSION = wasm.fr_version();
const SITE = 'faviconrun.com';

const $ = (id) => document.getElementById(id);

// Anonymous stats (see index.html): game events only, never a first name.
const track = (event, props) => { try { window.posthog?.capture?.(event, props); } catch { /* stats are optional */ } };
const icon = document.querySelector('link[rel~="icon"]');
const ascii = new TextDecoder('ascii');

// ---- storage (localStorage can be missing or throw: private mode, blocked cookies)
const store = {
  get(k, fallback) {
    try { const v = localStorage.getItem(k); return v === null ? fallback : JSON.parse(v); } catch { return fallback; }
  },
  set(k, v) { try { localStorage.setItem(k, JSON.stringify(v)); } catch { /* not persisted */ } },
};
// Storage keys keep the game's first name so existing scores carry over.
let runs = store.get('favicon-runner:runs', []);
if (!Array.isArray(runs)) runs = [];
let player = String(store.get('favicon-runner:player', '') || '');
// Best run of each name, replayable: { [name]: { v, seed, score, rle, at } }
let replays = store.get('favicon-runner:replays', {});
if (!replays || typeof replays !== 'object' || Array.isArray(replays)) replays = {};
const replayOf = (name) => (Object.hasOwn(replays, name) && replays[name]?.v === VERSION ? replays[name] : null);
// The latest run, replayable even when it isn't a best: { v, seed, score, rle, at, name, last: true }
let lastRun = store.get('favicon-runner:last', null);
const lastReplay = () => (lastRun?.v === VERSION && lastRun.rle ? lastRun : null);
const recorder = new Recorder();
let freshName = null;
let lastWasRecord = false;

const displayName = (n) => n.trim() || 'Anonymous';

function bestOf(name) {
  return runs.reduce((m, r) => (r.name === name ? Math.max(m, r.score) : m), 0);
}

function recordRun(score, run) {
  lastWasRecord = false;
  const seconds = run ? Math.round(run.ticks / 30) : 0;
  track('run_finished', { score, seconds, reached: seconds >= 300 ? 'night' : seconds >= 180 ? 'dusk' : seconds >= 60 ? 'fury' : 'day' });
  if (score <= 0) return;
  const name = displayName(player);
  if (run) {
    lastRun = { v: VERSION, seed: run.seed, score, rle: run.rle, at: Date.now(), name, last: true };
    store.set('favicon-runner:last', lastRun);
  }
  if (run && score > (replayOf(name)?.score ?? 0)) {
    replays[name] = { v: VERSION, seed: run.seed, score, rle: run.rle, at: Date.now() };
    store.set('favicon-runner:replays', replays);
  }
  lastWasRecord = score > bestOf(displayName(player));
  if (lastWasRecord) track('personal_best', { score });
  runs.push({ name: displayName(player), score, at: Date.now() });
  if (runs.length > MAX_RUNS) runs = runs.slice(-MAX_RUNS);
  store.set('favicon-runner:runs', runs);
  freshName = displayName(player);
  renderBoard();
}

function renderBoard() {
  const byName = new Map();
  for (const r of runs) {
    const e = byName.get(r.name) ?? { name: r.name, best: 0, runs: 0, at: 0 };
    e.runs++;
    if (r.score > e.best || (r.score === e.best && r.at < e.at)) { e.best = r.score; e.at = r.at; }
    byName.set(r.name, e);
  }
  const rows = [...byName.values()].sort((a, b) => b.best - a.best || a.at - b.at).slice(0, 20);
  const me = displayName(player);
  $('board').replaceChildren(...rows.map((e, i) => {
    const li = document.createElement('li');
    if (e.name === me) li.className = 'me';
    if (e.name === freshName) li.classList.add('fresh');
    const cell = (cls, text) => {
      const span = document.createElement('span');
      span.className = cls;
      span.textContent = text;
      return span;
    };
    const who = cell('who', '');
    const dots = cell('dots', '');
    dots.setAttribute('aria-hidden', 'true');
    const flap = cell('flap', '');
    flap.title = `${e.runs} run${e.runs > 1 ? 's' : ''}`;
    flap.setAttribute('aria-label', flap.title);
    for (const d of String(e.runs)) {
      const digit = document.createElement('i');
      digit.textContent = d;
      flap.append(digit);
    }
    who.append(cell('name', e.name), flap, dots);
    const acts = cell('acts', '');
    if (replayOf(e.name)) {
      acts.append(
        iconButton(PLAY_ICON, `Watch ${e.name}'s best run`, () => playReplay(e.name)),
      );
    }
    li.append(cell('rank', `${i + 1}.`), who, cell('score', String(e.best)), acts);
    return li;
  }));
  // The last run, when it isn't already there as someone's best.
  const last = lastReplay(), best = last && replayOf(last.name);
  if (last && !(best && best.seed === last.seed && best.score === last.score)) {
    const li = document.createElement('li');
    li.className = 'last';
    const name = document.createElement('span');
    name.className = 'who';
    name.textContent = 'last run';
    const score = document.createElement('span');
    score.className = 'score';
    score.textContent = String(last.score);
    const acts = document.createElement('span');
    acts.className = 'acts';
    acts.append(iconButton(PLAY_ICON, `Watch the last run (${last.score})`, () => playReplay(last.name, last)));
    li.append(document.createElement('span'), name, score, acts);
    $('board').append(li);
  }
  $('empty').hidden = rows.length > 0;
  $('reset').hidden = rows.length === 0;
}

// ---- player form
const nameInput = $('name');
nameInput.value = player;
function setPlayer() {
  player = nameInput.value.trim().slice(0, 20);
  nameInput.value = player;
  store.set('favicon-runner:player', player);
  renderBoard();
  updateStatus(true);
}
nameInput.addEventListener('change', setPlayer);
$('player-form').addEventListener('submit', (e) => {
  e.preventDefault();
  setPlayer();
  nameInput.blur(); // hand the keyboard back to the game
});
$('reset').addEventListener('click', () => {
  if (!confirm('Clear the whole leaderboard?')) return;
  runs = [];
  replays = {};
  lastRun = null;
  store.set('favicon-runner:last', null);
  freshName = null;
  closeReplay();
  store.set('favicon-runner:runs', runs);
  store.set('favicon-runner:replays', replays);
  renderBoard();
});

// ---- input
let keys = 0, tapped = 0; // `tapped` keeps a press alive until the next tick, however short it was
const KEYMAP = { Space: JUMP, ArrowUp: JUMP, KeyW: JUMP, ArrowDown: DOWN, KeyS: DOWN };
const typing = (e) => e.target instanceof HTMLElement && e.target.closest('input, textarea, button, select');
addEventListener('keydown', (e) => {
  const bit = KEYMAP[e.code];
  if (!bit || typing(e)) return;
  keys |= bit;
  tapped |= bit;
  e.preventDefault();
});
addEventListener('keyup', (e) => { const bit = KEYMAP[e.code]; if (bit) keys &= ~bit; });

// Phones: favicons barely show there, so Play opens a full-screen game view
// where the whole screen is the controller.
// Only on a real phone or tablet: DevTools device mode fakes the user agent,
// touch, screen and window size, but not the graphics chip. A desktop GPU
// means a computer pretending to be a phone, which gets the real favicon.
const desktopGpu = (() => {
  try {
    const gl = document.createElement('canvas').getContext('webgl');
    const info = gl && gl.getExtension('WEBGL_debug_renderer_info');
    const gpu = info ? String(gl.getParameter(info.UNMASKED_RENDERER_WEBGL)) : '';
    return /nvidia|geforce|quadro|radeon|amd|intel|apple m\d|direct3d|swiftshader|llvmpipe/i.test(gpu);
  } catch { return false; }
})();
const phoneQuery = matchMedia('(pointer: coarse) and (hover: none) and (max-width: 820px)');
const arenaTitle = $('arena-title'), pad = $('pad'), arena = $('arena'), arenaImg = $('arena-screen');
let touch = false;
function updateTouch() {
  const on = phoneQuery.matches && !desktopGpu;
  if (on === touch) return;
  touch = on;
  pad.hidden = !on;
  if (!on) closeArena();
  document.body.classList.toggle('touch', on);
  updateStatus(true);
}
phoneQuery.addEventListener('change', updateTouch);
addEventListener('resize', updateTouch);

// Full-screen game view: a browser tab whose favicon is the game, the whole
// screen is the controller. After a crash it shrinks to the tab strip, over
// the page with the leaderboard and a Play again button.
function openArena() {
  arenaImg.src = icon.href;
  arena.hidden = false;
  setOver(false);
  scrollTo(0, 0);
  if (paused) pause(false);
}
function closeArena() {
  arena.hidden = true;
  setOver(false);
  document.documentElement.style.overflow = '';
}
function setOver(on) {
  clearTimeout(overTimer);
  arena.classList.toggle('over', on);
  document.body.classList.toggle('arena-over', on);
  document.documentElement.style.overflow = on || arena.hidden ? '' : 'hidden';
  keys = tapped = 0;
}
let overTimer = 0;
function crashed() { // called on every crash: show the scores once the dog has landed
  if (arena.hidden) return;
  overTimer = setTimeout(() => { if (!arena.hidden && wasm.fr_state() === DEAD) { setOver(true); scrollTo(0, 0); } }, 800);
}
pad.addEventListener('click', () => {
  pad.blur();
  const again = wasm.fr_state() === DEAD;
  openArena();
  if (again) tapped |= JUMP; // straight into a new run
});
$('arena-close').addEventListener('click', closeArena);
$('arena-close').addEventListener('touchstart', (e) => e.stopPropagation(), { passive: true });

// No zooming on the icon (Safari ignores user-scalable=no; its gestures can be refused).
for (const g of ['gesturestart', 'gesturechange']) document.addEventListener(g, (e) => { if (touch) e.preventDefault(); }, { passive: false });
document.addEventListener('touchmove', (e) => { if (touch && e.touches.length > 1) e.preventDefault(); }, { passive: false });

// Touch anywhere (or swipe up) to jump, hold to go higher; swipe down to fall faster.
let y0 = 0;
arena.addEventListener('touchstart', (e) => {
  if (e.target.closest('button') || arena.classList.contains('over')) return;
  e.preventDefault();
  if (paused) pause(false);
  y0 = e.touches[0].clientY;
  keys |= JUMP;
  tapped |= JUMP;
}, { passive: false });
arena.addEventListener('touchmove', (e) => {
  if (arena.classList.contains('over')) return;
  e.preventDefault();
  const dy = e.touches[0].clientY - y0;
  if (dy > 24) { keys = (keys & ~JUMP) | DOWN; tapped |= DOWN; }
  else if (dy < -24) keys = (keys & ~DOWN) | JUMP; // swipe back up: keep jumping
}, { passive: false });
const release = () => { keys &= ~(JUMP | DOWN); };
arena.addEventListener('touchend', release);
arena.addEventListener('touchcancel', release);

// ---- loop
wasm.fr_init((Math.random() * 2 ** 32) >>> 0);

let paused = false, last = performance.now(), acc = 0, prevState = READY;

function pause(on) {
  paused = on;
  keys = tapped = 0;
  acc = 0;
  last = performance.now();
  updateStatus(true);
}
addEventListener('blur', () => pause(true));
addEventListener('focus', () => pause(false));
document.addEventListener('visibilitychange', () => pause(document.hidden));

function frame(now) {
  requestAnimationFrame(frame);
  if (paused) return;
  acc = Math.min(acc + now - last, 250);
  last = now;
  while (acc >= TICK_MS) {
    const input = keys | tapped;
    wasm.fr_tick(input);
    tapped = 0;
    acc -= TICK_MS;
    const state = wasm.fr_state();
    const run = recorder.tick(input, state, wasm.fr_run_seed());
    if (state === DEAD && prevState !== DEAD) { recordRun(wasm.fr_score(), run); crashed(); }
    if (state === RUNNING && prevState !== RUNNING) { freshName = null; closeReplay(); renderBoard(); } // a new run: the replay panel goes
    prevState = state;
  }
  const len = wasm.fr_render();
  if (len) {
    icon.href = ascii.decode(new Uint8Array(wasm.memory.buffer, wasm.fr_url_ptr(), len));
    if (!arena.hidden) arenaImg.src = icon.href;
  }
  updateStatus();
}

let shown = '';
function updateStatus(force) {
  const state = wasm.fr_state(), score = wasm.fr_score();
  const me = displayName(player), mine = bestOf(me);
  let title, line;
  if (paused && state === RUNNING) {
    title = `${score} · paused`;
    line = `Paused at ${score}`;
  } else if (state === READY) {
    title = 'ready?';
    line = `${me}, ${touch ? "tap the icon" : "press Space"} to start`;
  } else if (state === RUNNING) {
    title = `${NEXT[wasm.fr_next_obstacle()]} ${score}`.trim();
    line = `${me}: ${score}`;
  } else {
    title = `${score} · game over`;
    line = lastWasRecord ? `New personal best, ${me}: ${score}!` : `${me}: ${score} (best ${mine}). ${touch ? "Tap" : "Space"} to retry`;
  }
  arena.classList.toggle('ready', state === READY);
  const play = state === DEAD ? 'Play again' : 'Play';
  if (pad.textContent !== play) pad.textContent = play;
  if (force || title + line !== shown) {
    shown = title + line;
    document.title = arenaTitle.textContent = title;
    $('status').textContent = line;
  }
}

// ---- replay player (64×64, in the page) and story sharing
const PLAY_ICON = '<path d="M4 2.5v11l9-5.5z"/>';
function iconButton(path, label, onClick) {
  const b = document.createElement('button');
  b.type = 'button';
  b.className = 'icon';
  b.title = label;
  b.setAttribute('aria-label', label);
  b.innerHTML = `<svg viewBox="0 0 16 16" aria-hidden="true">${path}</svg>`;
  b.addEventListener('click', (e) => { onClick(); e.currentTarget.blur(); });
  return b;
}

const urlOf = (w, len) => ascii.decode(new Uint8Array(w.memory.buffer, w.fr_url_ptr(), len));
let watching = null; // { r, raf, last, acc }
let replaySpeed = 1;  // ×1 or ×2, kept from one replay to the next
const speedBtn = $('replay-speed');
speedBtn.addEventListener('click', () => {
  replaySpeed = replaySpeed === 1 ? 2 : 1;
  speedBtn.setAttribute('aria-pressed', String(replaySpeed === 2));
});

function closeReplay() {
  if (watching) cancelAnimationFrame(watching.raf);
  watching = null;
  storyJob++;
  storyAbort?.abort();
  storyStatus.textContent = '';
  clearPreview();
  $('replay').hidden = true;
}
$('replay-close').addEventListener('click', closeReplay);

// Click the little screen to pause / resume (or to watch again once it's over).
function setPaused(on) {
  if (watching) watching.paused = on;
  $('replay-toggle').classList.toggle('paused', on);
  $('replay-toggle').setAttribute('aria-label', on ? 'Resume the replay' : 'Pause the replay');
  $('replay-toggle').title = on ? 'Resume' : 'Pause';
}
$('replay-toggle').addEventListener('click', () => {
  if (!watching) return;
  if (watching.tail >= 10) playReplay(watching.name, watching.rec);
  else setPaused(!watching.paused);
});
$('replay-again').addEventListener('click', () => watching && playReplay(watching.name, watching.rec));

/// `rec` defaults to the name's best run; the last run passes its own.
async function playReplay(name, rec = replayOf(name)) {
  if (!rec) return;
  track('replay_watched', { score: rec.score });
  closeReplay();
  const r = await replayer(module, rec);
  const w = r.w;
  watching = { name, rec, r, raf: 0, last: performance.now(), acc: 0, tail: 0, paused: false };
  setPaused(false);
  $('replay-title').textContent = `${name}'s ${rec.last ? 'last' : 'best'} run`;
  $('replay').hidden = false;
  const screen = $('replay-screen'), score = $('replay-score'), again = $('replay-again');
  again.hidden = true;
  const me = watching;
  const step = (now) => {
    if (watching !== me) return;
    if (me.paused) { me.last = now; me.raf = requestAnimationFrame(step); return; }
    me.acc = Math.min(me.acc + now - me.last, 250);
    me.last = now;
    // After the crash, play out the red flash so it ends on the knocked-out dog.
    const tick = TICK_MS / replaySpeed;
    while (me.acc >= tick && me.tail < 10) {
      if (r.done) { w.fr_tick(0); me.tail++; } else r.step();
      me.acc -= tick;
    }
    const len = w.fr_render();
    if (len) screen.src = urlOf(w, len);
    score.textContent = String(w.fr_score());
    if (me.tail >= 10) { again.hidden = false; return; }
    me.raf = requestAnimationFrame(step);
  };
  me.raf = requestAnimationFrame(step);
}

// ---- Instagram story: still picture, or video of the end of the run (×1 or ×2)
const storyStatus = $('story-status');
let storyJob = 0;

// The finished story is shown in the page first; sharing or saving is a
// separate click (which sharing needs anyway after a long encode).
const storyPreview = $('story-preview');
let previewUrl = null;
function clearPreview() {
  storyPreview.replaceChildren();
  storyPreview.hidden = true;
  if (previewUrl) URL.revokeObjectURL(previewUrl);
  previewUrl = null;
}

/// `picker` (pictures only): { moments, index, pick(i) } to choose the moment shown.
function deliver(blob, filename, picker) {
  clearPreview();
  storyStatus.textContent = '';
  previewUrl = URL.createObjectURL(blob);
  const file = new File([blob], filename, { type: blob.type });
  const data = { files: [file], title: 'Favicon Run', text: `Beat my score on Favicon Run: https://${SITE}/` };

  let media;
  if (blob.type.startsWith('video/')) {
    media = document.createElement('video');
    Object.assign(media, { src: previewUrl, controls: true, autoplay: true, muted: true, loop: true, playsInline: true });
  } else {
    media = document.createElement('img');
    media.src = previewUrl;
    media.alt = 'Story preview';
  }
  const button = (text, onClick) => {
    const b = document.createElement('button');
    b.type = 'button';
    b.textContent = text;
    b.addEventListener('click', onClick);
    return b;
  };
  const kind = blob.type.startsWith('video/') ? (filename.includes('-x2') ? 'video_x2' : 'video') : 'image';
  const save = () => {
    track('story_saved', { kind });
    const a = document.createElement('a');
    a.href = previewUrl;
    a.download = filename;
    a.click();
  };
  const btns = document.createElement('div');
  btns.className = 'replay-btns';
  if (navigator.canShare?.(data)) {
    btns.append(button('share', async () => {
      try { await navigator.share(data); track('story_shared', { kind }); } catch (e) { if (e.name !== 'AbortError') save(); }
    }));
  }
  btns.append(button('save', save), button('discard', clearPreview));
  if (picker) {
    const row = document.createElement('div');
    row.className = 'moments';
    row.setAttribute('role', 'group');
    row.setAttribute('aria-label', 'Pick the moment');
    picker.moments.forEach((m, i) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.setAttribute('aria-pressed', String(i === picker.index));
      const when = m.end ? 'crash' : `${Math.floor(m.tick / 1800)}:${String(Math.floor(m.tick / 30) % 60).padStart(2, '0')}`;
      b.title = m.end ? 'The crash' : `At ${when}, score ${m.score}`;
      const img = document.createElement('img');
      img.src = thumbnail(m);
      img.alt = '';
      const cap = document.createElement('span');
      cap.textContent = when;
      b.append(img, cap);
      b.addEventListener('click', () => { if (i !== picker.index) picker.pick(i); });
      row.append(b);
    });
    storyPreview.append(row);
  }
  storyPreview.append(media, btns);
  storyPreview.hidden = false;
  storyPreview.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
}

// One story at a time: its buttons are disabled while it's being made, and the
// replay pauses meanwhile (the encoder needs the CPU), then resumes.
let storyAbort = null;
const storyButtons = ['story-image', 'story-video', 'story-video2'].map($);
async function makeStory(kind) {
  const name = watching?.name, rec = watching?.rec;
  if (!rec || storyAbort) return;
  track('story_made', { kind: kind === 'video2' ? 'video_x2' : kind });
  const job = ++storyJob, me = watching, wasPaused = me.paused;
  const abort = storyAbort = new AbortController();
  for (const b of storyButtons) b.disabled = true;
  setPaused(true);
  clearPreview();
  storyStatus.textContent = kind === 'image' ? 'drawing…' : 'encoding 0%';
  try {
    if (kind === 'image') {
      const moments = await storyMoments(module, rec);
      const show = async (index) => {
        const blob = await storyImage(moments[index], rec, name);
        if (job === storyJob) deliver(blob, `favicon-run-${rec.score}.png`, { moments, index, pick: show });
      };
      await show(moments.length - 1); // the crash by default
      return;
    }
    const speed = kind === 'video2' ? 2 : 1;
    const blob = await storyVideo(module, rec, name, speed, (p) => {
      if (job === storyJob) storyStatus.textContent = `encoding ${Math.round(p * 100)}%`;
    }, abort.signal);
    if (job !== storyJob || abort.signal.aborted) return;
    if (!blob) { storyStatus.textContent = 'This browser cannot make videos.'; return; }
    deliver(blob, `favicon-run-${rec.score}${speed > 1 ? '-x2' : ''}.mp4`);
  } catch (e) {
    track('story_failed', { kind, error: String(e?.message || e).slice(0, 200) });
    if (job === storyJob) storyStatus.textContent = `Could not make it (${e.message}).`;
  } finally {
    if (storyAbort === abort) storyAbort = null;
    for (const b of storyButtons) b.disabled = false;
    if (watching === me && !wasPaused) setPaused(false);
  }
}
$('story-image').addEventListener('click', () => makeStory('image'));
$('story-video').addEventListener('click', () => makeStory('video'));
$('story-video2').addEventListener('click', () => makeStory('video2'));
canEncodeVideo().then((ok) => { if (!ok) for (const id of ['story-video', 'story-video2']) $(id).hidden = true; });

// Light / dark: follows the system until the ◐ switch picks one; picking the
// system's own choice again goes back to following it.
const darkQuery = matchMedia('(prefers-color-scheme: dark)');
const themeBtn = $('theme');
const isDark = () => (document.documentElement.dataset.theme || (darkQuery.matches ? 'dark' : 'light')) === 'dark';
function showTheme() {
  const dark = isDark();
  themeBtn.setAttribute('aria-label', dark ? 'Switch to light mode' : 'Switch to dark mode');
  themeBtn.title = dark ? 'Light mode' : 'Dark mode';
  for (const m of document.querySelectorAll('meta[name="theme-color"]')) m.content = dark ? '#121212' : '#ffffff';
}
themeBtn.addEventListener('click', () => {
  const want = isDark() ? 'light' : 'dark';
  const system = darkQuery.matches ? 'dark' : 'light';
  if (want === system) { delete document.documentElement.dataset.theme; store.set('favicon-runner:theme', null); }
  else { document.documentElement.dataset.theme = want; store.set('favicon-runner:theme', want); }
  themeBtn.blur();
  showTheme();
});
darkQuery.addEventListener('change', showTheme);
showTheme();

renderBoard();
updateTouch();
updateStatus(true);
requestAnimationFrame(frame);
