//! Palette and pixel art, one byte string per row. `.` is transparent;
//! every other character is a palette entry (see [`colour`]).
//!
//! Scenery is kept flat (one colour per object) so things stay readable at 16 px;
//! only the dog gets a few details.

pub type Sprite = &'static [&'static [u8]];

// Palette indices.
pub const SKY: u8 = 0;
pub const BLACK: u8 = 1;
pub const DOG: u8 = 2;
pub const LINE: u8 = 3;
pub const RED: u8 = 4;
pub const YELLOW: u8 = 5;
pub const CROW_SLATE: u8 = 6;
pub const GREY: u8 = 7;
pub const BROWN: u8 = 8;
pub const CREAM: u8 = 9;
pub const PINK: u8 = 10;
pub const CLOUD_WHITE: u8 = 11;
pub const PASTEL_PINK: u8 = 12;
pub const PASTEL_YELLOW: u8 = 13;
pub const PASTEL_MINT: u8 = 14;
pub const ORANGE: u8 = 15;
pub const FENCE: u8 = 16;
pub const GLOW: u8 = 17;
pub const BAT: u8 = 18;
pub const STAR: u8 = 19;

/// RGB for each palette index above.
pub const PALETTE: [[u8; 3]; 20] = [
    [0x8c, 0xcb, 0xf2], // sky
    [0x1b, 0x1b, 0x1f], // black
    [0xd9, 0x8a, 0x3d], // dog (tan)
    [0x2e, 0x8b, 0x3d], // ground line, bushes
    [0xf0, 0x3e, 0x3e], // red
    [0xff, 0xd2, 0x2e], // yellow
    [0x3b, 0x3e, 0x55], // crow body (slate)
    [0xb4, 0xb8, 0xc2], // light grey (barrier legs)
    [0x6e, 0x40, 0x1f], // brown
    [0xff, 0xf1, 0xd6], // cream
    [0xff, 0x5f, 0xaf], // pink
    // Scenery: soft tints, paler than the obstacles, so nobody takes them for one.
    [0xd4, 0xec, 0xfb], // cloud
    [0xf0, 0x9c, 0xc0], // rainbow pink
    [0xf4, 0xe2, 0x86], // rainbow yellow
    [0x9c, 0xe0, 0xb8], // rainbow mint
    [0xe0, 0x78, 0x26], // crow beak and feet
    [0xa8, 0x70, 0x3e], // light brown (glint on the poop)
    [0xff, 0xf3, 0x9a], // fury aura
    [0x9a, 0x86, 0xc4], // bat (lighter than the night sky)
    [0xbc, 0xba, 0xaf], // star (soft, about 70 % over the night sky)
];

pub fn colour(ch: u8) -> Option<u8> {
    Some(match ch {
        b'k' => BLACK,
        b'b' => DOG,
        b'g' => LINE,
        b'r' => RED,
        b'y' => YELLOW,
        b'a' => CROW_SLATE,
        b'o' => ORANGE,
        b'f' => FENCE,
        b's' => GREY,
        b'v' => BAT,
        b'd' => BROWN,
        b'w' => CREAM,
        b'p' => PINK,
        b'c' => CLOUD_WHITE,
        b'R' => PASTEL_PINK,
        b'Y' => PASTEL_YELLOW,
        b'M' => PASTEL_MINT,
        _ => return None,
    })
}

// ---------------------------------------------------------------- the dog
// Facing right: floppy brown ear, black eye and nose, cream belly, tail up.

pub const DOG_H: i32 = 5;

pub const DOG_RUN_A: Sprite = &[
    b"...dbk.", //
    b"b..dbbk", b".bbbbb.", b".bwwbb.", b".d...d.",
];
pub const DOG_RUN_B: Sprite = &[
    b"...dbk.", //
    b"b..dbbk", b".bbbbb.", b".bwwbb.", b"..d.d..",
];
pub const DOG_AIR: Sprite = &[
    b"...dbk.", //
    b"b..dbbk", b".bbbbb.", b".bwwbb.", b"..d.d..",
];
/// Idle frames: the tail wags, the eye blinks.
pub const DOG_SIT_A: Sprite = &[
    b"...dbk.", //
    b"b..dbbk", b".bbbbb.", b".bwwbb.", b".d..d..",
];
pub const DOG_SIT_B: Sprite = &[
    b"...dbk.", //
    b"...dbbk", b"bbbbbb.", b".bwwbb.", b".d..d..",
];
pub const DOG_BLINK: Sprite = &[
    b"...dbb.", //
    b"b..dbbk", b".bbbbb.", b".bwwbb.", b".d..d..",
];
pub const DOG_DEAD: Sprite = &[
    b"...dbr.", //
    b"...dbbk", b"bbbbbb.", b".bwwbb.", b"d....d.",
];

/// Fury mode (after a minute of running): a red superhero cape that flaps
/// in place of the tail, and a yellow emblem on the chest.
pub const FURY_RUN_A: Sprite = &[
    b"rr.dbk.", //
    b".rrdbbk", b".bbbbb.", b".byybb.", b".d...d.",
];
pub const FURY_RUN_B: Sprite = &[
    b"...dbk.", //
    b"rrrdbbk", b".bbbbb.", b".byybb.", b"..d.d..",
];
pub const FURY_AIR_A: Sprite = &[
    b"rr.dbk.", //
    b".rrdbbk", b".bbbbb.", b".byybb.", b"..d.d..",
];
pub const FURY_AIR_B: Sprite = FURY_RUN_B;

// ---------------------------------------------------------------- obstacles

pub const OBSTACLES: [Sprite; 5] = [
    // dog poop, with a lighter glint (a fly buzzes around it, see game.rs)
    &[
        b".d.", //
        b".fd", b"ddd",
    ],
    // bush on a tiny trunk
    &[
        b".ggg.", //
        b"ggggg", b"ggggg", b"..d..",
    ],
    // yellow flower
    &[
        b".y.", //
        b"yyy", b".y.", b".g.", b".g.",
    ],
    // pink flower
    &[
        b".p.", //
        b"ppp", b".p.", b".g.", b".g.",
    ],
    // roadworks barrier, like 🚧: yellow and black stripes on light grey legs
    &[
        b"ykyky", //
        b"kykyk", b"s...s", b"s...s",
    ],
];

/// Half the flowers grow one pixel shorter (same order as in OBSTACLES).
pub const SHORT_FLOWERS: [Sprite; 2] = [
    &[
        b".y.", //
        b"yyy", b".y.", b".g.",
    ],
    &[
        b".p.", //
        b"ppp", b".p.", b".g.",
    ],
];
pub const FIRST_FLOWER: u8 = 2;

/// A crow flying left: orange beak, black eye, slate body, big black wings
/// flapping, tiny orange feet.
pub const BIRD_UP: Sprite = &[
    b"....kk..", //
    b".ak.kk..",
    b"oaaaaaak",
    b"...o....",
];
pub const BIRD_DOWN: Sprite = &[
    b"........", //
    b".ak.....",
    b"oaaakkak",
    b"...okk..",
];

/// A bat (night only), wings up and down, small yellow eyes.
pub const BAT_UP: Sprite = &[
    b"v.v.v.v", //
    b"vvyvyvv", b"..vvv..",
];
pub const BAT_DOWN: Sprite = &[
    b"..v.v..", //
    b".vyvyv.", b"vv.v.vv",
];

/// Stars, top of the sky only, in the order they come out at dusk.
pub const STARS: [(i32, i32); 4] = [(12, 1), (3, 0), (8, 2), (1, 3)];

/// Night colours that the day palette fades into (sky, cloud, ground line).
pub const NIGHT_SKY: [u8; 3] = [0x1f, 0x2a, 0x5c];
pub const NIGHT_CLOUD: [u8; 3] = [0x4a, 0x56, 0x88];
pub const NIGHT_LINE: [u8; 3] = [0x1f, 0x66, 0x30];

// ---------------------------------------------------------------- scenery
// Background only: never collides.

pub const CLOUD: Sprite = &[
    b".ccc.", //
    b"ccccc",
];

pub const RAINBOW: Sprite = &[
    b"..RRRR..", //
    b".RYYYYR.",
    b"RYMMMMYR",
    b"RYM..MYR",
];

/// Where the fly over the poop sits, relative to the poop's top-left corner.
/// Decoration only: it never collides.
pub const FLY_PATH: [(i32, i32); 4] = [(1, -2), (2, -3), (3, -2), (2, -1)];
pub const POOP: u8 = 0;

pub fn height(s: Sprite) -> i32 {
    s.len() as i32
}
