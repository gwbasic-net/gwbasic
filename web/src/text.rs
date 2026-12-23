//! The text screen as a picture, 25 rows of 8 x 14 characters as on an EGA.

use gw_core::canvas::COLORS;
use gw_core::font14::TALL;
use gw_core::picture::Picture;
use gw_core::screen::{Cell, Screen};

const HIGH: usize = 14;

/// What is needed of the screen to draw it again when something blinks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub cells: Vec<Cell>,
    pub width: usize,
    /// Row and column, from 0
    pub row: usize,
    pub column: usize,
    pub cursor: bool,
    insert: bool,
}

impl Text {
    pub fn of(s: &Screen) -> Self {
        Text {
            cells: s.cells().to_vec(),
            width: s.width().into(),
            row: usize::from(s.row()) - 1,
            column: usize::from(s.col()) - 1,
            cursor: s.cursor,
            insert: s.insert,
        }
    }

    /// `cursor` and `letters`: is what blinks to be seen now?
    pub fn draw(&self, cursor: bool, letters: bool) -> Picture {
        let mut p = Picture {
            width: self.width * 8,
            height: self.cells.len() / self.width * HIGH,
            points: vec![0; self.cells.len() * 8 * HIGH],
            colors: COLORS,
        };
        for (n, cell) in self.cells.iter().enumerate() {
            let (row, column) = (n / self.width, n % self.width);
            let (ink, paper) = (cell.attr & 15, cell.attr >> 4 & 7);
            let hidden = cell.attr & 0x80 != 0 && !letters;
            let here = self.cursor && cursor && (row, column) == (self.row, self.column);
            // A thin line, or half a block while inserting
            let from = if self.insert { HIGH / 2 } else { HIGH - 3 };
            for (y, bits) in TALL[usize::from(cell.ch)].iter().enumerate() {
                let bits = match () {
                    _ if here && (from..HIGH - 1).contains(&y) => 0xFF,
                    _ if hidden => 0,
                    _ => *bits,
                };
                let start = (row * HIGH + y) * p.width + column * 8;
                for (x, point) in p.points[start..start + 8].iter_mut().enumerate() {
                    *point = if bits >> (7 - x) & 1 == 1 { ink } else { paper };
                }
            }
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_and_blinking() {
        let mut s = Screen::new(40);
        s.attr = 0x1E;
        s.show(219);
        s.attr = 0x9E;
        s.show(219);
        s.cursor = true;
        let t = Text::of(&s);
        let seen = t.draw(true, true);
        assert_eq!((seen.width, seen.height), (320, 350));
        assert_eq!((seen.points[0], seen.points[8]), (14, 14));
        let line = 12 * 320 + 16;
        assert_eq!((seen.points[line], seen.points[line + 8]), (7, 0));
        let hidden = t.draw(false, false);
        assert_eq!((hidden.points[0], hidden.points[8]), (14, 1));
        assert_eq!(hidden.points[line], 0);
    }
}
