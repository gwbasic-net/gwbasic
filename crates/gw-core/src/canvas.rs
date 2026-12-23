//! The picture of the graphics modes. SCREEN 1 and 2 are the CGA's, with 320 x 200 points in
//! four colors and 640 x 200 in two. SCREEN 7, 8 and 9 are the EGA's: 320 x 200, 640 x 200 and
//! 640 x 350 in sixteen colors, with several pages and a memory of four planes.

use crate::font::FONT;
use crate::font14::TALL;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    /// 1, 2, 7, 8 or 9
    pub mode: u8,
    pub width: u16,
    pub height: u16,
    /// PIXSIZ: bits of a point.
    pub bits: u8,
    /// The color for each color of a point: 0 to 15, or 0 to 63 in SCREEN 9.
    pub palette: [u8; 16],
    /// The color of text.
    pub ink: u8,
    /// What goes into the EGA's registers for POKE and PEEK: the planes a byte is written to,
    /// and the one that is read.
    pub write_planes: u8,
    pub read_plane: u8,
    pages: Vec<Vec<u8>>,
    active: usize,
    visible: usize,
}

/// The colors SCREEN 1 and SCREEN 2 start with.
const CGA_1: [u8; 16] = [0, 11, 13, 15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const CGA_2: [u8; 16] = [0, 15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const SIXTEEN: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// The same sixteen, out of the 64 of SCREEN 9.
const OF_64: [u8; 16] = [0, 1, 2, 3, 4, 5, 20, 7, 56, 57, 58, 59, 60, 61, 62, 63];

/// The PC's sixteen colors.
pub const COLORS: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xAA5500, 0xAAAAAA, 0x555555,
    0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

/// Bytes of the CGA's memory: two halves, for the even and the odd rows.
pub const MEMORY: u16 = 0x4000;
const HALF: u16 = 0x2000;
const LINE: u16 = 80;

/// How many pages SCREEN has, on an EGA with 256K.
pub fn pages(mode: u8, columns: u8) -> u8 {
    match (mode, columns) {
        (0, 40) | (7, _) => 8,
        (0, _) | (8, _) => 4,
        (9, _) => 2,
        _ => 1,
    }
}

impl Canvas {
    /// `mode` is 1, 2, 7, 8 or 9.
    pub fn new(mode: u8) -> Self {
        let (width, height, bits) = match mode {
            1 => (320, 200, 2),
            2 => (640, 200, 1),
            7 => (320, 200, 4),
            8 => (640, 200, 4),
            _ => (640, 350, 4),
        };
        // An EGA's page is longer than what is seen of it.
        let points = match mode {
            1 | 2 => usize::from(width) * usize::from(height),
            _ => 0x10000 * 8 / usize::from(pages(mode, 0)),
        };
        let page = vec![0; points];
        Canvas {
            mode,
            width,
            height,
            bits,
            palette: Self::first_palette(mode),
            ink: (1 << bits) - 1,
            write_planes: 15,
            read_plane: 0,
            pages: vec![page; pages(mode, 0).into()],
            active: 0,
            visible: 0,
        }
    }

    /// The palette SCREEN starts with.
    pub fn first_palette(mode: u8) -> [u8; 16] {
        match mode {
            1 => CGA_1,
            2 => CGA_2,
            9 => OF_64,
            _ => SIXTEEN,
        }
    }

    pub fn is_ega(&self) -> bool {
        self.mode > 2
    }

    /// The highest color.
    pub fn top_color(&self) -> u8 {
        (1 << self.bits) - 1
    }

    /// Red, green and blue of a color of a point.
    pub fn rgb(&self, color: u8) -> u32 {
        let c = self.palette[usize::from(color & 15)];
        if self.mode != 9 {
            return COLORS[usize::from(c & 15)];
        }
        // Bits 0 to 2 are two thirds of blue, green and red, and 3 to 5 the other third.
        (0..3).fold(0, |rgb, n| {
            let part = u32::from(c >> n & 1) * 0xAA + u32::from(c >> (n + 3) & 1) * 0x55;
            rgb | part << (8 * n)
        })
    }

    // ---- pages ----

    /// The page that is drawn on and the one that is seen.
    pub fn set_pages(&mut self, active: u8, visible: u8) {
        (self.active, self.visible) = (active.into(), visible.into());
    }

    pub fn copy_page(&mut self, from: u8, to: u8) {
        self.pages[usize::from(to)] = self.pages[usize::from(from)].clone();
    }

    /// The points of the page that is seen.
    pub fn seen(&self) -> &[u8] {
        &self.pages[self.visible][..usize::from(self.width) * usize::from(self.height)]
    }

    /// What is drawn is seen.
    pub fn in_view(&self) -> bool {
        self.active == self.visible
    }

    fn pixels(&self) -> &Vec<u8> {
        &self.pages[self.active]
    }

    fn pixels_mut(&mut self) -> &mut Vec<u8> {
        &mut self.pages[self.active]
    }

    // ---- points ----

    fn at(&self, x: u16, y: u16) -> usize {
        usize::from(y) * usize::from(self.width) + usize::from(x)
    }

    pub fn get(&self, x: u16, y: u16) -> u8 {
        self.pixels()[self.at(x, y)]
    }

    pub fn set(&mut self, x: u16, y: u16, color: u8) {
        let i = self.at(x, y);
        self.pixels_mut()[i] = color;
    }

    /// Many statements leave the EGA with all planes on for POKE.
    pub fn all_planes(&mut self) {
        self.write_planes = 15;
    }

    /// Points from `x1` to `x2`, both included.
    pub fn row(&mut self, x1: u16, x2: u16, y: u16, color: u8) {
        self.all_planes();
        let (a, b) = (self.at(x1, y), self.at(x2, y));
        self.pixels_mut()[a..=b].fill(color);
    }

    // ---- text ----

    /// Rows of points in a character.
    pub fn cell_height(&self) -> u16 {
        if self.mode == 9 {
            14
        } else {
            8
        }
    }

    fn glyph(&self, ch: u8) -> &'static [u8] {
        if self.mode == 9 {
            &TALL[usize::from(ch)]
        } else {
            &FONT[usize::from(ch)]
        }
    }

    /// A character on color 0. Rows and columns count from 0.
    pub fn character(&mut self, row: u16, col: u16, ch: u8, ink: u8) {
        self.all_planes();
        for (y, bits) in (row * self.cell_height()..).zip(self.glyph(ch)) {
            for x in 0..8 {
                let on = bits >> (7 - x) & 1;
                self.set(col * 8 + x, y, on * ink);
            }
        }
    }

    /// The first character that looks like this. An empty place and an unknown picture are 0.
    pub fn recognize(&self, row: u16, col: u16) -> u8 {
        let height = self.cell_height();
        let seen: Vec<u8> = (row * height..(row + 1) * height)
            .map(|y| {
                (0..8).fold(0, |bits, x| {
                    bits << 1 | u8::from(self.get(col * 8 + x, y) != 0)
                })
            })
            .collect();
        (0..=255).find(|c| *self.glyph(*c) == seen).unwrap_or(0)
    }

    /// Where a row of text starts.
    fn text_at(&self, row: u16) -> usize {
        self.at(0, row * self.cell_height())
    }

    /// Copy `n` rows of text.
    pub fn copy_rows(&mut self, from: u16, to: u16, n: u16) {
        let (a, b) = (self.text_at(from), self.text_at(from + n));
        let to = self.text_at(to);
        self.pixels_mut().copy_within(a..b, to);
    }

    /// Take a row of text from another picture of the same size.
    pub fn copy_row_from(&mut self, other: &Canvas, row: u16) {
        let (a, b) = (self.text_at(row), self.text_at(row + 1));
        self.pixels_mut()[a..b].copy_from_slice(&other.pixels()[a..b]);
    }

    pub fn clear_rows(&mut self, from: u16, n: u16) {
        self.all_planes();
        let (a, b) = (self.text_at(from), self.text_at(from + n));
        self.pixels_mut()[a..b].fill(0);
    }

    // ---- memory ----

    /// The first point of a byte, if the byte is on the screen.
    fn place(&self, offset: u16) -> Option<usize> {
        let row = offset % HALF / LINE;
        if self.is_ega() || offset >= MEMORY || row >= 100 {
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
        let points = &self.pixels()[i..i + usize::from(8 / self.bits)];
        points.iter().fold(0, |b, p| b << self.bits | p)
    }

    pub fn poke(&mut self, offset: u16, byte: u8) {
        let Some(i) = self.place(offset) else { return };
        let (bits, top) = (self.bits, self.top_color());
        let points = &mut self.pixels_mut()[i..i + usize::from(8 / bits)];
        for (n, p) in points.iter_mut().rev().enumerate() {
            *p = byte >> (n as u8 * bits) & top;
        }
    }

    /// The page and the first of the 8 points of a byte at A000h.
    fn plane_place(&self, offset: u16) -> Option<(usize, usize)> {
        if !self.is_ega() {
            return None;
        }
        let page = 0x10000 / self.pages.len().max(1);
        // SCREEN 8's four pages are 16K each, SCREEN 7's eight 8K, SCREEN 9's two 32K.
        let (n, offset) = (usize::from(offset) / page, usize::from(offset) % page);
        Some((n, offset * 8))
    }

    /// A byte of the EGA's memory: 8 points in one of the planes.
    pub fn peek_plane(&self, offset: u16) -> u8 {
        let Some((page, i)) = self.plane_place(offset) else {
            return 0;
        };
        let points = &self.pages[page][i..i + 8];
        points
            .iter()
            .fold(0, |b, p| b << 1 | p >> self.read_plane & 1)
    }

    pub fn poke_plane(&mut self, offset: u16, byte: u8) {
        let Some((page, i)) = self.plane_place(offset) else {
            return;
        };
        let planes = self.write_planes;
        for (n, p) in self.pages[page][i..i + 8].iter_mut().enumerate() {
            let on = (byte >> (7 - n) & 1) * planes;
            *p = *p & !planes | on;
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

    #[test]
    fn planes() {
        for (mode, page) in [(7, 0x2000), (8, 0x4000), (9, 0x8000)] {
            let mut c = Canvas::new(mode);
            c.set_pages(1, 0);
            c.write_planes = 0b1010;
            c.poke_plane(page, 0x81);
            assert_eq!((c.get(0, 0), c.get(1, 0), c.get(7, 0)), (10, 0, 10));
            assert_eq!(c.peek_plane(page), 0);
            c.read_plane = 3;
            assert_eq!(c.peek_plane(page), 0x81);
            assert!(!c.in_view() && c.seen().iter().all(|p| *p == 0));
            c.copy_page(1, 0);
            assert_eq!(c.seen()[0], 10);
            // Behind the last row there is memory, but no picture.
            c.poke_plane(page - 1, 255);
            assert_eq!(c.peek_plane(page - 1), 255);
            assert!(c.seen()[1..7].iter().all(|p| *p == 0));
        }
    }

    #[test]
    fn colors() {
        let ega = Canvas::new(9);
        for n in 0..16 {
            assert_eq!(ega.rgb(n), COLORS[usize::from(n)]);
        }
    }
}
