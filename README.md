# Favicon Run

An endless runner you play **inside the browser tab's favicon**. A little dog runs under a clear sky, jumping over dog poop, bushes, flowers and roadworks barriers and ducking under crows, on a 16×16 grid, 30 times per second. Survive a minute and the dog goes into **fury mode** with a red superhero cape; after two minutes a pulsing glow joins in (looks only, the rules stay the same). From three to five minutes night falls: the sky darkens, rainbows go away, clouds get rare, stars come out, and bats with an erratic flight take over from the crows.

**Play: https://faviconrun.com**

| Key | Action |
| --- | --- |
| `Space` / `↑` | jump (hold to jump higher) |
| `↓` | fall faster |

The page itself never shows the game: it only holds a **leaderboard**. Type your first name before playing so several people can take turns on the same computer; scores are kept in the browser's `localStorage`. The current score shows in the tab title, and the game pauses when the tab loses focus.

Each name's **best run is kept as a replay**: the game is deterministic, so a run is stored as its seed plus the input of every tick (run-length encoded, a few KB at most). From the leaderboard you can **watch it** at 64×64 in the page and, from there, **share it** as an Instagram story (1080×1920): a picture of one of four moments of the run, or an H.264 MP4 of the end of the run up to the crash, at most 30 s, at normal or double speed. The video is encoded in the browser with WebCodecs, faster than real time, and packed by a small hand-written MP4 writer (`web/story.js`).

## How it works

All the work happens in **`no_std` Rust compiled to WebAssembly**: no dependencies, no allocator, no wasm-bindgen, about 14 KB of wasm.

- **Simulation** in integer maths (24.8 fixed point) with a fixed 1/30 s timestep, and pixel-perfect collisions using bitmasks.
- **Rendering** into a 16×16 byte framebuffer of indices into a small flat palette.
- **Hand-written PNG encoder**: 8-bit indexed PNG, zlib with a single fixed-Huffman deflate block, and an LZ77 matcher tuned for upscaled pixel art (distances 1, 2, one row and two rows). A 32×32 frame weighs about 170 bytes.
- **Base64** straight into a ready-to-use data URL in linear memory.

On the JS side, `web/main.js` forwards input, calls `fr_tick` / `fr_render`, copies the data URL into `<link rel="icon">` and keeps the leaderboard. A frame is only re-encoded when at least one pixel changed.

```
src/
  lib.rs      exported ABI (fr_init, fr_tick, fr_render, fr_url_ptr, …)
  game.rs     simulation, collisions, rendering
  png.rs      PNG + zlib/deflate + CRC32/Adler-32 + base64
  sprites.rs  pixel art
web/          leaderboard page, JS glue, replays (replay.js), stories (story.js)
scripts/
  build.sh    cargo build → web/favicon_run.wasm (+ wasm-opt if available)
  verify.mjs  decodes every frame with zlib and compares it to the framebuffer,
              checks that a simple bot survives 2 minutes on 10 seeds,
              and that recorded runs replay identically
```

## Development

```bash
rustup target add wasm32-unknown-unknown
cargo test
scripts/build.sh
node scripts/verify.mjs
python3 -m http.server -d web 8000   # then open http://localhost:8000
```

## Browser support

Animated favicons work in desktop Chrome, Edge and Firefox. Phones barely show the favicon, so on phones a Play button opens a full-screen game view, where a tap anywhere jumps (hold to go higher) and a swipe down falls faster.

Inspired by [js-png-draw](https://github.com/alumbo/js-png-draw).
