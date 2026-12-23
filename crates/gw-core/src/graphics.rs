//! The drawing statements. Port of GENGRP.ASM and ADVGRP.ASM. VIEW, WINDOW, PMAP and PALETTE
//! are stubs in the 1983 source; they follow what 3.23 does.
//!
//! Points are kept relative to the VIEW, in screen points. With a WINDOW the coordinates in
//! statements are single precision numbers, changed into points as they are read.

use crate::canvas::Canvas;
use crate::error::BasicError;
use crate::eval::Val;
use crate::interp::{Interp, Stop, R};
use crate::mbf::{self, Ev, Num};
use crate::play::Macro;
use crate::tokens as t;
use std::cmp::Ordering;
use std::collections::VecDeque;

const ILLEGAL: Stop = Stop::Error(BasicError::ILLEGAL_CALL);
const SYNTAX: Stop = Stop::Error(BasicError::SYNTAX);
const OVERFLOW: Stop = Stop::Error(BasicError::OVERFLOW);

/// A point, before it is known to be on the screen.
type Point = (i16, i16);

/// WINDOW: a straight line from the coordinates in statements to points, for each axis.
#[derive(Debug, Clone, Copy)]
struct Axis {
    /// The smaller coordinate and the larger one.
    low: u32,
    high: u32,
    /// The number of the last point.
    last: i16,
    /// The larger coordinate is at point 0.
    flip: bool,
}

#[derive(Debug, Clone, Copy)]
struct Window {
    low: (u32, u32),
    high: (u32, u32),
    /// WINDOW without SCREEN: y grows upwards.
    up: bool,
}

/// What the drawing statements remember.
#[derive(Debug, Clone)]
pub(crate) struct Graphics {
    /// 0, 1, 2, 7, 8 or 9, from SCREEN.
    pub mode: u8,
    /// COLOR's foreground in SCREEN 7 to 9.
    pub ink: u8,
    /// VIEW: left, top, right, bottom, in screen points.
    view: (i16, i16, i16, i16),
    viewing: bool,
    /// VIEW without SCREEN: points count from the corner of the view.
    relative: bool,
    /// After a VIEW with a wrong color POINT(0) and POINT(1) count from the screen's corner.
    failed: bool,
    window: Option<Window>,
    /// GRPACX, GRPACY
    at: Point,
    /// The same in the coordinates of WINDOW.
    logical: (u32, u32),
    /// ATRBYT
    color: u8,
    /// DRWSCL and DRWANG, the latter in degrees.
    scale: u8,
    angle: Angle,
    /// How far DRAW's moves really went beyond `at`.
    rest: (f64, f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Angle {
    /// A: quarters of a turn.
    Quarters(u8),
    /// TA: degrees.
    Degrees(i16),
}

impl Default for Graphics {
    fn default() -> Self {
        Graphics {
            mode: 0,
            ink: 15,
            view: (0, 0, 0, 0),
            viewing: false,
            relative: false,
            failed: false,
            window: None,
            at: (0, 0),
            logical: (0, 0),
            color: 0,
            scale: 0,
            angle: Angle::Quarters(0),
            rest: (0.0, 0.0),
        }
    }
}

fn sub(a: u32, b: u32) -> u32 {
    mbf::s_sub(a, b, &mut Ev::default())
}
fn add(a: u32, b: u32) -> u32 {
    mbf::s_add(a, b, &mut Ev::default())
}
fn mul(a: u32, b: u32) -> u32 {
    mbf::s_mul(a, b, &mut Ev::default())
}
fn div(a: u32, b: u32) -> u32 {
    mbf::s_div(a, b, &mut Ev::default())
}
fn round(a: u32) -> R<i16> {
    Num::Sng(a).to_i().map_err(|_| OVERFLOW)
}

/// n/d, rounded.
fn ratio(n: i64, d: i64) -> i64 {
    let r = (2 * n.abs() + d.abs()) / (2 * d.abs());
    if (n < 0) == (d < 0) {
        r
    } else {
        -r
    }
}

impl Axis {
    fn point(self, v: u32) -> R<i16> {
        let from = if self.flip {
            sub(self.high, v)
        } else {
            sub(v, self.low)
        };
        let size = div(mbf::flt(self.last), sub(self.high, self.low));
        round(mul(from, size))
    }
    fn coordinate(self, p: i16) -> u32 {
        let size = div(sub(self.high, self.low), mbf::flt(self.last));
        let from = mul(mbf::flt(p), size);
        if self.flip {
            sub(self.high, from)
        } else {
            add(from, self.low)
        }
    }
}

impl Graphics {
    /// Where point 0,0 is on the screen.
    fn corner(&self) -> Point {
        if self.relative {
            (self.view.0, self.view.1)
        } else {
            (0, 0)
        }
    }

    /// The whole screen as a VIEW.
    fn whole(&self) -> (i16, i16, i16, i16) {
        match self.mode {
            1 | 7 => (0, 0, 319, 199),
            9 => (0, 0, 639, 349),
            _ => (0, 0, 639, 199),
        }
    }

    /// The axes of the window.
    fn axes(&self) -> Option<(Axis, Axis)> {
        let w = self.window?;
        let (x1, y1, x2, y2) = if self.relative {
            self.view
        } else {
            // VIEW SCREEN only cuts off, the window is spread over the whole screen.
            self.whole()
        };
        let x = Axis {
            low: w.low.0,
            high: w.high.0,
            last: x2 - x1,
            flip: false,
        };
        let y = Axis {
            low: w.low.1,
            high: w.high.1,
            last: y2 - y1,
            flip: w.up,
        };
        Some((x, y))
    }

    /// On the screen, and in the VIEW? (SCALXY)
    fn place(&self, (x, y): Point) -> Option<(u16, u16)> {
        let (x1, y1, x2, y2) = self.view;
        let (dx, dy) = if self.relative { (x1, y1) } else { (0, 0) };
        let (x, y) = (i32::from(x) + i32::from(dx), i32::from(y) + i32::from(dy));
        let inside =
            (i32::from(x1)..=x2.into()).contains(&x) && (i32::from(y1)..=y2.into()).contains(&y);
        inside.then_some((x as u16, y as u16))
    }

    /// The part of a line in the VIEW, in screen points. The source leaves this to SCALXY,
    /// which moves each end to the border by itself. 3.23 keeps the slope, except that the
    /// line is then drawn between the rounded ends.
    fn clip(&self, a: Point, b: Point) -> Option<((i32, i32), (i32, i32))> {
        let (left, top, right, bottom) = self.view;
        let (left, top) = (i64::from(left), i64::from(top));
        let (right, bottom) = (i64::from(right), i64::from(bottom));
        let (dx, dy) = if self.relative { (left, top) } else { (0, 0) };
        let mut ends = [a, b].map(|p| (i64::from(p.0) + dx, i64::from(p.1) + dy));
        let sides = |p: (i64, i64)| (p.0 < left, p.0 > right, p.1 < top, p.1 > bottom);
        loop {
            let [s, e] = ends.map(sides);
            if s.0 && e.0 || s.1 && e.1 || s.2 && e.2 || s.3 && e.3 {
                return None;
            }
            let inside = (false, false, false, false);
            if s == inside && e == inside {
                let [a, b] = ends.map(|p| (p.0 as i32, p.1 as i32));
                return Some((a, b));
            }
            // The end outside comes first, which shows in where the style starts.
            let side = if s == inside { e } else { s };
            if s == inside {
                ends.swap(0, 1);
            }
            let [p, q] = ends;
            ends[0] = if side.0 || side.1 {
                let x = if side.0 { left } else { right };
                (x, p.1 + ratio((q.1 - p.1) * (x - p.0), q.0 - p.0))
            } else {
                let y = if side.2 { top } else { bottom };
                (p.0 + ratio((q.0 - p.0) * (y - p.1), q.1 - p.1), y)
            };
        }
    }

    fn set_at(&mut self, p: Point) {
        self.rest = (0.0, 0.0);
        self.at = p;
        self.set_logical();
    }

    fn set_logical(&mut self) {
        let p = self.at;
        self.logical = match self.axes() {
            Some((x, y)) => (x.coordinate(p.0), y.coordinate(p.1)),
            None => (mbf::flt(p.0), mbf::flt(p.1)),
        };
    }

    /// GRPRST: the point to the middle, and DRAW as it was at the start.
    fn center(&mut self) {
        self.scale = 0;
        self.angle = Angle::Quarters(0);
        self.rest = (0.0, 0.0);
        let (x1, y1, x2, y2) = self.view;
        if self.failed {
            let (dx, dy) = self.corner();
            self.set_at(((x1 + x2 + 1) / 2 - dx, (y1 + y2 + 1) / 2 - dy));
            return;
        }
        let p = match self.relative || !self.viewing {
            true => ((x2 - x1 + 1) / 2, (y2 - y1 + 1) / 2),
            false => {
                let (_, _, x, y) = self.whole();
                ((x + 1) / 2, (y + 1) / 2)
            }
        };
        self.set_at(p);
    }
}

/// Bits of a point next to each other, and planes with the others, in GET's arrays.
fn layout(c: &Canvas) -> (u16, u16) {
    if c.is_ega() {
        (1, 4)
    } else {
        (c.bits.into(), 1)
    }
}

/// How PAINT fills.
struct Tile {
    /// A color for each point of a byte, for each row.
    rows: Vec<Vec<u8>>,
    /// Rows that look like the background. That such a row is there already does not mean that
    /// PAINT has been there.
    unsure: Vec<bool>,
}

impl Tile {
    fn plain(color: u8) -> Self {
        Tile {
            rows: vec![vec![color]],
            unsure: vec![false],
        }
    }
    /// A byte for each row, or one for each of the 4 planes.
    fn new(bytes: &[u8], background: &[u8], bits: u8) -> Self {
        let planes = if bits == 4 { 4 } else { 1 };
        let bits = if bits == 4 { 1 } else { bits };
        let row = |b: &[u8]| -> Vec<u8> {
            (1..=8 / bits)
                .map(|n| {
                    (0..).zip(b).fold(0, |color, (plane, b)| {
                        color | (b >> (8 - n * bits) & ((1 << bits) - 1)) << plane
                    })
                })
                .collect()
        };
        let rows: Vec<_> = bytes.chunks(planes).map(row).collect();
        let background = row(&background[..planes.min(background.len())]);
        Tile {
            unsure: rows.iter().map(|r| *r == background).collect(),
            rows,
        }
    }
    fn color(&self, x: u16, y: u16) -> u8 {
        let row = &self.rows[usize::from(y) % self.rows.len()];
        row[usize::from(x) % row.len()]
    }
}

/// An entry in PAINT's queue: where to go on, how far to look, and in which direction.
struct Entry {
    x: i32,
    y: i32,
    count: i32,
    up: bool,
}

struct Painter<'a> {
    canvas: &'a mut Canvas,
    view: (i32, i32, i32, i32),
    tile: &'a Tile,
    border: u8,
}

impl Painter<'_> {
    fn at_border(&self, x: i32, y: i32) -> bool {
        self.canvas.get(x as u16, y as u16) == self.border
    }
    /// Paint a point. True if that changes it.
    fn paint(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = (x as u16, y as u16);
        let (old, new) = (self.canvas.get(x, y), self.tile.color(x, y));
        self.canvas.set(x, y, new);
        old != new || self.tile.unsure[usize::from(y) % self.tile.unsure.len()]
    }
}

impl Interp {
    /// SETMOD: what SCREEN and WIDTH do to the drawing statements.
    pub(crate) fn set_graphics_mode(&mut self, mode: u8) {
        self.graphics.mode = mode;
        self.graphics.window = None;
        self.reset_graphics();
    }

    /// GRPRST, and the whole screen as VIEW.
    pub(crate) fn reset_graphics(&mut self) {
        self.graphics = Graphics {
            mode: self.graphics.mode,
            ink: self.graphics.ink,
            view: self.graphics.whole(),
            color: self.foreground(),
            ..Graphics::default()
        };
        self.graphics.center();
    }

    /// CLS puts the graphics cursor in the middle.
    pub(crate) fn center_graphics(&mut self) {
        self.graphics.color = self.foreground();
        self.graphics.center();
    }

    /// The picture. There is none in text mode.
    fn canvas(&mut self) -> R<&mut Canvas> {
        self.con.canvas().ok_or(ILLEGAL)
    }

    /// CLS in the graphics modes. 0 is everything, 1 the VIEW, 2 the text. The default is the
    /// VIEW if there is one.
    pub(crate) fn clear_graphics(&mut self, what: Option<u8>) {
        let (x1, y1, x2, y2) = self.graphics.view;
        let viewing = self.graphics.viewing && !self.graphics.failed;
        let part = what.unwrap_or(u8::from(viewing));
        if let (1, true, Some(c)) = (part, viewing, self.con.canvas()) {
            for y in y1..=y2 {
                c.row(x1 as u16, x2 as u16, y as u16, 0);
            }
            return;
        }
        let old = self.con.canvas().cloned();
        self.con.clear();
        self.screen.pos = 0;
        if let (2, Some(old), Some(c)) = (part, old, self.con.canvas()) {
            c.copy_row_from(&old, 24);
        }
    }

    fn plot(&mut self, p: Point, color: u8) -> R<()> {
        if let Some((x, y)) = self.graphics.place(p) {
            self.canvas()?.set(x, y, color);
        }
        Ok(())
    }

    // ---- coordinates and colors ----

    /// SCAND: (x,y) or STEP(x,y). It becomes the last point.
    fn coordinates(&mut self) -> R<Point> {
        let step = self.accept(t::STEP);
        self.expect(b'(')?;
        let x = self.formula()?;
        let axes = self.graphics.axes();
        let Some((ax, ay)) = axes else {
            // GETIN2
            let x = self.int(x)?;
            self.expect(b',')?;
            let y = self.formula()?;
            let y = self.int(y)?;
            self.expect(b')')?;
            let (ox, oy) = if step { self.graphics.at } else { (0, 0) };
            self.graphics
                .set_at((ox.wrapping_add(x), oy.wrapping_add(y)));
            return Ok(self.graphics.at);
        };
        let mut x = self.single(x)?;
        self.expect(b',')?;
        let y = self.formula()?;
        let mut y = self.single(y)?;
        self.expect(b')')?;
        if step {
            x = add(self.graphics.logical.0, x);
            y = add(self.graphics.logical.1, y);
        }
        self.graphics.at = (ax.point(x)?, ay.point(y)?);
        self.graphics.logical = (x, y);
        Ok(self.graphics.at)
    }

    /// SCAN1: the first of two pairs may be left out.
    fn first_coordinates(&mut self) -> R<Point> {
        self.accept(b'@');
        if self.cur() == t::MINU {
            return Ok(self.graphics.at);
        }
        self.coordinates()
    }

    /// SETATR: colors above the highest are the highest.
    fn color_of(&mut self, color: u8) -> R<u8> {
        Ok(color.min(self.canvas()?.top_color()))
    }

    /// ATRSCN: a color, or the default. The comma behind it is left.
    fn attribute(&mut self, default: u8) -> R<u8> {
        self.canvas()?;
        let mut color = default;
        if !self.end() {
            self.expect(b',')?;
            if self.cur() != b',' && !self.end() {
                color = self.getbyt()?;
            } else if self.end() {
                return Err(BasicError::MISSING_OPERAND.into());
            }
        }
        self.color_of(color)
    }

    fn foreground(&self) -> u8 {
        match self.graphics.mode {
            1 => 3,
            7..=9 => self.graphics.ink,
            _ => 1,
        }
    }

    // ---- points ----

    /// PSET and PRESET
    pub(crate) fn pset(&mut self, preset: bool) -> R<()> {
        let default = if preset { 0 } else { self.foreground() };
        let p = self.coordinates()?;
        let color = self.attribute(default)?;
        self.graphics.color = color;
        self.plot(p, color)
    }

    /// POINT(x,y) and POINT(n)
    pub(crate) fn point_function(&mut self) -> R<Val> {
        self.chrget();
        let mut old = (self.graphics.at, self.graphics.logical, self.graphics.rest);
        if self.cur() == b'(' {
            let start = self.tp;
            self.chrget();
            let v = self.formula()?;
            if self.accept(b')') {
                let n = self.byte_of(v)?;
                if self.graphics.mode == 0 && n < 4 {
                    return Ok(Val::N(Num::Int(0)));
                }
                if self.graphics.failed && (n < 2 || self.graphics.window.is_none()) {
                    let (dx, dy) = self.graphics.corner();
                    old.0 = (old.0 .0.wrapping_add(dx), old.0 .1.wrapping_add(dy));
                }
                return Ok(Val::N(match n {
                    0 => Num::Int(old.0 .0),
                    1 => Num::Int(old.0 .1),
                    2 | 3 if self.graphics.window.is_none() => {
                        Num::Int(if n == 2 { old.0 .0 } else { old.0 .1 })
                    }
                    2 => Num::Sng(old.1 .0),
                    3 => Num::Sng(old.1 .1),
                    _ => return Err(ILLEGAL),
                }));
            }
            self.tp = start;
        }
        let p = self.coordinates()?;
        (self.graphics.at, self.graphics.logical, self.graphics.rest) = old;
        let place = self.graphics.place(p);
        let canvas = self.canvas()?;
        let color = place.map_or(-1, |(x, y)| canvas.get(x, y).into());
        canvas.all_planes();
        canvas.read_plane = 0;
        Ok(Val::N(Num::Int(color)))
    }

    /// PMAP(coordinate, n)
    pub(crate) fn pmap(&mut self) -> R<Val> {
        self.chrget();
        self.expect(b'(')?;
        let v = self.formula()?;
        let v = self.single(v)?;
        self.expect(b',')?;
        let n = self.getbyt()?;
        self.expect(b')')?;
        self.canvas()?;
        if n > 3 {
            return Err(ILLEGAL);
        }
        let Some((x, y)) = self.graphics.axes() else {
            return Ok(Val::N(Num::Int(round(v)?)));
        };
        Ok(Val::N(match n {
            0 => Num::Int(x.point(v)?),
            1 => Num::Int(y.point(v)?),
            2 => Num::Sng(x.coordinate(round(v)?)),
            _ => Num::Sng(y.coordinate(round(v)?)),
        }))
    }

    // ---- lines ----

    /// GLINE: LINE [(x,y)]-(x,y) [,color [,B[F]] [,style]]
    pub(crate) fn line(&mut self) -> R<()> {
        let from = self.first_coordinates()?;
        self.expect(t::MINU)?;
        let to = self.coordinates()?;
        let color = self.attribute(self.foreground())?;
        self.graphics.color = color;
        let (mut boxed, mut filled, mut style) = (false, false, 0xFFFF);
        if self.accept(b',') {
            if self.accept(b'B') {
                boxed = true;
                filled = self.accept(b'F');
            } else if self.cur() != b',' {
                return Err(SYNTAX);
            }
            if self.accept(b',') {
                style = self.getadr()?;
            }
        }
        if filled {
            return self.fill_box(from, to, color);
        }
        if !boxed {
            return self.draw_line(from, to, color, &mut style);
        }
        // BOXLIN
        let ((x1, y1), (x2, y2)) = (from, to);
        self.draw_line((x1, y2), (x2, y2), color, &mut style)?;
        self.draw_line((x1, y1), (x2, y1), color, &mut style)?;
        self.draw_line((x2, y1), (x2, y2), color, &mut style)?;
        self.draw_line((x1, y1), (x1, y2), color, &mut style)
    }

    /// DOBOXF
    fn fill_box(&mut self, a: Point, b: Point, color: u8) -> R<()> {
        let (vx1, vy1, vx2, vy2) = self.graphics.view;
        let (dx, dy) = if self.graphics.relative {
            (vx1, vy1)
        } else {
            (0, 0)
        };
        let clip =
            |v: i16, d: i16, low: i16, high: i16| v.saturating_add(d).clamp(low, high) as u16;
        let outside = |a: i16, b: i16, d: i16, low: i16, high: i16| {
            a.min(b).saturating_add(d) > high || a.max(b).saturating_add(d) < low
        };
        if outside(a.0, b.0, dx, vx1, vx2) || outside(a.1, b.1, dy, vy1, vy2) {
            return Ok(());
        }
        let (x1, x2) = (
            clip(a.0.min(b.0), dx, vx1, vx2),
            clip(a.0.max(b.0), dx, vx1, vx2),
        );
        let (y1, y2) = (
            clip(a.1.min(b.1), dy, vy1, vy2),
            clip(a.1.max(b.1), dy, vy1, vy2),
        );
        let canvas = self.canvas()?;
        for y in y1..=y2 {
            canvas.row(x1, x2, y, color);
        }
        Ok(())
    }

    /// DOGRPH: from the upper point to the lower one. `style` turns with every point.
    fn draw_line(&mut self, a: Point, b: Point, color: u8, style: &mut u16) -> R<()> {
        let Some((mut from, mut to)) = self.graphics.clip(a, b) else {
            return Ok(());
        };
        let canvas = self.canvas()?;
        if to.1 <= from.1 {
            std::mem::swap(&mut from, &mut to);
        }
        let (dx, dy) = ((to.0 - from.0).abs(), to.1 - from.1);
        let right = if to.0 >= from.0 { 1 } else { -1 };
        let (major, minor) = (dx.max(dy), dx.min(dy));
        let flat = dx > dy;
        let mut sum = major / 2;
        let (mut x, mut y) = from;
        for _ in 0..=major {
            let on = *style & 0x8000 != 0;
            *style = style.rotate_left(1);
            if on {
                canvas.set(x as u16, y as u16, color);
            }
            sum += minor;
            let step = sum >= major;
            if step {
                sum -= major;
            }
            if flat || step {
                x += right;
            }
            if !flat || step {
                y += 1;
            }
        }
        Ok(())
    }

    // ---- circles ----

    /// GTASPC: the aspect ratio in 256ths.
    fn aspect(&self) -> u16 {
        match self.graphics.mode {
            1 | 7 => 213,
            9 => 187,
            _ => 107,
        }
    }

    /// CGTCNT: an angle as a number of points along the circle, if it was negative, and
    /// without the sign.
    fn angle(&mut self, radius: i16, points: i16) -> R<Option<(u16, bool, u32)>> {
        if self.end() {
            return Ok(None);
        }
        self.expect(b',')?;
        if self.cur() == b',' {
            return Ok(None);
        }
        let v = self.formula()?;
        let v = self.single(v)?;
        let line = mbf::s_neg(v) && mbf::s_exp(v) != 0;
        let v = if line { mbf::s_negate(v) } else { v };
        // 1/(2 pi)
        let part = mul(0x7E22_F983, v);
        if mbf::s_cmp(part, mbf::flt(1)) != Ordering::Less {
            return Err(ILLEGAL);
        }
        // The source takes the angle's share of the points around the circle, which is up to
        // a few degrees off. 3.23 counts to the point that is really there.
        let octant = round(mbf::s_int(mul(mbf::flt(8), part)))?;
        let mut ev = Ev::default();
        let (sin, cos) = (mbf::sin(v, &mut ev), mbf::cos(v, &mut ev));
        let side = if matches!(octant % 4, 0 | 3) {
            sin
        } else {
            cos
        };
        let side = round(mul(mbf::flt(radius), Num::Sng(side).abs().to_s(&mut ev)))?;
        let within = if octant % 2 == 0 { side } else { points - side };
        Ok(Some((
            octant.wrapping_mul(points).wrapping_add(within) as u16,
            line,
            v,
        )))
    }

    /// CIRCLE (x,y), radius [,color [,start [,end [,aspect]]]]
    pub(crate) fn circle(&mut self) -> R<()> {
        let center = self.first_coordinates()?;
        self.expect(b',')?;
        let v = self.formula()?;
        let radius = match self.graphics.axes() {
            None => self.int(v)?,
            Some((x, _)) => {
                let v = self.single(v)?;
                let size = div(mbf::flt(x.last), sub(x.high, x.low));
                round(mul(v, size))?
            }
        };
        if radius < 0 {
            return Err(ILLEGAL);
        }
        // SQR(2)/2
        let points = round(mul(0x8035_04F3, mbf::flt(radius)))?;
        let color = self.attribute(self.foreground())?;
        self.graphics.color = color;
        let start = self.angle(radius, points)?;
        let end = self.angle(radius, points)?;
        let (mut first, first_line, from) = start.unwrap_or((0, false, 0));
        let (mut last, last_line, to) = end.unwrap_or((u16::MAX, false, mbf::flt(7)));
        let mut lines = (first_line, last_line);
        // The source compares the numbers of points, which can be the same for two angles.
        let outside = mbf::s_cmp(to, from) == Ordering::Less;
        if outside {
            std::mem::swap(&mut first, &mut last);
            lines = (lines.1, lines.0);
        }
        if first == last {
            lines.0 |= lines.1;
        }
        let (aspect, wide) = if self.end() {
            (self.aspect(), false)
        } else {
            self.expect(b',')?;
            let v = self.formula()?;
            let v = self.single(v)?;
            let one = mbf::flt(1);
            let wide = mbf::s_cmp(v, one) != Ordering::Less;
            let v = if wide { div(one, v) } else { v };
            (round(mul(v, mbf::flt(256)))? as u16, wide)
        };
        let mut arc = Arc {
            center,
            color,
            points: points as u16,
            first,
            last,
            lines,
            outside,
            aspect,
            wide,
        };
        // Coordinates have a bit for the half.
        let (mut x, mut y, mut sum) = (i32::from(radius) * 2, 0i32, 0i32);
        loop {
            if y % 2 == 0 {
                self.eight_points(&mut arc, ((x + 1) / 2) as i16, ((y + 1) / 2) as i16)?;
                if y >= x {
                    return Ok(());
                }
            }
            sum += 2 * y + 1;
            if sum >= 0 {
                sum -= 2 * x - 1;
                x -= 1;
            }
            y += 1;
        }
    }

    /// CPLOT8: the point in all octants, counted along the circle from the right, upwards.
    fn eight_points(&mut self, arc: &mut Arc, x: i16, y: i16) -> R<()> {
        // CPLSCX
        let scale = |v: i16| {
            let scaled = scaled(v as u16, arc.aspect) as i16;
            if arc.wide {
                (scaled, v)
            } else {
                (v, scaled)
            }
        };
        let ((x_of_y, y_of_y), (x_of_x, y_of_x)) = (scale(y), scale(x));
        let per_octant = arc.points;
        for octant in [0, 2, 4, 6, 1, 3, 5, 7] {
            let count = if octant % 2 == 0 {
                y as u16
            } else {
                per_octant.wrapping_sub(y as u16)
            };
            let count = count.wrapping_add(per_octant.wrapping_mul(octant));
            let offset = match octant {
                0 => (x_of_x, -y_of_y),
                1 => (x_of_y, -y_of_x),
                2 => (-x_of_y, -y_of_x),
                3 => (-x_of_x, -y_of_y),
                4 => (-x_of_x, y_of_y),
                5 => (-x_of_y, y_of_x),
                6 => (x_of_y, y_of_x),
                _ => (x_of_x, y_of_y),
            };
            let p = (
                arc.center.0.wrapping_add(offset.0),
                arc.center.1.wrapping_add(offset.1),
            );
            // Points on both sides of an octant's end can have the same count. The source draws
            // a line for each, 3.23 only one.
            let line = match count {
                c if c == arc.first => std::mem::take(&mut arc.lines.0),
                c if c == arc.last => std::mem::take(&mut arc.lines.1),
                _ => false,
            };
            let edge = count == arc.first || count == arc.last;
            let between = (arc.first..arc.last).contains(&count);
            if line {
                self.draw_line(p, arc.center, arc.color, &mut 0xFFFF)?;
            } else if edge || between != arc.outside {
                self.plot(p, arc.color)?;
            }
        }
        Ok(())
    }

    // ---- PAINT ----

    /// PAINT (x,y) [,color or tile [,border [,background]]]
    pub(crate) fn paint(&mut self) -> R<()> {
        let start = self.first_coordinates()?;
        let bits = self.canvas()?.bits;
        let mut color = self.foreground();
        let mut tile = None;
        let mut border = None;
        let mut background = None;
        if self.accept(b',') {
            if self.cur() != b',' {
                match self.formula()? {
                    v @ Val::N(_) => {
                        let c = self.byte_of(v)?;
                        color = self.color_of(c)?;
                    }
                    Val::S(d) => tile = Some(self.tile_text(d)?),
                }
            }
            if self.accept(b',') {
                if self.cur() != b',' {
                    let c = self.getbyt()?;
                    border = Some(self.color_of(c)?);
                }
                if self.accept(b',') {
                    let v = self.formula()?;
                    let d = self.string(v)?;
                    background = Some(self.tile_text(d)?);
                }
            }
        }
        let border = border.unwrap_or(match tile {
            None => color,
            Some(_) => self.foreground(),
        });
        self.canvas()?.all_planes();
        self.graphics.color = color;
        let Some(start) = self.graphics.place(start) else {
            // Outside the VIEW, but not of the screen, there is nothing to paint.
            let (x, y) = start;
            let canvas = self.canvas()?;
            let seen = canvas.is_ega()
                || (0..canvas.width as i16).contains(&x) && (0..canvas.height as i16).contains(&y);
            return if seen { Ok(()) } else { Err(ILLEGAL) };
        };
        let tile = match tile {
            None => Tile::plain(color),
            Some(t) if t.len() > 64 && bits < 4 => return Err(ILLEGAL),
            Some(t) => {
                let tile = Tile::new(&t, background.as_deref().unwrap_or(&[0]), bits);
                if background.is_some() && tile.unsure.iter().all(|u| *u) {
                    return Err(ILLEGAL);
                }
                tile
            }
        };
        self.fill(start, &tile, border)
    }

    /// PAINT's work. Some tiles never end it, so Ctrl-Break is looked for, which 3.23 does not.
    fn fill(&mut self, start: (u16, u16), tile: &Tile, border: u8) -> R<()> {
        let (x1, y1, x2, y2) = self.graphics.view;
        // The queue is in free memory.
        let room = usize::from(self.mem.fretop.saturating_sub(self.mem.strend)) / 6;
        let mut queue = None;
        loop {
            let mut painter = Painter {
                view: (x1.into(), y1.into(), x2.into(), y2.into()),
                tile,
                border,
                canvas: self.con.canvas().ok_or(ILLEGAL)?,
            };
            let queue = queue.get_or_insert_with(|| painter.start(start.0.into(), start.1.into()));
            painter.go_on(queue, room)?;
            if queue.is_empty() {
                return Ok(());
            }
            if self.con.broke() {
                return Err(Stop::Break);
            }
        }
    }

    fn tile_text(&mut self, d: u16) -> R<Vec<u8>> {
        let bytes = self.mem.str_bytes(d).to_vec();
        self.mem.free_str(d);
        if bytes.is_empty() {
            return Err(ILLEGAL);
        }
        Ok(bytes)
    }

    // ---- GET and PUT ----

    /// GTARRY: the data of an array, as addresses.
    fn array_data(&mut self) -> R<(u16, u16)> {
        let name = self.name(0)?;
        let after = self.mem.find_array(&name).ok_or(ILLEGAL)?;
        let len = self.mem.word(after);
        let dims = u16::from(self.mem.byte(after + 2));
        Ok((after + 3 + dims * 2, after + 2 + len))
    }

    /// GPUTG
    pub(crate) fn get_put_graphics(&mut self, put: bool) -> R<()> {
        self.canvas()?;
        let a = self.first_coordinates()?;
        let (x1, y1) = self.graphics.place(a).ok_or(ILLEGAL)?;
        if put {
            return self.put_graphics(x1, y1);
        }
        self.expect(t::MINU)?;
        let b = self.coordinates()?;
        let (x2, y2) = self.graphics.place(b).ok_or(ILLEGAL)?;
        self.expect(b',')?;
        let (start, end) = self.array_data()?;
        let canvas = self.con.canvas().ok_or(ILLEGAL)?;
        let (bits, planes) = layout(canvas);
        let (width, height) = (x1.abs_diff(x2) + 1, y1.abs_diff(y2) + 1);
        let (left, top) = (x1.min(x2), y1.min(y2));
        let bytes = usize::from((width * bits).div_ceil(8));
        let mut data = Vec::new();
        data.extend((width * bits).to_le_bytes());
        data.extend(height.to_le_bytes());
        for y in top..top + height {
            for plane in 0..planes {
                let mut row = vec![0u8; bytes];
                for x in 0..width {
                    let bit = x * bits;
                    let part = canvas.get(left + x, y) >> plane & ((1 << bits) - 1);
                    row[usize::from(bit / 8)] |= part << (8 - bits - bit % 8);
                }
                data.extend(row);
            }
        }
        canvas.all_planes();
        let start = usize::from(start);
        if start + data.len() > usize::from(end) {
            return Err(ILLEGAL);
        }
        self.mem.bytes[start..start + data.len()].copy_from_slice(&data);
        Ok(())
    }

    fn put_graphics(&mut self, left: u16, top: u16) -> R<()> {
        self.expect(b',')?;
        let (start, _) = self.array_data()?;
        let mut how = t::XOR;
        if self.accept(b',') {
            how = self.cur();
            if ![t::OR, t::AND, t::PRESET, t::PSET, t::XOR].contains(&how) {
                return Err(SYNTAX);
            }
            self.chrget();
        }
        let (bits, planes) = layout(self.canvas()?);
        let (width, height) = (self.mem.word(start) / bits, self.mem.word(start + 2));
        // The far corner has to be in the VIEW.
        let (x1, y1, x2, y2) = self.graphics.view;
        let (right, bottom) = (
            u32::from(left) + u32::from(width) - 1,
            u32::from(top) + u32::from(height) - 1,
        );
        let inside = (i64::from(x1)..=x2.into()).contains(&right.into())
            && (i64::from(y1)..=y2.into()).contains(&bottom.into());
        if width == 0 || height == 0 || !inside {
            return Err(ILLEGAL);
        }
        let bytes = (width * bits).div_ceil(8);
        let canvas = self.con.canvas().ok_or(ILLEGAL)?;
        let top_color = canvas.top_color();
        let mut row = start + 4;
        for y in top..top + height {
            for x in 0..width {
                let bit = x * bits;
                let new = (0..planes).fold(0, |color, plane| {
                    let byte = self.mem.byte(row.wrapping_add(bit / 8 + plane * bytes));
                    color | (byte >> (8 - bits - bit % 8) & ((1 << bits) - 1)) << plane
                });
                let old = canvas.get(left + x, y);
                let color = match how {
                    t::OR => old | new,
                    t::AND => old & new,
                    t::PSET => new,
                    t::PRESET => new ^ top_color,
                    _ => old ^ new,
                };
                canvas.set(left + x, y, color);
            }
            row = row.wrapping_add(bytes * planes);
        }
        canvas.all_planes();
        Ok(())
    }

    // ---- VIEW, WINDOW and PALETTE ----

    /// VIEW [[SCREEN] (x,y)-(x,y) [,color [,border]]]
    pub(crate) fn view(&mut self) -> R<()> {
        if self.end() {
            self.canvas()?;
            self.graphics.view = self.graphics.whole();
            self.graphics.viewing = false;
            self.graphics.relative = false;
            self.graphics.failed = false;
            self.graphics.center();
            return Ok(());
        }
        let absolute = self.accept(t::SCREEN);
        let corner = |i: &mut Self| {
            i.expect(b'(')?;
            let x = i.formula()?;
            let x = i.int(x)?;
            i.expect(b',')?;
            let y = i.formula()?;
            let y = i.int(y)?;
            i.expect(b')')?;
            Ok::<Point, Stop>((x, y))
        };
        let a = corner(self)?;
        self.expect(t::MINU)?;
        let b = corner(self)?;
        let (mut fill, mut border) = (None, None);
        if self.accept(b',') {
            if self.cur() != b',' {
                fill = Some(self.getbyt()?);
            }
            if self.accept(b',') {
                border = Some(self.getbyt()?);
            }
        }
        let canvas = self.canvas()?;
        let (width, height, top) = (
            canvas.width as i16,
            canvas.height as i16,
            canvas.top_color(),
        );
        let on = |p: Point| (0..width).contains(&p.0) && (0..height).contains(&p.1);
        if !on(a) || !on(b) || a.0 == b.0 || a.1 == b.1 {
            return Err(ILLEGAL);
        }
        let view = (a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1));
        self.graphics.view = (0, 0, width - 1, height - 1);
        self.graphics.relative = false;
        self.graphics.failed = false;
        let (x1, y1, x2, y2) = view;
        if fill.max(border) > Some(top) {
            // Too late: the VIEW is there.
            let filled = fill.filter(|c| *c <= top);
            if let Some(c) = filled {
                self.fill_box((x1, y1), (x2, y2), c)?;
            }
            self.graphics.view = view;
            self.graphics.viewing = true;
            self.graphics.center();
            if !absolute {
                let (x, y) = self.graphics.at;
                self.graphics.at = (x - x1, y - y1);
                self.graphics.relative = true;
            }
            self.graphics.failed = true;
            if filled.is_some() {
                self.graphics.center();
            }
            return Err(ILLEGAL);
        }
        if let Some(c) = border.or(fill) {
            self.graphics.color = c;
        }
        if let Some(c) = border {
            let (l, t, r, b) = (x1 - 1, y1 - 1, x2 + 1, y2 + 1);
            for (p, q) in [
                ((l, t), (r, t)),
                ((l, b), (r, b)),
                ((l, t), (l, b)),
                ((r, t), (r, b)),
            ] {
                self.draw_line(p, q, c, &mut 0xFFFF)?;
            }
        }
        if let Some(c) = fill {
            self.fill_box((x1, y1), (x2, y2), c)?;
        }
        self.graphics.view = view;
        self.graphics.viewing = true;
        self.graphics.relative = !absolute;
        self.graphics.center();
        Ok(())
    }

    /// WINDOW [[SCREEN] (x,y)-(x,y)]
    pub(crate) fn window(&mut self) -> R<()> {
        self.canvas()?;
        if self.end() {
            self.graphics.window = None;
            self.graphics.set_logical();
            return Ok(());
        }
        let up = !self.accept(t::SCREEN);
        let corner = |i: &mut Self| {
            i.expect(b'(')?;
            let x = i.formula()?;
            let x = i.single(x)?;
            i.expect(b',')?;
            let y = i.formula()?;
            let y = i.single(y)?;
            i.expect(b')')?;
            Ok::<_, Stop>((x, y))
        };
        let a = corner(self)?;
        self.expect(t::MINU)?;
        let b = corner(self)?;
        let sorted = |a: u32, b: u32| match mbf::s_cmp(a, b) {
            Ordering::Less => Ok((a, b)),
            Ordering::Equal => Err(ILLEGAL),
            Ordering::Greater => Ok((b, a)),
        };
        let (x, y) = (sorted(a.0, b.0)?, sorted(a.1, b.1)?);
        self.graphics.window = Some(Window {
            low: (x.0, y.0),
            high: (x.1, y.1),
            up,
        });
        self.graphics.set_logical();
        Ok(())
    }

    /// PALETTE [attribute, color] and PALETTE USING array
    pub(crate) fn palette(&mut self) -> R<()> {
        // Colors of a point, and those to choose from.
        let (count, colors): (u8, i16) = match self.graphics.mode {
            1 => (4, 16),
            2 => (2, 16),
            9 => (16, 64),
            _ => (16, 16),
        };
        if self.end() {
            self.reset_palette();
            return Ok(());
        }
        if self.accept(t::USING) {
            let v = self.ptrget()?;
            if self.array_end(v.addr).is_none() {
                return Err(SYNTAX);
            }
            if v.ty != crate::vars::INT {
                return Err(BasicError::TYPE_MISMATCH.into());
            }
            let end = self.array_end(v.addr).ok_or(ILLEGAL)?;
            if u32::from(v.addr) + u32::from(count) * 2 > u32::from(end) {
                return Err(ILLEGAL);
            }
            let new: Vec<i16> = (0..count)
                .map(|n| self.mem.word(v.addr + u16::from(n) * 2) as i16)
                .collect();
            if new.iter().any(|c| !(-1..colors).contains(c)) {
                return Err(ILLEGAL);
            }
            for (n, c) in (0..).zip(new) {
                self.set_color(n, c);
            }
            return Ok(());
        }
        let n = self.getbyt()?;
        self.expect(b',')?;
        let v = self.formula()?;
        let c = self.int(v)?;
        if n >= count || !(-1..colors).contains(&c) {
            return Err(ILLEGAL);
        }
        self.set_color(n, c);
        Ok(())
    }

    /// The palette as SCREEN has it at first.
    pub(crate) fn reset_palette(&mut self) {
        if let Some(c) = self.con.canvas() {
            c.palette = Canvas::first_palette(c.mode);
        }
    }

    /// One entry of the palette. -1 leaves it, and so does text mode.
    fn set_color(&mut self, n: u8, color: i16) {
        if let (Some(c), Ok(color)) = (self.con.canvas(), u8::try_from(color)) {
            c.palette[usize::from(n)] = color;
        }
    }

    /// COLOR background, palette in SCREEN 1, and COLOR foreground, background in 7 to 9.
    pub(crate) fn graphics_color(&mut self) -> R<()> {
        let mode = self.graphics.mode;
        let new = self.params(3)?;
        if mode == 2 || new.is_empty() {
            return Err(ILLEGAL);
        }
        if mode > 2 {
            let colors = if mode == 9 { 64 } else { 16 };
            if new[0].is_some_and(|c| !(1..16).contains(&c)) || new[1] >= Some(colors) {
                return Err(ILLEGAL);
            }
            if let Some(ink) = new[0] {
                self.graphics.ink = ink;
                self.con.set_color(ink);
            }
            if let Some(back) = new[1] {
                self.canvas()?.palette[0] = back;
            }
            return Ok(());
        }
        let c = self.canvas()?;
        if let Some(back) = new[0] {
            c.palette[0] = back & 15;
        }
        if let Some(n) = new[2].or(new[1]) {
            // Less bright than what SCREEN 1 starts with.
            let odd = n & 1;
            c.palette[1..4].copy_from_slice(&[2 + odd, 4 + odd, 6 + odd]);
        }
        Ok(())
    }

    /// Where the array ends that has an element at this address.
    fn array_end(&self, element: u16) -> Option<u16> {
        let mut a = self.mem.arytab;
        while a < self.mem.strend {
            let after = self.mem.after_name(a);
            let end = after + 2 + self.mem.word(after);
            if (a..end).contains(&element) {
                return Some(end);
            }
            a = end;
        }
        None
    }

    // ---- DRAW ----

    pub(crate) fn draw(&mut self) -> R<()> {
        self.canvas()?;
        let mut pen = Pen::default();
        self.macro_statement(|i, c, m| i.draw_command(c, m, &mut pen))
    }

    /// DRWTAB
    fn draw_command(&mut self, c: u8, m: &mut Macro, pen: &mut Pen) -> R<()> {
        match c {
            b'U' | b'D' | b'L' | b'R' | b'E' | b'F' | b'G' | b'H' => {
                let n = self.draw_number(m)?.unwrap_or(1);
                let neg = n.wrapping_neg();
                let (dx, dy) = match c {
                    b'U' => (0, neg),
                    b'D' => (0, n),
                    b'L' => (neg, 0),
                    b'R' => (n, 0),
                    b'E' => (n, neg),
                    b'F' => (n, n),
                    b'G' => (neg, n),
                    _ => (neg, neg),
                };
                self.draw_by(dx, dy, pen)
            }
            b'M' => {
                // DMOVE
                let c = m.need()?;
                let relative = matches!(c, b'+' | b'-');
                let x = self.macro_number(c, m)? as i16;
                if m.need()? != b',' {
                    return Err(ILLEGAL);
                }
                let c = m.need()?;
                let y = self.macro_number(c, m)? as i16;
                if relative {
                    self.draw_by(x, y, pen)
                } else {
                    // Not relative to the VIEW.
                    let (dx, dy) = self.graphics.corner();
                    self.draw_to((x.wrapping_sub(dx), y.wrapping_sub(dy)), pen)
                }
            }
            b'A' => {
                let n = self.draw_number(m)?.ok_or(ILLEGAL)?;
                if !(0..4).contains(&n) {
                    return Err(ILLEGAL);
                }
                self.graphics.angle = Angle::Quarters(n as u8);
                Ok(())
            }
            b'T' => {
                if m.need()? != b'A' {
                    return Err(ILLEGAL);
                }
                let none = m.left() == 0;
                let n = self.draw_number(m)?.unwrap_or(0);
                if none {
                    return Err(ILLEGAL);
                }
                if !(-360..=360).contains(&n) {
                    return Err(ILLEGAL);
                }
                self.graphics.angle = Angle::Degrees(n);
                Ok(())
            }
            b'B' => {
                pen.up = true;
                Ok(())
            }
            b'N' => {
                pen.stay = true;
                Ok(())
            }
            b'C' => {
                let n = self.draw_number(m)?.ok_or(ILLEGAL)?;
                self.graphics.color = self.color_of(n as u8)?;
                Ok(())
            }
            b'S' => {
                let n = self.draw_number(m)?.ok_or(ILLEGAL)?;
                self.graphics.scale = u8::try_from(n).ok().filter(|n| *n > 0).ok_or(ILLEGAL)?;
                Ok(())
            }
            b'P' => {
                let color = self.draw_number(m)?.ok_or(ILLEGAL)?;
                if m.need()? != b',' {
                    return Err(ILLEGAL);
                }
                let border = self.draw_number(m)?.ok_or(ILLEGAL)?;
                let (color, border) = (self.color_of(color as u8)?, self.color_of(border as u8)?);
                let start = self.graphics.place(self.graphics.at).ok_or(ILLEGAL)?;
                self.fill(start, &Tile::plain(color), border)
            }
            _ => Err(ILLEGAL),
        }
    }

    /// The number behind a command, if there is one.
    fn draw_number(&mut self, m: &mut Macro) -> R<Option<i16>> {
        match m.next() {
            None => Ok(None),
            Some(c) if matches!(c, b'0'..=b'9' | b'+' | b'-' | b'=') => {
                Ok(Some(self.macro_number(c, m)? as i16))
            }
            // "U;" moves by nothing, "U" by one.
            Some(b';') => Ok(Some(0)),
            Some(b'A'..=b'Z') => {
                m.at -= 1;
                Ok(None)
            }
            Some(_) => Err(ILLEGAL),
        }
    }

    /// DOMOVR
    fn draw_by(&mut self, dx: i16, dy: i16, pen: &mut Pen) -> R<()> {
        let scale = self.graphics.scale;
        let (dx, dy) = (quarter(dx, scale), quarter(dy, scale));
        // The source rounds every move by itself. 3.23 keeps what is lost for the next move,
        // from one DRAW to the next too.
        let ratio = f64::from(self.aspect()) / 256.0;
        let (x, y) = (f64::from(dx), f64::from(dy));
        let (dx, dy) = match self.graphics.angle {
            Angle::Quarters(0) => (x, y),
            Angle::Quarters(1) => (y / ratio, -x * ratio),
            Angle::Quarters(2) => (-x, -y),
            Angle::Quarters(_) => (-y / ratio, x * ratio),
            Angle::Degrees(d) => {
                let (sin, cos) = f64::from(d).to_radians().sin_cos();
                (x * cos + y * sin / ratio, y * cos - x * sin * ratio)
            }
        };
        let old = self.graphics.rest;
        let (dx, dy) = (dx + old.0, dy + old.1);
        // Halves go up. As f32 they are halves.
        let round = |v: f64| (v as f32 + 0.5).floor();
        let (wx, wy) = (round(dx), round(dy));
        let stay = pen.stay;
        let (x, y) = self.graphics.at;
        let to = (x.wrapping_add(wx as i16), y.wrapping_add(wy as i16));
        self.draw_to(to, pen)?;
        self.graphics.rest = if stay {
            old
        } else {
            (dx - f64::from(wx), dy - f64::from(wy))
        };
        Ok(())
    }

    /// DRWABS
    fn draw_to(&mut self, to: Point, pen: &mut Pen) -> R<()> {
        let old = std::mem::take(pen);
        if !old.up {
            let color = self.graphics.color;
            self.draw_line(to, self.graphics.at, color, &mut 0xFFFF)?;
        }
        if !old.stay {
            // The coordinates of WINDOW do not follow.
            self.graphics.at = to;
            self.graphics.rest = (0.0, 0.0);
        }
        Ok(())
    }
}

/// What a circle or a part of it needs for every point.
struct Arc {
    center: Point,
    color: u8,
    /// CNPNTS: points in an octant.
    points: u16,
    /// CSTCNT and CENCNT: where the arc starts and ends.
    first: u16,
    last: u16,
    /// CLINEF: lines from there to the center.
    lines: (bool, bool),
    /// CPLOTF: the arc is what is not between them.
    outside: bool,
    aspect: u16,
    /// CSCLXY: the aspect ratio is for x.
    wide: bool,
}

/// DRWFLG
#[derive(Default)]
struct Pen {
    /// B
    up: bool,
    /// N
    stay: bool,
}

/// SCALE: times n/256, rounded.
fn scaled(v: u16, n: u16) -> u16 {
    match n & 0xFF {
        0 if n == 0 => 0,
        0 => v,
        low => ((u32::from(v) * u32::from(low) + 128) >> 8) as u16,
    }
}

/// DSCLDE: S is in quarters. 0 stands for 4.
fn quarter(v: i16, scale: u8) -> i16 {
    if scale == 0 {
        return v;
    }
    (v.wrapping_mul(scale.into())) / 4
}

impl Painter<'_> {
    /// SCANR: skip up to `skip` points of the border, then paint to the right. Returns where
    /// painting began, how many points were painted, what is left of `skip`, and if any changed.
    fn right(&mut self, mut x: i32, y: i32, mut skip: i32) -> (i32, i32, i32, bool) {
        while x <= self.view.2 && self.at_border(x, y) {
            skip -= 1;
            if skip == 0 {
                return (x, 0, 0, false);
            }
            x += 1;
        }
        let (start, mut changed) = (x, false);
        while x <= self.view.2 && !self.at_border(x, y) {
            changed |= self.paint(x, y);
            x += 1;
        }
        (start, x - start, skip, changed)
    }

    /// SCANL: paint to the left of `x`.
    fn left(&mut self, mut x: i32, y: i32) -> (i32, bool) {
        let (start, mut changed) = (x, false);
        while x > self.view.0 && !self.at_border(x - 1, y) {
            x -= 1;
            changed |= self.paint(x, y);
        }
        (start - x, changed)
    }

    /// The first row, and what follows from it.
    fn start(&mut self, x: i32, y: i32) -> VecDeque<Entry> {
        let mut queue = VecDeque::new();
        let (start, count, _, _) = self.right(x, y, 1);
        if count == 0 {
            return queue;
        }
        let (left, _) = self.left(start, y);
        let first = |up| Entry {
            x: start - left,
            y,
            count: count + left,
            up,
        };
        queue.push_back(first(true));
        queue.push_back(first(false));
        queue
    }

    /// The main loop of PAINT, a part of it. More than `room` entries do not fit.
    fn go_on(&mut self, queue: &mut VecDeque<Entry>, room: usize) -> R<()> {
        for _ in 0..1000 {
            let Some(entry) = queue.pop_front() else {
                break;
            };
            if queue.len() > room {
                return Err(BasicError::OUT_OF_MEMORY.into());
            }
            let Entry {
                mut x,
                y,
                count,
                up,
            } = entry;
            let y = if up { y - 1 } else { y + 1 };
            if y < self.view.1 || y > self.view.3 {
                continue;
            }
            let mut skip = count;
            let mut first = true;
            loop {
                // PNTLP2, PNTLP4
                let (start, moved, left_over, changed) = self.right(x, y, skip);
                if moved == 0 {
                    break;
                }
                let (mut from, mut length, mut any) = (start, moved, changed);
                if first {
                    let (left, left_changed) = self.left(start, y);
                    any |= left_changed;
                    if left_changed && left > 1 {
                        // The part that hangs over goes back as well.
                        queue.push_back(Entry {
                            x: start - left,
                            y,
                            count: left - 1,
                            up: !up,
                        });
                    }
                    from -= left;
                    length += left;
                    first = false;
                }
                if any {
                    queue.push_back(Entry {
                        x: from,
                        y,
                        count: length,
                        up,
                    });
                }
                skip = left_over - moved;
                x = start + moved;
                if skip < -1 {
                    let over = -skip - 1;
                    queue.push_back(Entry {
                        // At the edge the scan ends on the last point, not behind it.
                        x: x.min(self.view.2) - over,
                        y,
                        count: over,
                        up: !up,
                    });
                }
                if skip <= 0 {
                    break;
                }
            }
        }
        Ok(())
    }
}
