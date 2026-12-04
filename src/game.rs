//! Simulation and rasterisation. Integer maths only: positions are 24.8 fixed point.

use crate::sprites::{self, Sprite};
use crate::{INPUT_DOWN, INPUT_JUMP};

pub const W: usize = 16;
pub const H: usize = 16;

const FP: i32 = 256;
/// Row of the ground line; feet stand on the row above it.
const GROUND: i32 = 15;
const DOG_X: i32 = 1;

/// Gravity while rising with the button held. Falling is 1.5×, releasing early
/// cuts the jump short (3×), holding down dives (5×).
const GRAVITY: i32 = 12;
const JUMP_V: i32 = 222;
/// Ticks a press is remembered before landing, so early presses still jump.
const JUMP_BUFFER: u8 = 5;
/// Approximate airtime of a full jump, in ticks (used to space obstacles fairly).
const AIRTIME: i32 = 34;

/// Scroll speed in fixed point per tick: 0.45 px at start, 0.7 px at most.
const SPEED_START: i32 = 115;
const SPEED_MAX: i32 = 179;
/// Linear ramp that reaches SPEED_MAX after about 5 minutes of running (at 30 ticks/s).
const RAMP_TICKS: i32 = 5 * 60 * 30;
const BIRD_EXTRA_SPEED: i32 = 24;
/// Score from which birds start showing up.
const BIRDS_FROM: u32 = 80;
/// Fury mode: the superhero cape after this long. Looks only: the
/// hitbox and the rules stay the same.
pub const FURY_TICKS: u32 = 60 * 30;
/// …and the pulsing aura joins the cape after two minutes.
pub const AURA_TICKS: u32 = 120 * 30;
/// Night falls from 3 to 5 minutes; bats replace crows once it is half dark.
pub const NIGHT_FROM: u32 = 3 * 60 * 30;
pub const NIGHT_FULL: u32 = 5 * 60 * 30;
/// Bats flutter up and down between these rows (top edge): always above
/// the head of a dog standing on the ground.
const BAT_TOP_MIN: i32 = 3;
const BAT_TOP_MAX: i32 = 5;
/// Ticks to wait after a crash before a press restarts.
const RESTART_DELAY: u32 = 15;

const MAX_OBSTACLES: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum State {
    Ready = 0,
    Running = 1,
    Dead = 2,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Ground(u8),
    /// Flies above the dog's head: jumping into it is the mistake.
    Bird,
    /// Same idea at night, with an erratic flight.
    Bat,
}

#[derive(Clone, Copy)]
struct Obstacle {
    active: bool,
    kind: Kind,
    /// Left edge, fixed point.
    x: i32,
    /// Flowers only: drawn one pixel shorter.
    short: bool,
    /// Bats only: current top row.
    y: i32,
}

impl Obstacle {
    const NONE: Obstacle = Obstacle {
        active: false,
        kind: Kind::Ground(0),
        x: 0,
        short: false,
        y: 0,
    };

    fn sprite(&self, tick: u32) -> Sprite {
        match self.kind {
            Kind::Ground(i) => {
                let flower = i.wrapping_sub(sprites::FIRST_FLOWER) as usize;
                if self.short && flower < sprites::SHORT_FLOWERS.len() {
                    sprites::SHORT_FLOWERS[flower]
                } else {
                    sprites::OBSTACLES[i as usize]
                }
            }
            Kind::Bird => {
                if (tick / 6) % 2 == 0 {
                    sprites::BIRD_UP
                } else {
                    sprites::BIRD_DOWN
                }
            }
            Kind::Bat => {
                if (tick / 3) % 2 == 0 {
                    sprites::BAT_UP
                } else {
                    sprites::BAT_DOWN
                }
            }
        }
    }

    fn top(&self, sprite: Sprite) -> i32 {
        match self.kind {
            Kind::Ground(_) => GROUND - sprites::height(sprite),
            Kind::Bird => 5,
            Kind::Bat => self.y,
        }
    }
}

/// One bit per column, one word per row.
type Mask = [u32; H];

pub struct Game {
    pub fb: [u8; W * H],
    prev_fb: [u8; W * H],
    /// Palette of the last frame drawn: the sky darkens at night.
    pub palette: [[u8; 3]; sprites::PALETTE.len()],
    prev_palette: [[u8; 3]; sprites::PALETTE.len()],
    dirty: bool,

    pub state: State,
    pub score: u32,
    rng: u32,
    /// Seed of the current run: with the per-tick inputs, it is enough to replay it.
    pub run_seed: u32,
    /// Seed to use for the next run instead of a random one (replays).
    forced_seed: Option<u32>,
    tick: u32,
    run_ticks: u32,
    state_ticks: u32,
    prev_input: u32,

    /// Height above the ground and vertical speed, fixed point (up is positive).
    dog_y: i32,
    dog_vy: i32,
    jump_buffer: u8,

    speed: i32,
    next_spawn: i32,
    /// Decided one obstacle ahead, so the page can announce it before it shows up.
    next_kind: Kind,
    obstacles: [Obstacle; MAX_OBSTACLES],
    /// Background scenery, fixed point x. Each one is rare and drifts slowly.
    cloud: i32,
    rainbow: i32,
}

impl Game {
    pub const fn new() -> Self {
        Game {
            fb: [sprites::SKY; W * H],
            prev_fb: [sprites::SKY; W * H],
            palette: sprites::PALETTE,
            prev_palette: sprites::PALETTE,
            dirty: true,
            state: State::Ready,
            score: 0,
            rng: 0x9E37_79B9,
            run_seed: 0,
            forced_seed: None,
            tick: 0,
            run_ticks: 0,
            state_ticks: 0,
            prev_input: 0,
            dog_y: 0,
            dog_vy: 0,
            jump_buffer: 0,
            speed: SPEED_START,
            next_spawn: 0,
            next_kind: Kind::Ground(1),
            obstacles: [Obstacle::NONE; MAX_OBSTACLES],
            cloud: 9 * FP,
            rainbow: 100 * FP,
        }
    }

    pub fn init(&mut self, seed: u32) {
        *self = Game::new();
        self.rng = seed | 1;
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    fn rand(&mut self) -> u32 {
        // xorshift32
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    /// Replay support: the next run will use this seed.
    pub fn force_seed(&mut self, seed: u32) {
        self.forced_seed = Some(seed);
    }

    /// Every run starts from a clean world and its own seed, so that the seed
    /// plus the inputs replay it exactly.
    fn start(&mut self) {
        let seed = match self.forced_seed.take() {
            Some(s) => s,
            None => self.rand(),
        };
        let prev_input = self.prev_input;
        *self = Game::new();
        self.prev_input = prev_input;
        self.run_seed = seed;
        self.rng = seed | 1;
        self.state = State::Running;
        self.next_spawn = 10 * FP;
        self.next_kind = self.pick_kind(None);
        self.jump_buffer = JUMP_BUFFER;
    }

    pub fn tick(&mut self, input: u32) {
        let pressed = input & INPUT_JUMP != 0 && self.prev_input & INPUT_JUMP == 0;
        let held = input & INPUT_JUMP != 0;
        let down = input & INPUT_DOWN != 0;
        self.prev_input = input;
        self.tick = self.tick.wrapping_add(1);
        self.state_ticks = self.state_ticks.saturating_add(1);

        match self.state {
            State::Ready => {
                if pressed {
                    self.start();
                } else {
                    return;
                }
            }
            State::Dead => {
                if pressed && self.state_ticks > RESTART_DELAY {
                    self.start();
                } else {
                    return;
                }
            }
            State::Running => {
                if pressed {
                    self.jump_buffer = JUMP_BUFFER;
                }
            }
        }

        self.run_ticks += 1;
        self.score = self.run_ticks / 3;
        let ramp = (SPEED_MAX - SPEED_START) as i64 * self.run_ticks as i64 / RAMP_TICKS as i64;
        self.speed = (SPEED_START + ramp as i32).min(SPEED_MAX);

        // Dog physics.
        if self.dog_y == 0 && self.dog_vy == 0 && self.jump_buffer > 0 {
            self.dog_vy = JUMP_V;
            self.jump_buffer = 0;
        }
        self.jump_buffer = self.jump_buffer.saturating_sub(1);
        if self.dog_y > 0 || self.dog_vy > 0 {
            let g = if down {
                GRAVITY * 5
            } else if self.dog_vy <= 0 {
                GRAVITY * 3 / 2
            } else if held {
                GRAVITY
            } else {
                GRAVITY * 3
            };
            self.dog_y += self.dog_vy;
            self.dog_vy -= g;
            if self.dog_y <= 0 {
                self.dog_y = 0;
                self.dog_vy = 0;
            }
        }

        // World scroll. The cloud and the rainbow drift far behind, then wait
        // a long, random while off-screen before coming back.
        let night = self.night();
        self.cloud -= self.speed / 6;
        if self.cloud < -6 * FP {
            // Fewer clouds at night.
            let wait = if night > 0 {
                150 + self.rand() % 250
            } else {
                30 + self.rand() % 90
            };
            self.cloud = (W as i32 + wait as i32) * FP;
        }
        // No rainbow once dusk has started: it waits off-screen.
        if night == 0 || self.rainbow < W as i32 * FP {
            self.rainbow -= self.speed / 6;
        }
        if self.rainbow < -9 * FP {
            self.rainbow = (W as i32 + 240 + (self.rand() % 360) as i32) * FP;
        }
        let speed = self.speed;
        for i in 0..MAX_OBSTACLES {
            let o = self.obstacles[i];
            if !o.active {
                continue;
            }
            // Bats flutter: a random step up or down every few ticks.
            if o.kind == Kind::Bat && self.tick % 4 == 0 {
                let step = (self.rand() % 3) as i32 - 1;
                self.obstacles[i].y = (o.y + step).clamp(BAT_TOP_MIN, BAT_TOP_MAX);
            }
            let o = &mut self.obstacles[i];
            o.x -= match o.kind {
                Kind::Ground(_) => speed,
                _ => speed + BIRD_EXTRA_SPEED,
            };
            if o.x < -8 * FP {
                o.active = false;
            }
        }

        self.next_spawn -= self.speed;
        if self.next_spawn <= 0 {
            self.spawn();
        }

        if self.collides() {
            self.state = State::Dead;
            self.state_ticks = 0;
        }
    }

    /// Weighted draw that never repeats the previous obstacle. Poop is the rare one.
    fn pick_kind(&mut self, previous: Option<Kind>) -> Kind {
        loop {
            let kind = if self.score >= BIRDS_FROM && self.rand() % 100 < 22 {
                if self.night() >= 128 {
                    Kind::Bat
                } else {
                    Kind::Bird
                }
            } else {
                // (obstacle index, weight); the wide barrier only once things got going.
                const WEIGHTS: [(u8, u32); 5] = [(0, 1), (1, 3), (2, 2), (3, 2), (4, 3)];
                let n = if self.score >= 40 { 5 } else { 4 };
                let total: u32 = WEIGHTS[..n].iter().map(|w| w.1).sum();
                let mut roll = self.rand() % total;
                let mut pick = 0;
                for &(i, w) in &WEIGHTS[..n] {
                    if roll < w {
                        pick = i;
                        break;
                    }
                    roll -= w;
                }
                Kind::Ground(pick)
            };
            if Some(kind) != previous {
                return kind;
            }
        }
    }

    fn spawn(&mut self) {
        let kind = self.next_kind;
        self.next_kind = self.pick_kind(Some(kind));
        let short = self.rand() % 2 == 0;
        let y = BAT_TOP_MIN + (self.rand() % (BAT_TOP_MAX - BAT_TOP_MIN + 1) as u32) as i32;
        if let Some(slot) = self.obstacles.iter_mut().find(|o| !o.active) {
            *slot = Obstacle {
                active: true,
                kind,
                x: W as i32 * FP,
                short,
                y,
            };
        }
        // Leave at least one full jump (plus some room to react) between obstacles.
        let min_gap = AIRTIME * self.speed + 6 * FP;
        self.next_spawn = min_gap + (self.rand() % (14 * FP as u32)) as i32;
    }

    /// The obstacle the dog has to deal with next: the closest one not passed
    /// yet, or the one waiting to come in. 0 = none, 1 poop, 2 bush,
    /// 3 yellow flower, 4 pink flower, 5 roadworks barrier, 6 crow, 7 bat.
    pub fn next_obstacle(&self) -> u32 {
        if self.state != State::Running {
            return 0;
        }
        let ahead = self
            .obstacles
            .iter()
            .filter(|o| o.active)
            .filter(|o| {
                let s = o.sprite(self.tick);
                px(o.x) + s[0].len() as i32 > DOG_X
            })
            .min_by_key(|o| o.x)
            .map(|o| o.kind);
        match ahead.unwrap_or(self.next_kind) {
            Kind::Ground(i) => i as u32 + 1,
            Kind::Bird => 6,
            Kind::Bat => 7,
        }
    }

    fn dog_sprite(&self) -> Sprite {
        match self.state {
            State::Dead => sprites::DOG_DEAD,
            State::Ready => {
                if self.tick % 90 < 4 {
                    sprites::DOG_BLINK
                } else if (self.tick / 5) % 2 == 0 {
                    sprites::DOG_SIT_A
                } else {
                    sprites::DOG_SIT_B
                }
            }
            State::Running => {
                if self.dog_y > 0 {
                    sprites::DOG_AIR
                } else if (self.run_ticks / 4) % 2 == 0 {
                    sprites::DOG_RUN_A
                } else {
                    sprites::DOG_RUN_B
                }
            }
        }
    }

    /// How dark it is: 0 (day) to 256 (night), from 3 to 5 minutes into a run.
    /// Stays dark on the game-over screen.
    pub fn night(&self) -> i32 {
        if self.state == State::Ready || self.run_ticks <= NIGHT_FROM {
            return 0;
        }
        let t = (self.run_ticks - NIGHT_FROM).min(NIGHT_FULL - NIGHT_FROM);
        (t * 256 / (NIGHT_FULL - NIGHT_FROM)) as i32
    }

    pub fn fury(&self) -> bool {
        self.state == State::Running && self.run_ticks >= FURY_TICKS
    }

    /// What the dog looks like: the fury skin over the plain one.
    fn dog_look(&self) -> Sprite {
        if !self.fury() {
            return self.dog_sprite();
        }
        let flap = (self.tick / 3) % 2 == 0;
        match (self.dog_y > 0, flap) {
            (true, true) => sprites::FURY_AIR_A,
            (true, false) => sprites::FURY_AIR_B,
            (false, _) if (self.run_ticks / 4) % 2 == 0 => sprites::FURY_RUN_A,
            _ => sprites::FURY_RUN_B,
        }
    }

    fn dog_top(&self) -> i32 {
        GROUND - sprites::DOG_H - px(self.dog_y)
    }

    fn collides(&self) -> bool {
        let mut obstacles: Mask = [0; H];
        for o in self.obstacles.iter().filter(|o| o.active) {
            let s = o.sprite(self.tick);
            stamp(&mut obstacles, s, px(o.x), o.top(s));
        }
        let mut dog: Mask = [0; H];
        stamp(&mut dog, self.dog_sprite(), DOG_X, self.dog_top());
        obstacles.iter().zip(dog.iter()).any(|(a, b)| a & b != 0)
    }

    /// Rasterise into `fb`. Returns true when the picture differs from the last one drawn.
    pub fn draw(&mut self) -> bool {
        self.fb = [sprites::SKY; W * H];

        let night = self.night();
        self.palette = sprites::PALETTE;
        for (i, to) in [
            (sprites::SKY, sprites::NIGHT_SKY),
            (sprites::CLOUD_WHITE, sprites::NIGHT_CLOUD),
            (sprites::LINE, sprites::NIGHT_LINE),
        ] {
            let c = &mut self.palette[i as usize];
            for k in 0..3 {
                c[k] = (c[k] as i32 + (to[k] as i32 - c[k] as i32) * night / 256) as u8;
            }
        }
        // Stars come out one by one once it is getting dark, and twinkle.
        for (i, &(x, y)) in sprites::STARS.iter().enumerate() {
            let out = night > 80 + i as i32 * 40;
            let twinkle = (self.tick / 6 + i as u32 * 7) % 23 == 0;
            if out && !twinkle {
                set(&mut self.fb, x, y, sprites::STAR);
            }
        }

        blit(&mut self.fb, sprites::RAINBOW, px(self.rainbow), 1, false);
        blit(&mut self.fb, sprites::CLOUD, px(self.cloud), 3, false);

        // The ground is a single line.
        for x in 0..W as i32 {
            set(&mut self.fb, x, GROUND, sprites::LINE);
        }

        for o in self.obstacles.iter().filter(|o| o.active) {
            let s = o.sprite(self.tick);
            let (x, top) = (px(o.x), o.top(s));
            blit(&mut self.fb, s, x, top, false);
            if o.kind == Kind::Ground(sprites::POOP) {
                let (dx, dy) =
                    sprites::FLY_PATH[(self.tick / 4) as usize % sprites::FLY_PATH.len()];
                set(&mut self.fb, x + dx, top + dy, sprites::BLACK);
            }
        }

        let dead = self.state == State::Dead;
        let (sprite, top) = (self.dog_look(), self.dog_top());
        if self.fury() && self.run_ticks >= AURA_TICKS {
            // Pulsing aura: a pale glow around the dog, on the sky only so
            // obstacles stay readable. Quick pulses for the first second.
            let t = self.run_ticks - AURA_TICKS;
            let on = if t < 30 { t % 6 < 3 } else { t % 16 < 4 };
            if on {
                let mut dog: Mask = [0; H];
                stamp(&mut dog, sprite, DOG_X, top);
                for y in 0..H as i32 {
                    for x in 0..W as i32 {
                        let at = |dx: i32, dy: i32| {
                            let (xx, yy) = (x + dx, y + dy);
                            (0..W as i32).contains(&xx)
                                && (0..H as i32).contains(&yy)
                                && dog[yy as usize] >> xx & 1 != 0
                        };
                        let i = y as usize * W + x as usize;
                        let sky = matches!(self.fb[i], sprites::SKY | sprites::CLOUD_WHITE);
                        if sky && !at(0, 0) && (at(-1, 0) || at(1, 0) || at(0, -1) || at(0, 1)) {
                            self.fb[i] = sprites::GLOW;
                        }
                    }
                }
            }
        }
        blit(
            &mut self.fb,
            sprite,
            DOG_X,
            top,
            dead && self.state_ticks < 6,
        );

        let changed = self.dirty || self.fb != self.prev_fb || self.palette != self.prev_palette;
        self.prev_fb = self.fb;
        self.prev_palette = self.palette;
        self.dirty = false;
        changed
    }
}

impl Default for Game {
    fn default() -> Self {
        Self::new()
    }
}

/// Fixed point → nearest pixel.
fn px(v: i32) -> i32 {
    (v + FP / 2) >> 8
}

fn set(fb: &mut [u8; W * H], x: i32, y: i32, c: u8) {
    if (0..W as i32).contains(&x) && (0..H as i32).contains(&y) {
        fb[y as usize * W + x as usize] = c;
    }
}

/// Draw a sprite; `flash` paints every opaque pixel red.
fn blit(fb: &mut [u8; W * H], s: Sprite, x: i32, y: i32, flash: bool) {
    for (r, row) in s.iter().enumerate() {
        for (c, &ch) in row.iter().enumerate() {
            let Some(colour) = sprites::colour(ch) else {
                continue;
            };
            let colour = if flash { sprites::RED } else { colour };
            set(fb, x + c as i32, y + r as i32, colour);
        }
    }
}

fn stamp(mask: &mut Mask, s: Sprite, x: i32, y: i32) {
    for (r, row) in s.iter().enumerate() {
        let yy = y + r as i32;
        if !(0..H as i32).contains(&yy) {
            continue;
        }
        for (c, &ch) in row.iter().enumerate() {
            let xx = x + c as i32;
            if ch != b'.' && (0..W as i32).contains(&xx) {
                mask[yy as usize] |= 1 << xx;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(g: &mut Game, ticks: u32, input: u32) {
        for _ in 0..ticks {
            g.tick(input);
        }
    }

    #[test]
    fn waits_for_a_press() {
        let mut g = Game::new();
        g.init(42);
        run(&mut g, 100, 0);
        assert_eq!(g.state, State::Ready);
        g.tick(INPUT_JUMP);
        assert_eq!(g.state, State::Running);
    }

    #[test]
    fn idle_runner_eventually_crashes() {
        let mut g = Game::new();
        g.init(7);
        g.tick(INPUT_JUMP);
        run(&mut g, 2000, 0);
        assert_eq!(g.state, State::Dead);
    }

    #[test]
    fn jump_peaks_high_enough_for_the_tallest_obstacle() {
        let mut g = Game::new();
        g.init(1);
        g.tick(INPUT_JUMP);
        let mut peak = 0;
        for _ in 0..60 {
            g.tick(INPUT_JUMP);
            peak = peak.max(g.dog_y);
        }
        let tallest = sprites::OBSTACLES
            .iter()
            .map(|s| sprites::height(s))
            .max()
            .unwrap();
        assert!(px(peak) > tallest, "peak {} px", px(peak));
        assert_eq!(g.dog_y, 0, "landed");
    }

    #[test]
    fn restart_needs_a_fresh_press_after_a_delay() {
        let mut g = Game::new();
        g.init(3);
        g.tick(INPUT_JUMP);
        g.tick(0);
        while g.state == State::Running {
            g.tick(0);
        }
        g.tick(INPUT_JUMP);
        assert_eq!(g.state, State::Dead, "too early");
        run(&mut g, RESTART_DELAY, 0);
        g.tick(INPUT_JUMP);
        assert_eq!(g.state, State::Running);
        assert_eq!(g.score, 0);
    }

    /// Plays a run with a pseudo-random pilot from any state of the game and
    /// returns its seed, its inputs (from the starting press to the crash)
    /// and the final picture.
    fn play_one(g: &mut Game, pilot: &mut u32) -> (u32, Vec<u32>, u32, [u8; W * H]) {
        while g.state == State::Dead && g.state_ticks <= RESTART_DELAY {
            g.tick(0);
        }
        let mut inputs = vec![INPUT_JUMP];
        g.tick(INPUT_JUMP);
        while g.state == State::Running {
            *pilot = pilot.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let input = (*pilot >> 16) % 4;
            inputs.push(input);
            g.tick(input);
            g.draw();
        }
        (g.run_seed, inputs, g.score, g.fb)
    }

    #[test]
    fn seed_and_inputs_replay_a_run_exactly() {
        let mut live = Game::new();
        live.init(2024);
        let mut pilot = 5;
        for _ in 0..4 {
            // Later runs start from a game over, with the world in another state.
            let (seed, inputs, score, fb) = play_one(&mut live, &mut pilot);
            let mut replay = Game::new();
            replay.init(999);
            replay.force_seed(seed);
            for &i in &inputs {
                replay.tick(i);
                replay.draw();
            }
            assert_eq!(replay.state, State::Dead);
            assert_eq!((replay.score, replay.fb), (score, fb));
        }
    }

    #[test]
    fn cape_after_one_minute_aura_after_two() {
        let mut g = Game::new();
        g.init(8);
        g.tick(INPUT_JUMP);
        g.next_spawn = i32::MAX; // an empty meadow
        run(&mut g, FURY_TICKS - 2, 0);
        assert!(!g.fury());
        g.draw();
        assert!(!g.fb.contains(&sprites::RED));
        run(&mut g, 1, 0);
        assert!(g.fury());
        g.draw();
        assert!(g.fb.contains(&sprites::RED), "cape");
        assert!(!g.fb.contains(&sprites::GLOW), "no aura yet");
        run(&mut g, AURA_TICKS - FURY_TICKS, 0);
        g.draw();
        assert!(g.fb.contains(&sprites::GLOW), "aura pulse");
    }

    #[test]
    fn night_falls_from_three_to_five_minutes_and_bats_take_over() {
        let mut g = Game::new();
        g.init(21);
        g.tick(INPUT_JUMP);
        g.next_spawn = i32::MAX; // an empty meadow, to get there alive
        run(&mut g, NIGHT_FROM - 1, 0);
        g.draw();
        assert_eq!(g.night(), 0);
        assert_eq!(g.palette, sprites::PALETTE);
        assert!(!g.fb.contains(&sprites::STAR));

        run(&mut g, NIGHT_FULL - NIGHT_FROM, 0);
        g.draw();
        assert_eq!(g.night(), 256);
        assert_eq!(g.palette[sprites::SKY as usize], sprites::NIGHT_SKY);
        let stars = g.fb.iter().filter(|&&c| c == sprites::STAR).count();
        assert!(stars >= sprites::STARS.len() - 1, "{stars} stars");
        assert!(!g.fb.contains(&sprites::PASTEL_MINT), "no rainbow at night");

        g.score = 200;
        let mut bats = 0;
        for _ in 0..500 {
            match g.pick_kind(None) {
                Kind::Bird => panic!("crows are gone at night"),
                Kind::Bat => bats += 1,
                _ => {}
            }
        }
        assert!(bats > 50);

        // Bats flutter, but always above a dog standing on the ground.
        g.next_kind = Kind::Bat;
        g.spawn();
        let mut rows = [false; H];
        for _ in 0..200 {
            g.tick(0);
            for o in g.obstacles.iter().filter(|o| o.active && o.kind == Kind::Bat) {
                let s = o.sprite(g.tick);
                assert!(o.top(s) + sprites::height(s) <= GROUND - sprites::DOG_H);
                rows[o.top(s) as usize] = true;
            }
        }
        assert!(rows.iter().filter(|&&r| r).count() >= 2, "erratic flight");
    }

    #[test]
    fn never_the_same_obstacle_twice_in_a_row() {
        let mut g = Game::new();
        g.init(11);
        g.tick(INPUT_JUMP);
        g.score = 200; // unlock every kind
        let mut prev = g.next_kind;
        for _ in 0..5000 {
            let k = g.pick_kind(Some(prev));
            assert!(k != prev);
            prev = k;
        }
    }

    #[test]
    fn announces_an_obstacle_while_running() {
        let mut g = Game::new();
        g.init(2);
        assert_eq!(g.next_obstacle(), 0);
        g.tick(INPUT_JUMP);
        for _ in 0..300 {
            g.tick(0);
            if g.state != State::Running {
                break;
            }
            assert!((1..=6).contains(&g.next_obstacle()));
        }
    }

    #[test]
    fn reaches_top_speed_after_five_minutes() {
        let mut g = Game::new();
        g.init(1);
        g.tick(INPUT_JUMP);
        g.obstacles = [Obstacle::NONE; MAX_OBSTACLES];
        for _ in 0..(RAMP_TICKS - 30 * 10) {
            g.next_spawn = i32::MAX; // keep the track clear
            g.tick(0);
        }
        assert!(g.speed < SPEED_MAX, "not yet at 4:50");
        for _ in 0..30 * 10 {
            g.next_spawn = i32::MAX;
            g.tick(0);
        }
        assert_eq!(g.speed, SPEED_MAX);
    }

    #[test]
    fn draw_reports_changes_only() {
        let mut g = Game::new();
        g.init(5);
        assert!(g.draw());
        assert!(!g.draw());
        g.invalidate();
        assert!(g.draw());
    }
}
