//! The picture of a graphics mode, and how it is scaled into a window.

use crate::screen::Screen;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    /// The color of each point, row by row
    pub points: Vec<u8>,
    /// Red, green and blue
    pub colors: [u32; 16],
}

impl Picture {
    /// None in text mode.
    pub fn of(screen: &Screen) -> Option<Self> {
        let c = screen.canvas.as_ref()?;
        let mut p = Picture {
            width: c.width.into(),
            height: c.height.into(),
            points: c.seen().to_vec(),
            colors: std::array::from_fn(|n| c.rgb(n as u8)),
        };
        if screen.typing && c.in_view() {
            // The cursor is a block, or the lower half of one when inserting.
            let (row, col) = (usize::from(screen.row() - 1), usize::from(screen.col() - 1));
            let high = usize::from(c.cell_height());
            for y in if screen.insert {
                high / 2..high
            } else {
                0..high
            } {
                let start = (row * high + y) * p.width + col * 8;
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
    use crate::canvas::Canvas;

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
