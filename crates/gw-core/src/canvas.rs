//! The picture of the graphics modes, as the CGA has it: SCREEN 1 with 320 x 200 points in
//! four colors and SCREEN 2 with 640 x 200 in two.

use crate::font::FONT;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    pub width: u16,
    pub height: u16,
    /// PIXSIZ: bits of a point.
    pub bits: u8,
    /// The display adapter's color, 0 to 15, for each color of a point.
    pub palette: [u8; 4],
    pixels: Vec<u8>,
}

/// The colors SCREEN 1 and SCREEN 2 start with.
const PALETTE: [[u8; 4]; 2] = [[0, 11, 13, 15], [0, 15, 0, 0]];

/// Bytes of the CGA's memory: two halves, for the even and the odd rows.
pub const MEMORY: u16 = 0x4000;
const HALF: u16 = 0x2000;
const LINE: u16 = 80;

impl Canvas {
    /// `mode` is 1 or 2.
    pub fn new(mode: u8) -> Self {
        let (width, bits) = if mode == 1 { (320, 2) } else { (640, 1) };
        Canvas {
            width,
            height: 200,
            bits,
            palette: PALETTE[usize::from(mode - 1)],
            pixels: vec![0; usize::from(width) * 200],
        }
    }

    /// The highest color.
    pub fn top_color(&self) -> u8 {
        (1 << self.bits) - 1
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    fn at(&self, x: u16, y: u16) -> usize {
        usize::from(y) * usize::from(self.width) + usize::from(x)
    }

    pub fn get(&self, x: u16, y: u16) -> u8 {
        self.pixels[self.at(x, y)]
    }

    pub fn set(&mut self, x: u16, y: u16, color: u8) {
        let i = self.at(x, y);
        self.pixels[i] = color;
    }

    /// Points from `x1` to `x2`, both included.
    pub fn row(&mut self, x1: u16, x2: u16, y: u16, color: u8) {
        let (a, b) = (self.at(x1, y), self.at(x2, y));
        self.pixels[a..=b].fill(color);
    }

    // ---- text ----

    /// A character, in the highest color on color 0. Rows and columns count from 0.
    pub fn character(&mut self, row: u16, col: u16, ch: u8) {
        let color = self.top_color();
        for (y, bits) in (row * 8..).zip(FONT[usize::from(ch)]) {
            for x in 0..8 {
                let on = bits >> (7 - x) & 1;
                self.set(col * 8 + x, y, on * color);
            }
        }
    }

    /// The first character that looks like this. An empty place and an unknown picture are 0.
    pub fn recognize(&self, row: u16, col: u16) -> u8 {
        let mut seen = [0u8; 8];
        for (y, bits) in (row * 8..).zip(&mut seen) {
            for x in 0..8 {
                *bits = *bits << 1 | u8::from(self.get(col * 8 + x, y) != 0);
            }
        }
        FONT.iter().position(|f| *f == seen).unwrap_or(0) as u8
    }

    /// Copy `n` rows of text.
    pub fn copy_rows(&mut self, from: u16, to: u16, n: u16) {
        let (a, b) = (self.at(0, from * 8), self.at(0, (from + n) * 8));
        let to = self.at(0, to * 8);
        self.pixels.copy_within(a..b, to);
    }

    /// Take a row of text from another picture of the same size.
    pub fn copy_row_from(&mut self, other: &Canvas, row: u16) {
        let (a, b) = (self.at(0, row * 8), self.at(0, (row + 1) * 8));
        self.pixels[a..b].copy_from_slice(&other.pixels[a..b]);
    }

    pub fn clear_rows(&mut self, from: u16, n: u16) {
        let (a, b) = (self.at(0, from * 8), self.at(0, (from + n) * 8));
        self.pixels[a..b].fill(0);
    }

    // ---- memory ----

    /// The first point of a byte, if the byte is on the screen.
    fn place(&self, offset: u16) -> Option<usize> {
        let row = offset % HALF / LINE;
        if offset >= MEMORY || row >= 100 {
            return None;
        }
        let x = offset % HALF % LINE * (8 / u16::from(self.bits));
        Some(self.at(x, row * 2 + offset / HALF))
    }

    /// A byte as it is at B800h.
    pub fn peek(&self, offset: u16) -> u8 {
        let Some(i) = self.place(offset) else {
            return 0;
        };
        let points = &self.pixels[i..i + usize::from(8 / self.bits)];
        points.iter().fold(0, |b, p| b << self.bits | p)
    }

    pub fn poke(&mut self, offset: u16, byte: u8) {
        let Some(i) = self.place(offset) else { return };
        let (bits, top) = (self.bits, self.top_color());
        let points = &mut self.pixels[i..i + usize::from(8 / bits)];
        for (n, p) in points.iter_mut().rev().enumerate() {
            *p = byte >> (n as u8 * bits) & top;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_layout() {
        for mode in [1, 2] {
            let mut c = Canvas::new(mode);
            c.poke(0x2000 + 81, 0b1101_1000);
            assert_eq!(c.peek(0x2000 + 81), 0b1101_1000);
            let (x, color) = if mode == 1 { (4, 3) } else { (8, 1) };
            assert_eq!((c.get(x, 3), c.get(x - 1, 3)), (color, 0));
            c.poke(8191, 255);
            assert_eq!(c.peek(8191), 0);
        }
    }
}
