//! Minimal PNG encoder: 8-bit indexed colour, zlib stream with a single
//! fixed-Huffman deflate block, LZ77 tuned for pixel art, then base64 into a
//! ready-to-use data URL. No allocation: everything lands in fixed buffers.

use crate::game::{H, W};
use crate::sprites::PALETTE;

pub type Palette = [[u8; 3]; PALETTE.len()];

/// Each logical pixel becomes SCALE×SCALE output pixels (crisp on HiDPI tabs).
pub const SCALE: usize = 2;
pub const OUT_W: usize = W * SCALE;
pub const OUT_H: usize = H * SCALE;

const STRIDE: usize = OUT_W + 1; // filter byte + pixels
const RAW_LEN: usize = STRIDE * OUT_H;
// Worst case: every byte a 9-bit literal + headers. Comfortably below these.
const PNG_CAP: usize = 2048;
const URL_PREFIX: &[u8] = b"data:image/png;base64,";
const URL_CAP: usize = URL_PREFIX.len() + PNG_CAP.div_ceil(3) * 4;

pub struct Encoder {
    raw: [u8; RAW_LEN],
    png: [u8; PNG_CAP],
    url: [u8; URL_CAP],
}

impl Encoder {
    pub const fn new() -> Self {
        Encoder {
            raw: [0; RAW_LEN],
            png: [0; PNG_CAP],
            url: [0; URL_CAP],
        }
    }

    pub fn url_ptr(&self) -> *const u8 {
        self.url.as_ptr()
    }

    #[cfg(test)]
    fn png_bytes(&mut self, fb: &[u8; W * H]) -> &[u8] {
        let n = self.encode_png(fb, &PALETTE);
        &self.png[..n]
    }

    /// Encode `fb` and return the length of the data URL.
    pub fn encode(&mut self, fb: &[u8; W * H], palette: &Palette) -> usize {
        let n = self.encode_png(fb, palette);
        self.url[..URL_PREFIX.len()].copy_from_slice(URL_PREFIX);
        URL_PREFIX.len() + base64(&self.png[..n], &mut self.url[URL_PREFIX.len()..])
    }

    fn encode_png(&mut self, fb: &[u8; W * H], palette: &Palette) -> usize {
        for y in 0..OUT_H {
            let row = &mut self.raw[y * STRIDE..(y + 1) * STRIDE];
            row[0] = 0; // filter: none
            for x in 0..OUT_W {
                row[1 + x] = fb[(y / SCALE) * W + x / SCALE];
            }
        }

        let mut out = Buf {
            b: &mut self.png,
            n: 0,
        };
        out.extend(&[0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n']);
        chunk(&mut out, b"IHDR", |o| {
            o.be32(OUT_W as u32);
            o.be32(OUT_H as u32);
            o.extend(&[8, 3, 0, 0, 0]); // 8-bit, indexed, deflate, no filter, no interlace
        });
        chunk(&mut out, b"PLTE", |o| {
            for c in palette.iter() {
                o.extend(c);
            }
        });
        let raw = &self.raw;
        chunk(&mut out, b"IDAT", |o| zlib(raw, o));
        chunk(&mut out, b"IEND", |_| {});
        out.n
    }
}

impl Default for Encoder {
    fn default() -> Self {
        Self::new()
    }
}

struct Buf<'a> {
    b: &'a mut [u8],
    n: usize,
}

impl Buf<'_> {
    fn push(&mut self, v: u8) {
        if let Some(slot) = self.b.get_mut(self.n) {
            *slot = v;
            self.n += 1;
        }
    }
    fn extend(&mut self, s: &[u8]) {
        for &v in s {
            self.push(v);
        }
    }
    fn be32(&mut self, v: u32) {
        self.extend(&v.to_be_bytes());
    }
}

fn chunk(out: &mut Buf, ty: &[u8; 4], body: impl FnOnce(&mut Buf)) {
    let start = out.n;
    out.be32(0); // length, patched below
    out.extend(ty);
    body(out);
    let len = (out.n - start - 8) as u32;
    out.b[start..start + 4].copy_from_slice(&len.to_be_bytes());
    let crc = crc32(&out.b[start + 4..out.n]);
    out.be32(crc);
}

// ---------------------------------------------------------------- checksums

const CRC_TABLE: [u32; 256] = {
    let mut t = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        t[n] = c;
        n += 1;
    }
    t
};

pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, &b| {
        CRC_TABLE[((c ^ b as u32) & 0xff) as usize] ^ (c >> 8)
    })
}

pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &d in data {
        a = (a + d as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

// ---------------------------------------------------------------- deflate

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

const MIN_MATCH: usize = 3;
const MAX_MATCH: usize = 258;

/// Deflate bits are packed LSB first; Huffman codes are sent MSB first.
struct Bits<'a, 'b> {
    out: &'a mut Buf<'b>,
    acc: u32,
    n: u32,
}

impl Bits<'_, '_> {
    fn put(&mut self, v: u32, n: u32) {
        self.acc |= v << self.n;
        self.n += n;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    fn code(&mut self, code: u32, len: u32) {
        self.put(code.reverse_bits() >> (32 - len), len);
    }
    /// Fixed Huffman literal/length alphabet (RFC 1951 §3.2.6).
    fn symbol(&mut self, sym: u32) {
        match sym {
            0..=143 => self.code(0x30 + sym, 8),
            144..=255 => self.code(0x190 + sym - 144, 9),
            256..=279 => self.code(sym - 256, 7),
            _ => self.code(0xC0 + sym - 280, 8),
        }
    }
    fn flush(&mut self) {
        if self.n > 0 {
            self.out.push(self.acc as u8);
            self.acc = 0;
            self.n = 0;
        }
    }
}

fn bucket(table: &[u16], v: usize) -> usize {
    table.iter().rposition(|&b| b as usize <= v).unwrap_or(0)
}

/// zlib wrapper around one fixed-Huffman block. Match candidates are the
/// distances that pay off on upscaled pixel art: the previous byte (horizontal
/// runs), the previous pixel block, and one/two scanlines up (repeated rows).
fn zlib(data: &[u8], out: &mut Buf) {
    out.extend(&[0x78, 0x01]);
    let mut bits = Bits { out, acc: 0, n: 0 };
    bits.put(1, 1); // BFINAL
    bits.put(1, 2); // BTYPE = fixed Huffman

    const CANDIDATES: [usize; 4] = [1, SCALE, STRIDE, STRIDE * SCALE];
    let mut i = 0;
    while i < data.len() {
        let (mut best_len, mut best_dist) = (0, 0);
        for &d in CANDIDATES.iter() {
            if d > i {
                continue;
            }
            let mut l = 0;
            while l < MAX_MATCH && i + l < data.len() && data[i + l] == data[i + l - d] {
                l += 1;
            }
            if l > best_len {
                best_len = l;
                best_dist = d;
            }
        }
        if best_len >= MIN_MATCH {
            let li = bucket(&LEN_BASE, best_len);
            bits.symbol(257 + li as u32);
            bits.put(
                (best_len - LEN_BASE[li] as usize) as u32,
                LEN_EXTRA[li] as u32,
            );
            let di = bucket(&DIST_BASE, best_dist);
            bits.code(di as u32, 5);
            bits.put(
                (best_dist - DIST_BASE[di] as usize) as u32,
                DIST_EXTRA[di] as u32,
            );
            i += best_len;
        } else {
            bits.symbol(data[i] as u32);
            i += 1;
        }
    }
    bits.symbol(256); // end of block
    bits.flush();
    out.be32(adler32(data));
}

// ---------------------------------------------------------------- base64

fn base64(src: &[u8], dst: &mut [u8]) -> usize {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut n = 0;
    for c in src.chunks(3) {
        let v = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        dst[n] = ABC[(v >> 18) as usize & 63];
        dst[n + 1] = ABC[(v >> 12) as usize & 63];
        dst[n + 2] = if c.len() > 1 {
            ABC[(v >> 6) as usize & 63]
        } else {
            b'='
        };
        dst[n + 3] = if c.len() > 2 {
            ABC[v as usize & 63]
        } else {
            b'='
        };
        n += 4;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksums_match_reference_vectors() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn base64_pads() {
        let mut d = [0u8; 8];
        let n = base64(b"Ma", &mut d);
        assert_eq!(&d[..n], b"TWE=");
        let n = base64(b"Man", &mut d);
        assert_eq!(&d[..n], b"TWFu");
    }

    #[test]
    fn frames_fit_with_room_to_spare() {
        // A noisy frame is the worst case for the matcher.
        let mut fb = [0u8; W * H];
        let mut x = 12345u32;
        for p in fb.iter_mut() {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
            *p = ((x >> 16) % PALETTE.len() as u32) as u8;
        }
        let mut e = Encoder::new();
        let len = e.png_bytes(&fb).len();
        assert!(len < PNG_CAP - 64, "{len}");
        assert!(e.encode(&fb, &PALETTE) <= URL_CAP);
    }
}
