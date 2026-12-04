//! Favicon Run — an endless runner rendered straight into the tab's favicon.
//!
//! Everything heavy lives here, in `no_std` Rust compiled to WebAssembly:
//! game simulation, 16×16 framebuffer, PNG encoder (zlib + fixed-Huffman deflate)
//! and base64. JavaScript only forwards input and copies the data URL into
//! `<link rel="icon">`.
//!
//! The ABI is a handful of `extern "C"` functions over linear memory; no
//! allocator, no bindgen.

#![cfg_attr(target_arch = "wasm32", no_std)]

mod game;
mod png;
mod sprites;

use game::Game;
use png::Encoder;

static mut GAME: Game = Game::new();
static mut ENCODER: Encoder = Encoder::new();

// Single-threaded wasm: these statics are only ever touched from the exported
// functions below, one call at a time.
fn game() -> &'static mut Game {
    unsafe { &mut *(&raw mut GAME) }
}
fn encoder() -> &'static mut Encoder {
    unsafe { &mut *(&raw mut ENCODER) }
}

/// Input bits accepted by [`fr_tick`].
pub const INPUT_JUMP: u32 = 1;
pub const INPUT_DOWN: u32 = 2;

/// Reset everything. `seed` feeds the obstacle RNG.
#[unsafe(no_mangle)]
pub extern "C" fn fr_init(seed: u32) {
    game().init(seed);
}

/// Advance the simulation by one fixed step (1/30 s) with the given input bits.
#[unsafe(no_mangle)]
pub extern "C" fn fr_tick(input: u32) {
    game().tick(input);
}

/// Draw the current frame. Returns the length of the new `data:image/png;base64,…`
/// URL at [`fr_url_ptr`], or 0 when the picture did not change since last time.
#[unsafe(no_mangle)]
pub extern "C" fn fr_render() -> u32 {
    let g = game();
    if !g.draw() {
        return 0;
    }
    encoder().encode(&g.fb, &g.palette) as u32
}

/// Force the next [`fr_render`] to emit a frame even if nothing moved.
#[unsafe(no_mangle)]
pub extern "C" fn fr_invalidate() {
    game().invalidate();
}

#[unsafe(no_mangle)]
pub extern "C" fn fr_url_ptr() -> *const u8 {
    encoder().url_ptr()
}

/// 16×16 palette indices of the last drawn frame (used by the test harness).
#[unsafe(no_mangle)]
pub extern "C" fn fr_fb_ptr() -> *const u8 {
    game().fb.as_ptr()
}

/// 0 = waiting to start, 1 = running, 2 = game over.
#[unsafe(no_mangle)]
pub extern "C" fn fr_state() -> u32 {
    game().state as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn fr_score() -> u32 {
    game().score
}

/// Next obstacle the dog will meet: 0 none, 1 poop, 2 bush, 3 yellow flower,
/// 4 pink flower, 5 roadworks barrier, 6 crow, 7 bat.
#[unsafe(no_mangle)]
pub extern "C" fn fr_next_obstacle() -> u32 {
    game().next_obstacle()
}

/// Seed of the current (or last) run. With the input of every tick from the
/// starting press, it replays the run exactly.
#[unsafe(no_mangle)]
pub extern "C" fn fr_run_seed() -> u32 {
    game().run_seed
}

/// Make the next run use `seed` (to replay a recorded run).
#[unsafe(no_mangle)]
pub extern "C" fn fr_force_seed(seed: u32) {
    game().force_seed(seed);
}

/// Bumped whenever the rules change, since old replays would no longer
/// play out the same way.
#[unsafe(no_mangle)]
pub extern "C" fn fr_version() -> u32 {
    2
}

/// RGB triplets, one per palette index, of the last frame drawn (the sky
/// darkens at night).
#[unsafe(no_mangle)]
pub extern "C" fn fr_palette_ptr() -> *const u8 {
    game().palette.as_ptr() as *const u8
}

#[unsafe(no_mangle)]
pub extern "C" fn fr_palette_len() -> u32 {
    game().palette.len() as u32
}

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}
