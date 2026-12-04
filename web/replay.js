// Replays: the game is deterministic, so a run is just its seed plus the input
// bits of every tick, from the press that started it to the crash.
// Inputs are run-length encoded as "<letter><count>" pairs (a = 0, b = 1, …),
// which keeps a 5-minute run to a few kilobytes.

export function encodeInputs(inputs) {
  let out = '';
  for (let i = 0; i < inputs.length;) {
    let j = i;
    while (j < inputs.length && inputs[j] === inputs[i]) j++;
    out += String.fromCharCode(97 + inputs[i]) + (j - i);
    i = j;
  }
  return out;
}

export function decodeInputs(rle) {
  const inputs = [];
  for (const [, ch, n] of rle.matchAll(/([a-d])(\d+)/g)) {
    for (let k = 0; k < +n; k++) inputs.push(ch.charCodeAt(0) - 97);
  }
  return inputs;
}

/// Records the run in progress on a live instance; call after every fr_tick.
export class Recorder {
  constructor() { this.inputs = null; this.prev = 0; }
  tick(input, state, seed) {
    if (state === 1 && this.prev !== 1) this.inputs = [input]; // this tick started a run
    else if (this.inputs && this.prev === 1) this.inputs.push(input);
    this.prev = state;
    if (state === 2 && this.inputs && this.inputs.length) {
      const done = { seed: seed >>> 0, rle: encodeInputs(this.inputs), ticks: this.inputs.length };
      this.inputs = null;
      return done; // the run just ended
    }
    return null;
  }
}

/// A fresh instance positioned at the start of a recorded run.
export async function replayer(module, replay) {
  const { exports: w } = await WebAssembly.instantiate(module);
  w.fr_init(1);
  w.fr_force_seed(replay.seed);
  const inputs = decodeInputs(replay.rle);
  let i = 0;
  return {
    w,
    get done() { return i >= inputs.length; },
    get length() { return inputs.length; },
    get index() { return i; },
    /// Plays silently up to tick `n` (no rendering, so it is instant).
    skipTo(n) { while (i < n && i < inputs.length) w.fr_tick(inputs[i++]); },
    get progress() { return inputs.length ? i / inputs.length : 1; },
    step() { if (i < inputs.length) w.fr_tick(inputs[i++]); },
    toEnd() { while (i < inputs.length) w.fr_tick(inputs[i++]); },
  };
}
