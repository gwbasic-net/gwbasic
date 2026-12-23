//! The text screen and its line editor. Port of SCNDRV.ASM, which says what a "logical line"
//! is: rows that run into each other because the text wrapped. The rows' terminators are what
//! lets Enter read back a line that was typed, listed or edited anywhere on the screen.
//!
//! Rows and columns count from 1 as in the source. A cursor behind the last column is legal:
//! the next character wraps.

use crate::canvas::Canvas;

/// One character with its color attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: u8,
    pub attr: u8,
}

/// How a row ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// End of the logical line.
    Line,
    /// A line feed inside the logical line.
    Feed,
    /// Goes on in the next row.
    Wrap,
    /// The same, but the last column is empty.
    NullWrap,
}

pub const ROWS: u8 = 25;
/// The window's last row. The one below shows the function keys.
const BOTTOM: u8 = 24;
/// What 3.23 writes behind "Ok". It looks like a blank.
const MARK: u8 = 255;
/// No row. Compares greater than all others.
const NONE: u8 = 255;

/// The control functions of FUNTAB, by their codes.
pub mod ctl {
    pub const BACK_WORD: u8 = 2;
    pub const CLEAR_TO_END: u8 = 5;
    pub const NEXT_WORD: u8 = 6;
    pub const BACKSPACE: u8 = 8;
    pub const TAB: u8 = 9;
    pub const LINE_FEED: u8 = 10;
    pub const HOME: u8 = 11;
    pub const CLEAR: u8 = 12;
    pub const RETURN: u8 = 13;
    pub const APPEND: u8 = 14;
    pub const INSERT: u8 = 18;
    pub const DELETE_LINE: u8 = 21;
    pub const RIGHT: u8 = 28;
    pub const LEFT: u8 = 29;
    pub const UP: u8 = 30;
    pub const DOWN: u8 = 31;
    pub const DELETE: u8 = 127;
}

#[derive(Debug, Clone)]
pub struct Screen {
    /// LINLEN
    width: u8,
    cells: Vec<Cell>,
    /// The picture in the graphics modes. All text is drawn into it.
    pub canvas: Option<Canvas>,
    /// WDTOP and WDBOT: the rows of VIEW PRINT.
    top: u8,
    bottom: u8,
    /// CSRX, CSRY
    col: u8,
    row: u8,
    pub attr: u8,
    pub cursor: bool,
    /// LINTTB: last column and terminator of each row; entry 0 is not used.
    ends: [(u8, End); 27],
    /// TRMNUL: rows with "Ok", which a new line of input replaces.
    marked: [bool; 27],
    /// TRMCUR: the entry `set_end` writes.
    end_at: u8,
    /// F_INST
    pub insert: bool,
    /// Waiting for a line. Only then the graphics modes have a cursor.
    pub typing: bool,
    /// F_EDIT
    editing: bool,
    /// F_CRET: the last character was a carriage return.
    after_cr: bool,
    /// FSTLIN, FSTCOL and LSTLIN, LSTCOL: what belongs to the answer of an INPUT.
    first: (u8, u8),
    last: (u8, u8),
}

type Pos = (u8, u8);

impl Default for Screen {
    fn default() -> Self {
        Screen::new(80)
    }
}

impl Screen {
    pub fn new(width: u8) -> Self {
        let blank = Cell { ch: b' ', attr: 7 };
        Screen {
            width,
            cells: vec![blank; usize::from(width) * usize::from(ROWS)],
            canvas: None,
            top: 1,
            bottom: BOTTOM,
            col: 1,
            row: 1,
            attr: 7,
            cursor: true,
            ends: [(0, End::Line); 27],
            marked: [false; 27],
            end_at: 1,
            insert: false,
            typing: false,
            editing: false,
            after_cr: false,
            first: (0, 0),
            last: (NONE, 0),
        }
    }

    pub fn width(&self) -> u8 {
        self.width
    }
    pub fn row(&self) -> u8 {
        self.row
    }
    /// SCNPOS: 1 to the width.
    pub fn col(&self) -> u8 {
        self.col.min(self.width)
    }
    /// The next character goes to the next row.
    pub fn full(&self) -> bool {
        self.col > self.width
    }
    pub fn cell(&self, row: u8, col: u8) -> Cell {
        self.cells[self.at(row, col)]
    }
    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub(crate) fn cells_mut(&mut self) -> &mut [Cell] {
        &mut self.cells
    }

    /// Exchange the text with another page of the same size.
    pub fn swap_cells(&mut self, page: &mut Vec<Cell>) {
        std::mem::swap(&mut self.cells, page);
    }

    fn at(&self, row: u8, col: u8) -> usize {
        usize::from(row - 1) * usize::from(self.width) + usize::from(col - 1)
    }

    /// SCROUT
    fn put(&mut self, row: u8, col: u8, ch: u8) {
        let attr = self.attr;
        self.put_cell(row, col, Cell { ch, attr });
    }

    fn put_cell(&mut self, row: u8, col: u8, cell: Cell) {
        let i = self.at(row, col);
        self.cells[i] = cell;
        if let Some(c) = &mut self.canvas {
            let ink = if c.is_ega() { cell.attr & 15 } else { c.ink };
            c.character(u16::from(row) - 1, u16::from(col) - 1, cell.ch, ink);
        }
    }

    /// The character that the picture shows, or 0: the BIOS compares it with its own.
    pub fn seen(&self, row: u8, col: u8) -> Cell {
        match &self.canvas {
            None => self.cell(row, col),
            Some(c) => Cell {
                ch: c.recognize(u16::from(row) - 1, u16::from(col) - 1),
                attr: 0,
            },
        }
    }

    /// VIEW PRINT is not in use.
    pub fn whole(&self) -> bool {
        (self.top, self.bottom) == (1, BOTTOM)
    }

    /// VIEW PRINT: the cursor goes to the first of the rows.
    pub fn set_rows(&mut self, top: u8, bottom: u8) {
        (self.top, self.bottom) = (top, bottom);
        (self.row, self.col) = (top, 1);
    }

    /// SCNLOC
    pub fn locate(&mut self, row: u8, col: u8) {
        (self.row, self.col) = (row, col);
    }

    /// What CLS leaves: the background color only.
    fn blank(&self) -> Cell {
        Cell {
            ch: b' ',
            attr: self.attr & 0x70 | 7,
        }
    }

    /// CLS: the window, or with `all` the last row too.
    pub fn clear(&mut self, all: bool) {
        let last = if all && self.whole() {
            ROWS
        } else {
            self.bottom
        };
        let blank = self.blank();
        let (a, b) = (self.at(self.top, 1), self.at(last, self.width));
        self.cells[a..=b].fill(blank);
        if let Some(c) = &mut self.canvas {
            c.clear_rows(u16::from(self.top) - 1, (last + 1 - self.top).into());
        }
        self.ends = [(0, End::Line); 27];
        self.marked = [false; 27];
        (self.row, self.col) = (self.top, 1);
    }

    /// Text in the last row, outside the window.
    pub fn status(&mut self, cells: impl IntoIterator<Item = Cell>) {
        let blank = Cell {
            ch: b' ',
            attr: self.attr,
        };
        let cells = cells.into_iter().chain(std::iter::repeat(blank));
        for (col, cell) in (1..=self.width).zip(cells) {
            self.put_cell(ROWS, col, cell);
        }
    }

    // ---- terminators ----

    /// SCNRDT
    fn end(&mut self, row: u8) -> (u8, End) {
        self.end_at = row;
        self.ends[usize::from(row)]
    }

    /// SCNRTL: an empty last column is not counted.
    fn end_text(&mut self, row: u8) -> (u8, End) {
        let (col, end) = self.end(row);
        (col.saturating_sub(u8::from(end == End::NullWrap)), end)
    }

    /// SCNWTT
    fn set_end(&mut self, col: u8, end: End) {
        self.ends[usize::from(self.end_at)] = (col, end);
    }

    // ---- scrolling ----

    fn copy_rows(&mut self, from: u8, to: u8, n: u8) {
        let (a, w) = (self.at(from, 1), usize::from(self.width));
        let b = self.at(to, 1);
        self.cells.copy_within(a..a + usize::from(n) * w, b);
        if let Some(c) = &mut self.canvas {
            c.copy_rows(u16::from(from) - 1, u16::from(to) - 1, n.into());
        }
    }

    /// PLINIT: the row ends before `col`.
    fn clear_row(&mut self, row: u8, col: u8) {
        self.end(row);
        self.set_end(col - 1, End::Line);
        self.marked[usize::from(row)] = false;
        for col in col..=self.width {
            self.put(row, col, b' ');
        }
    }

    /// Draw cells again that have moved.
    fn redraw(&mut self, row: u8, from: u8, to: u8) {
        if self.canvas.is_some() {
            for col in from..=to.min(self.width) {
                self.put_cell(row, col, self.cell(row, col));
            }
        }
    }

    /// TSTSCR: what points into the moved rows moves along.
    fn follow(&mut self, top: u8, bottom: u8, by: i8) {
        let shift = |row: &mut u8| {
            if (top..=bottom).contains(row) {
                *row = row.wrapping_add_signed(by);
            }
        };
        shift(&mut self.row);
        shift(&mut self.first.0);
        shift(&mut self.last.0);
        self.row = self.row.clamp(self.top, self.bottom);
    }

    /// SCRLU1: rows `top` to `bottom` move up by one.
    fn scroll_up(&mut self, top: u8, bottom: u8) {
        if bottom > top {
            self.copy_rows(top + 1, top, bottom - top);
            self.follow(top, bottom, -1);
            let (t, b) = (usize::from(top), usize::from(bottom));
            self.ends.copy_within(t + 1..=b, t);
            self.marked.copy_within(t + 1..=b, t);
        }
        self.clear_row(bottom, 1);
    }

    /// SCRDTT
    fn ends_down(&mut self, top: u8, bottom: u8) {
        let (t, b) = (usize::from(top), usize::from(bottom));
        self.ends.copy_within(t..b, t + 1);
        self.ends[t] = (0, End::Line);
        self.marked.copy_within(t..b, t + 1);
        self.marked[t] = false;
        let (col, end) = self.end_text(self.bottom);
        self.set_end(col.saturating_sub(u8::from(end == End::Feed)), End::Line);
    }

    /// SCRLD0: open an empty row.
    fn scroll_down(&mut self, top: u8) {
        if top < self.bottom {
            self.copy_rows(top, top + 1, self.bottom - top);
            self.follow(top + 1, self.bottom - 1, 1);
            self.ends_down(top, self.bottom);
        }
        self.clear_row(top, 1);
    }

    // ---- cursor steps ----

    /// CSRUP, CSRDWN
    fn above(&self, row: u8) -> Option<u8> {
        (self.top + 1..=self.bottom).contains(&row).then(|| row - 1)
    }
    fn below(&self, row: u8) -> Option<u8> {
        (self.top..self.bottom).contains(&row).then_some(row + 1)
    }

    /// CSRADV
    fn right(&self, (row, col): Pos) -> Option<Pos> {
        if col < self.width {
            return Some((row, col + 1));
        }
        Some((self.below(row)?, 1))
    }

    /// CSRREG
    fn left(&self, (row, col): Pos) -> Option<Pos> {
        if col > 1 {
            return Some((row, col - 1));
        }
        Some((self.above(row)?, self.width))
    }

    /// LCSADV: within the logical line. Err tells if it stopped at the end of the answer.
    fn next(&mut self, pos: Pos) -> Result<Pos, bool> {
        let (row, col) = pos;
        if row == self.last.0 && col >= self.last.1 {
            self.end(row);
            return Err(true);
        }
        let (end_col, end) = self.end(row);
        if end == End::Line && end_col <= col {
            return Err(false);
        }
        let (r, c) = self.right(pos).ok_or(false)?;
        if end_col >= c {
            return Ok((r, c));
        }
        Ok((r + 1, 1))
    }

    /// LCSREG. Err holds the position it leaves, and if it stopped at the answer's start.
    fn prev(&mut self, pos: Pos) -> Result<Pos, (Pos, bool)> {
        let (row, col) = pos;
        if row == self.first.0 && col <= self.first.1 {
            return Err((pos, true));
        }
        let new = self.left(pos).ok_or((pos, false))?;
        if new.0 != row && self.end(new.0).1 == End::Line {
            return Err(((row, 1), false));
        }
        Ok(new)
    }

    /// LSTART
    fn start(&mut self, mut row: u8) -> Pos {
        loop {
            if row == self.first.0 {
                return self.first;
            }
            match self.above(row) {
                Some(up) if self.end(up).1 != End::Line => row = up,
                _ => return (row, 1),
            }
        }
    }

    // ---- making room ----

    /// MKRMNL: see that there is a row after the logical line. Returns where `row` is then.
    fn open_row(&mut self, row: u8) -> Option<u8> {
        let mut r = row.min(ROWS);
        while r < self.bottom && self.end(r).1 != End::Line {
            r += 1;
        }
        if r > self.bottom {
            return None;
        }
        if r < self.bottom {
            if self.editing {
                self.scroll_down(row + 1);
            }
            return Some(row);
        }
        if self.editing {
            // The line itself must not leave the window.
            let mut up = row;
            loop {
                up = self.above(up)?;
                if self.end(up).1 == End::Line {
                    break;
                }
            }
        }
        self.scroll_up(self.top, row.min(self.bottom));
        self.above(row)
    }

    /// MVCHLN: move the text at `col` one to the right. Returns what falls off the row.
    fn shift(&mut self, row: u8, col: u8) -> Option<Cell> {
        let limit = if row == self.last.0 {
            self.last.1
        } else {
            self.width
        };
        let (mut end_col, end) = self.end_text(row);
        let mut lost = None;
        let new_end;
        if end_col < col {
            // MVCH30: behind the text
            let need = if end == End::Feed { col + 1 } else { col };
            if need > self.width {
                lost = Some(Cell {
                    ch: b' ',
                    attr: self.attr,
                });
            }
            new_end = need.min(self.width);
        } else {
            if row == self.last.0 {
                end_col = end_col.min(limit);
            }
            if end_col >= self.width {
                lost = Some(self.cell(row, end_col));
                end_col -= 1;
            }
            if end_col >= col {
                let (a, b) = (self.at(row, col), self.at(row, end_col));
                self.cells.copy_within(a..=b, a + 1);
                self.redraw(row, col, end_col + 1);
                new_end = end_col + 1;
            } else {
                new_end = col;
            }
        }
        // MVCH23
        let (old, end) = self.end(row);
        let (mut new_end, mut kind) = (new_end, end);
        if lost.is_some() || matches!(end, End::Wrap | End::NullWrap) {
            kind = End::Wrap;
            if new_end != self.width && lost.is_some() {
                kind = End::NullWrap;
                new_end = self.width;
                self.put(row, new_end, b' ');
            }
        }
        if old <= new_end {
            self.set_end(new_end, kind);
        }
        if row == self.last.0 && new_end > self.last.1 {
            self.last.1 = new_end;
        }
        lost
    }

    /// LFWRAP: the line feed at the end of `row` moves to a row of its own.
    fn wrap_feed(&mut self, row: u8) -> Option<u8> {
        let r = self.open_row(row + 1)?;
        // SCRDLN
        if r < ROWS {
            self.copy_rows(r, r + 1, 1);
            self.ends_down(r, r + 1);
        }
        self.clear_row(r, 1);
        self.end(r);
        self.set_end(1, End::Feed);
        self.end(r - 1);
        Some(r - 1)
    }

    /// MKRMCH: open one column, wrapping what falls off to the rows below. Returns where
    /// `row` is then.
    fn open_column(&mut self, row: u8, col: u8) -> u8 {
        let (mut r, mut c, mut down) = (row, col, 0);
        let mut carry: Option<Cell> = None;
        loop {
            let (end_col, end) = self.end(r);
            let lost = self.shift(r, c);
            if let Some(cell) = carry {
                self.put_cell(r, 1, cell);
            }
            if lost.is_none() {
                break;
            }
            carry = lost;
            let room = match end {
                End::Line => self.open_row(r),
                End::Feed => match self.wrap_feed(r) {
                    Some(r) => return r - down,
                    None => None,
                },
                _ => Some(r),
            };
            let Some(new) = room else {
                // MKRMCQ
                let (col, _) = self.end(r);
                self.set_end(col, End::Line);
                break;
            };
            r = new;
            if r == self.last.0 {
                let kept = end_col.saturating_sub(1 + u8::from(end == End::NullWrap));
                if kept < self.last.1 {
                    self.last = (r + 1, 0);
                }
            }
            r += 1;
            c = 1;
            down += 1;
        }
        r - down
    }

    // ---- characters ----

    /// CHWRAP: where the next character goes. Moves the cursor behind it.
    fn place(&mut self) -> Pos {
        let (mut row, mut col) = (self.row, self.col);
        let (mut end_col, mut end) = self.end(row);
        // Terminates the row, unless the way there has done it.
        let mut write = true;
        if col <= self.width {
            if self.insert {
                row = self.open_column(row, col);
                (end_col, end) = self.end(row);
            }
            match end {
                End::Feed if col < self.width => {
                    if end_col <= col + 1 {
                        self.set_end(col + 1, End::Feed);
                    }
                    write = false;
                }
                End::Feed => {
                    // WRAPLF
                    row = self.open_column(row, self.width);
                    write = false;
                }
                End::NullWrap if col == self.width => end = End::Wrap,
                _ => {}
            }
        } else {
            let room = match end {
                End::Line => self.open_row(row),
                End::Feed => {
                    row = self.open_column(row, self.width);
                    self.end(row);
                    self.set_end(self.width, End::NullWrap);
                    Some(row)
                }
                _ => Some(row),
            };
            if let Some(r) = room {
                // CHWRWP
                row = r;
                self.end(row);
                self.set_end(self.width, End::Wrap);
                if row == self.last.0 {
                    self.last = (row + 1, 0);
                }
                row += 1;
                col = 1;
                if self.insert {
                    row = self.open_column(row, 1);
                }
                (end_col, end) = self.end(row);
                if end == End::Feed && end_col <= 2 {
                    self.set_end(2, End::Feed);
                }
            } else {
                col = self.width;
            }
        }
        if write && end_col <= col {
            self.end(row);
            self.set_end(col, end);
        }
        // CHWRP9
        if row == self.last.0 && col >= self.last.1 {
            self.last.1 = col;
        }
        if row == self.first.0 && col < self.first.1 {
            self.first.1 = col;
        }
        (self.row, self.col) = (row, col + 1);
        if self.col > self.width && self.end(row).1 != End::Line {
            (self.row, self.col) = (row + 1, 1);
        }
        (row, col)
    }

    /// SCNOUT for a character that is shown.
    pub fn show(&mut self, ch: u8) {
        let (row, col) = self.place();
        self.put(row, col, ch);
        self.after_cr = false;
    }

    /// Mark the row as a prompt.
    pub fn mark(&mut self) {
        self.show(MARK);
        self.marked[usize::from(self.row)] = true;
    }

    /// CTLDSP: one of the functions in FUNTAB.
    pub fn control(&mut self, code: u8) {
        use ctl::*;
        // CTLITB: these end insert mode.
        if matches!(
            code,
            DELETE_LINE
                | CLEAR
                | NEXT_WORD
                | BACK_WORD
                | APPEND
                | 1
                | CLEAR_TO_END
                | 7
                | HOME
                | RIGHT
                | LEFT
                | UP
                | DOWN
        ) {
            self.insert = false;
        }
        let pos = (self.row, self.col);
        let new = match code {
            BACK_WORD => self.back_word(pos),
            CLEAR_TO_END => self.truncate(pos),
            NEXT_WORD => self.next_word(pos),
            BACKSPACE => self.backspace(pos),
            TAB => self.tab(pos),
            LINE_FEED => self.line_feed(pos),
            HOME => (1, 1),
            CLEAR => {
                self.clear(false);
                (1, 1)
            }
            RETURN => self.carriage_return(pos),
            APPEND => self.append(pos),
            INSERT => {
                self.insert = !self.insert;
                pos
            }
            DELETE_LINE => {
                let start = self.start(pos.0);
                self.truncate(start)
            }
            23 => self.delete_word(pos),
            26 => self.clear_below(pos),
            RIGHT => match self.right(pos) {
                Some(p) => {
                    self.moved(p);
                    p
                }
                None => pos,
            },
            LEFT => self.stepped(self.left(pos), pos),
            UP => self.stepped(self.above(pos.0).map(|r| (r, pos.1)), pos),
            DOWN => self.stepped(self.below(pos.0).map(|r| (r, pos.1)), pos),
            DELETE => self.delete(pos),
            _ => pos,
        };
        (self.row, self.col) = new;
        self.after_cr = code == RETURN;
    }

    /// UPDPOS: the cursor was here, so this belongs to the answer.
    fn moved(&mut self, (row, col): Pos) {
        let before = col - 1;
        if row > self.last.0 && self.start(row).0 <= self.last.0 {
            self.last = (row, before);
        }
        if row == self.last.0 && before > self.last.1 {
            self.last.1 = before;
        }
        if row == self.first.0 && col < self.first.1 {
            self.first.1 = col;
        }
    }

    /// WCSRET
    fn stepped(&mut self, to: Option<Pos>, from: Pos) -> Pos {
        let Some(p) = to else { return from };
        if self.end(p.0).0 >= p.1 {
            self.moved(p);
        }
        p
    }

    fn tab(&mut self, (mut row, mut col): Pos) -> Pos {
        if self.insert {
            loop {
                self.show(b' ');
                (row, col) = (self.row, self.col);
                if col > self.width || (col - 1) % 8 == 0 {
                    return (row, col);
                }
            }
        }
        if col >= self.width {
            if row >= self.bottom {
                return (row, col);
            }
            (row, col) = (row + 1, 1);
        } else {
            // From the last column of a zone 3.23 skips one.
            col = (col / 8 * 8 + 9).min(self.width + 1);
        }
        self.moved((row, col));
        (row, col)
    }

    // ---- words ----

    /// ANCHK
    fn in_word(&self, (row, col): Pos) -> bool {
        col <= self.width && self.cell(row, col).ch.is_ascii_alphanumeric()
    }

    /// FWDWDL: the next word in this logical line. `between` is false inside a word.
    /// Err is where the line ends.
    fn word_in_line(&mut self, mut pos: Pos, mut between: bool) -> Result<Pos, Pos> {
        loop {
            match self.in_word(pos) {
                true if between => return Ok(pos),
                false => between = true,
                true => {}
            }
            match self.next(pos) {
                Ok(p) => pos = p,
                Err(false) => return Err(pos),
                Err(true) => {
                    if self.end(pos.0).0 <= pos.1 {
                        return Err(pos);
                    }
                    self.last.0 = NONE;
                    between = true;
                    match self.next(pos) {
                        Ok(p) => pos = p,
                        Err(_) => return Err(pos),
                    }
                }
            }
        }
    }

    fn next_word(&mut self, from: Pos) -> Pos {
        let last = self.last;
        if from.0 == last.0 && from.1 >= last.1 {
            self.last.0 = NONE;
        }
        let mut pos = from;
        let mut between = false;
        loop {
            match self.word_in_line(pos, between) {
                Ok(p) => {
                    self.last = last;
                    self.moved(p);
                    return p;
                }
                Err(p) => match self.below(p.0) {
                    Some(row) => (pos, between) = ((row, 1), true),
                    None => {
                        self.last = last;
                        return from;
                    }
                },
            }
        }
    }

    fn back_word(&mut self, from: Pos) -> Pos {
        let first = self.first;
        if from.0 == first.0 && from.1 <= first.1 {
            self.first.0 = 0;
        }
        let found = self.word_before(from).unwrap_or(from);
        self.first = first;
        self.moved(found);
        found
    }

    /// The start of the word that ends before `pos`, in this line or one above it.
    fn word_before(&mut self, mut pos: Pos) -> Option<Pos> {
        // Back over what is between words.
        loop {
            match self.prev(pos) {
                Ok(p) => pos = p,
                Err((_, true)) => {
                    self.first.0 = 0;
                    continue;
                }
                Err(((mut row, _), false)) => {
                    // BCKWD8: the previous line with something in it
                    pos = loop {
                        row = self.above(row)?;
                        let end = self.end(row).0;
                        if end > 0 {
                            break (row, end);
                        }
                    };
                }
            }
            if self.in_word(pos) {
                break;
            }
        }
        // To its start.
        while let Ok(p) = self.prev(pos) {
            if !self.in_word(p) {
                break;
            }
            pos = p;
        }
        Some(pos)
    }

    // ---- deleting ----

    /// LTRUNC
    fn truncate(&mut self, pos: Pos) -> Pos {
        let (row, col) = pos;
        let (_, mut end) = self.end_text(row);
        if col <= self.width {
            self.clear_row(row, col);
        }
        if row == self.last.0 {
            return pos;
        }
        let r = row + 1;
        while end != End::Line && r <= self.bottom {
            end = self.end_text(r).1;
            if r == self.last.0 {
                self.clear_row(r, 1);
                break;
            }
            self.scroll_up(r, self.bottom);
        }
        pos
    }

    /// WERASE
    fn clear_below(&mut self, pos: Pos) -> Pos {
        if pos.1 <= self.width {
            self.clear_row(pos.0, pos.1);
        }
        for r in pos.0 + 1..=self.bottom {
            self.clear_row(r, 1);
        }
        pos
    }

    fn backspace(&mut self, pos: Pos) -> Pos {
        let (row, col) = match self.prev(pos) {
            Ok(p) | Err((p, _)) => p,
        };
        let (end, _) = self.end_text(row);
        if col <= end {
            return self.delete((row, col));
        }
        // Behind the text there is nothing to delete.
        (row, col)
    }

    /// CDELET: the character at the cursor. The rest of the logical line moves up.
    fn delete(&mut self, pos: Pos) -> Pos {
        if pos.1 <= self.width {
            self.remove(pos, 1);
        }
        pos
    }

    fn delete_word(&mut self, pos: Pos) -> Pos {
        let mut at = pos;
        if at.1 > self.width {
            match self.right(at) {
                Some(p) => at = p,
                None => return pos,
            }
        }
        if at.0 == self.last.0 && at.1 >= self.last.1 {
            return at;
        }
        let last = self.last;
        let word = self.word_in_line(at, false);
        self.last = last;
        // Without another word the terminator goes too.
        let to = word.unwrap_or_else(|(r, c)| (r, c + 1));
        let mut n = 0u16;
        for r in at.0..=to.0 {
            let from = if r == at.0 { at.1 } else { 1 };
            let end = if r == to.0 {
                to.1
            } else {
                self.end_text(r).0 + 1
            };
            n += u16::from(end.saturating_sub(from));
        }
        self.remove(at, n);
        at
    }

    /// CDELLG: take `n` characters out of the logical line at `pos`.
    fn remove(&mut self, pos: Pos, n: u16) {
        for _ in 0..n {
            self.remove_one(pos);
        }
    }

    fn remove_one(&mut self, (row, col): Pos) {
        let (mut r, mut c) = (row, col);
        loop {
            let (end_col, end) = self.end_text(r);
            let answer_ends = r == self.last.0;
            let limit = if answer_ends {
                end_col.min(self.last.1.max(c))
            } else {
                end_col
            };
            if c > end_col {
                if end != End::Feed || c != end_col + 1 {
                    return;
                }
            } else {
                // CDELPH
                let (a, b) = (self.at(r, c), self.at(r, limit));
                self.cells.copy_within(a + 1..=b, a);
                self.redraw(r, c, limit);
                self.put(r, limit, b' ');
            }
            if answer_ends {
                self.last.1 = self.last.1.saturating_sub(1);
                if self.last.1 < end_col {
                    self.end(r);
                    if end == End::Line {
                        self.set_end(end_col - u8::from(c <= end_col), End::Line);
                    }
                }
                return;
            }
            match end {
                End::Line => {
                    self.end(r);
                    let left = end_col - 1;
                    self.set_end(left, End::Line);
                    if left == 0 && r > row {
                        // CDLGNL: an empty rest disappears.
                        let (up_col, up) = self.end(r - 1);
                        if up != End::Line && up != End::Feed {
                            self.set_end(up_col, End::Line);
                        }
                        self.scroll_up(r, self.bottom);
                    }
                    return;
                }
                End::Feed if c < end_col => {
                    self.end(r);
                    self.set_end(end_col - 1, End::Feed);
                    return;
                }
                _ => {}
            }
            // CDUNWP: the first character of the next row fills the gap.
            let gap = if end == End::Feed { c } else { end_col };
            let (next_col, next_end) = self.end_text(r + 1);
            if next_col == 0 {
                self.end(r);
                self.set_end(gap.saturating_sub(1), next_end);
                self.scroll_up(r + 1, self.bottom);
                return;
            }
            let cell = self.cell(r + 1, 1);
            self.put_cell(r, gap, cell);
            if r + 1 == self.last.0 && self.last.1 <= 1 {
                self.last = (r, gap);
            }
            self.end(r);
            if gap == self.width {
                self.set_end(gap, End::Wrap);
            } else {
                self.set_end(self.width, End::NullWrap);
            }
            r += 1;
            c = 1;
        }
    }

    // ---- line ends ----

    fn append(&mut self, (mut row, _): Pos) -> Pos {
        let mut end = self.end(row);
        while end.1 != End::Line && row < self.bottom {
            row += 1;
            end = self.end(row);
        }
        if end.0 >= self.width {
            return (row, end.0 + 1);
        }
        let p = self.right((row, end.0)).unwrap_or((row, end.0 + 1));
        self.moved(p);
        p
    }

    fn carriage_return(&mut self, (row, _): Pos) -> Pos {
        let (col, end) = self.end(row);
        let gone = matches!(end, End::Feed | End::NullWrap);
        self.set_end(col.saturating_sub(gone.into()), End::Line);
        (row, 1)
    }

    fn line_feed(&mut self, (mut row, mut col): Pos) -> Pos {
        if self.after_cr {
            // LFED90
            if row > self.bottom {
                self.scroll_up(self.top, self.bottom);
                return (self.bottom, 1);
            }
            let Some(r) = self.open_row(row) else {
                return (row.min(self.bottom), col);
            };
            return (self.below(r).unwrap_or(r), 1);
        }
        let (end_col, end) = self.end_text(row);
        if self.insert && end_col >= col {
            if row == self.last.0 {
                return (row, col);
            }
            // LFED10: what follows goes to the next row.
            let first = self.cell(row, col);
            self.put(row, col, b' ');
            let mut r = row;
            for c in col..=self.width {
                r = self.open_column(r, c);
            }
            row = r;
            self.clear_row(row, col);
            if row == self.bottom {
                return (row, col);
            }
            self.end(row);
            self.set_end(col, End::Feed);
            self.put_cell(row + 1, 1, first);
            return (row + 1, 1);
        }
        // LFED30: a line feed at the end of the row
        let at = if end == End::Feed {
            end_col
        } else {
            end_col + 1
        };
        if at > self.width {
            let Some(r) = self.wrap_feed(row) else {
                return (row.min(self.bottom), col);
            };
            row = r;
            if end == End::Line {
                self.end(row);
                self.set_end(self.width, End::Wrap);
            }
            if row == self.last.0 {
                self.last = (row + 1, 1);
            }
            row += 1;
            col = 1;
        } else {
            if end == End::Line {
                let Some(r) = self.open_row(row) else {
                    return (row.min(self.bottom), col);
                };
                row = r;
            }
            col = at;
            self.put(row, col, b' ');
        }
        self.end(row);
        self.set_end(col, End::Feed);
        if row == self.last.0 {
            self.last = (row + 1, 0);
        }
        (self.below(row).unwrap_or(row), 1)
    }

    // ---- reading a line ----

    /// SCNMRK: a line is about to be typed. `answer` for INPUT, `edit` after EDIT.
    pub fn begin(&mut self, answer: bool, edit: bool) {
        self.editing = true;
        let (mut row, mut col) = (self.row, self.col);
        if edit {
            (row, col) = self.start(row);
        } else if let Some(up) = self.above(row) {
            let (c, _) = self.end_text(up);
            self.set_end(c, End::Line);
        }
        let marked = !edit && self.marked[usize::from(row)];
        if marked && (1..=self.width).any(|c| self.cell(row, c).ch == MARK) {
            let start = self.start(row);
            (row, col) = self.truncate(start);
        }
        (self.row, self.col) = (row, col);
        if answer {
            self.first = (row, col);
            self.last = (row, col - 1);
        } else {
            self.first = (0, 0);
            self.last = (NONE, 0);
        }
    }

    /// Text written now opens rows as typing does.
    pub fn set_editing(&mut self, on: bool) {
        self.editing = on;
    }

    /// SCNRDL: the logical line at the cursor.
    pub fn read(&mut self, answer: bool) -> Vec<u8> {
        let mut row = self.row.min(self.bottom);
        while row != self.first.0 {
            match self.above(row) {
                Some(up) if self.end(up).1 != End::Line => row = up,
                _ => break,
            }
        }
        let mut col = 1;
        if answer && row == self.first.0 {
            col = self.first.1;
        }
        let mut line = Vec::new();
        while line.len() < 255 {
            if answer && (row, col) > self.last {
                break;
            }
            let (end_col, end) = self.end(row);
            if end == End::Feed && end_col == col {
                line.push(10);
            } else if end_col > col || end_col == col && end != End::NullWrap {
                line.push(self.cell(row, col).ch);
                if end == End::Line && end_col <= col {
                    break;
                }
            } else {
                if end == End::Line || row >= self.bottom {
                    break;
                }
                (row, col) = (row + 1, 1);
                continue;
            }
            match self.right((row, col)) {
                Some(p) => (row, col) = p,
                None => break,
            }
        }
        self.finish();
        line
    }

    /// SCNBRK, CLRFLG
    pub fn finish(&mut self) {
        self.first = (0, 0);
        self.last = (NONE, 0);
        self.after_cr = false;
        self.insert = false;
    }
}

impl Screen {
    /// 3.23 goes to the next row as soon as PRINT has filled one.
    pub fn wrap(&mut self) {
        if self.col <= self.width {
            return;
        }
        if let Some(row) = self.open_row(self.row) {
            self.end(row);
            self.set_end(self.width, End::Wrap);
            (self.row, self.col) = (row + 1, 1);
        }
    }
}
