//! The picture of a graphics mode, and how it is scaled into a window.

use gw_core::screen::Screen;

/// The PC's sixteen colors.
const COLORS: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xAA5500, 0xAAAAAA, 0x555555,
    0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    width: usize,
    height: usize,
    points: Vec<u8>,
    colors: [u32; 4],
}

impl Picture {
    /// None in text mode.
    pub fn of(screen: &Screen) -> Option<Self> {
        let c = screen.canvas.as_ref()?;
        let mut p = Picture {
            width: c.width.into(),
            height: c.height.into(),
            points: c.pixels().to_vec(),
            colors: c.palette.map(|n| COLORS[usize::from(n & 15)]),
        };
        if screen.typing {
            // The cursor is a block, or the lower half of one when inserting.
            let (row, col) = (usize::from(screen.row() - 1), usize::from(screen.col() - 1));
            for y in if screen.insert { 4..8 } else { 0..8 } {
                let start = (row * 8 + y) * p.width + col * 8;
                for point in &mut p.points[start..start + 8] {
                    *point ^= c.top_color();
                }
            }
        }
        Some(p)
    }

    /// Fill a window with it, 4 to 3 as on the PC's monitor, with black around it.
    pub fn scale(&self, to: &mut [u32], width: usize, height: usize) {
        to.fill(0);
        let (w, h) = if width * 3 > height * 4 {
            (height * 4 / 3, height)
        } else {
            (width, width * 3 / 4)
        };
        if w == 0 || h == 0 {
            return;
        }
        let (left, top) = ((width - w) / 2, (height - h) / 2);
        for y in 0..h {
            let from = &self.points[y * self.height / h * self.width..][..self.width];
            let row = &mut to[(top + y) * width + left..][..w];
            for (x, p) in row.iter_mut().enumerate() {
                *p = self.colors[usize::from(from[x * self.width / w])];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gw_core::canvas::Canvas;

    #[test]
    fn scaled_with_borders() {
        let mut screen = Screen::new(40);
        assert_eq!(Picture::of(&screen), None);
        let mut canvas = Canvas::new(1);
        canvas.set(0, 0, 1);
        canvas.set(319, 199, 2);
        screen.canvas = Some(canvas);
        let p = Picture::of(&screen).unwrap();
        // Wider than 4 to 3, so there is black at the sides.
        let mut to = vec![1; 1000 * 600];
        p.scale(&mut to, 1000, 600);
        assert_eq!(
            (to[99], to[100], to[102], to[103]),
            (0, 0x55FFFF, 0x55FFFF, 0)
        );
        assert_eq!(to[1000 * 600 - 101], 0xFF55FF);
        assert_eq!(to[1000 * 600 - 100], 0);
        // Smaller than the picture, and nothing at all.
        p.scale(&mut to[..100 * 90], 100, 90);
        p.scale(&mut [], 0, 0);
    }

    #[test]
    fn cursor_while_typing() {
        let mut screen = Screen::new(80);
        screen.canvas = Some(Canvas::new(2));
        screen.typing = true;
        screen.locate(2, 3);
        let p = Picture::of(&screen).unwrap();
        assert_eq!(p.points.iter().map(|p| u32::from(*p)).sum::<u32>(), 64);
        assert_eq!(p.points[8 * 640 + 16], 1);
        screen.insert = true;
        let p = Picture::of(&screen).unwrap();
        assert_eq!((p.points[8 * 640 + 16], p.points[12 * 640 + 16]), (0, 1));
    }
}
