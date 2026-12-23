//! The text screen in a terminal window, and the terminal's keys as those of a PC.

use crossterm::cursor::{Hide, MoveTo, Show};
use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use crossterm::style::{
    Attribute, Color, Print, SetAttribute, SetBackgroundColor, SetForegroundColor,
};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::{execute, queue};
use gw_core::cp437;
use gw_core::screen::{Cell, Screen, ROWS};
use gw_core::terminal::{Display, Key};
use std::collections::VecDeque;
use std::io::{self, BufWriter, Stdout, Write};
use std::time::Duration;

/// The PC's sixteen colors in the part of the 256 color palette that no theme changes.
const COLORS: [u8; 16] = [
    16, 19, 34, 37, 124, 127, 130, 248, 240, 63, 83, 87, 203, 207, 227, 231,
];

pub struct Term {
    out: BufWriter<Stdout>,
    glyphs: [char; 256],
    /// What the terminal shows.
    shown: Vec<Cell>,
    width: u8,
    cursor: Option<(u8, u8)>,
    pasted: VecDeque<Key>,
    /// Leave the last screen in the terminal at the end.
    keep: bool,
}

impl Term {
    pub fn new(keep: bool) -> io::Result<Self> {
        enable_raw_mode()?;
        let mut t = Term {
            out: BufWriter::new(io::stdout()),
            glyphs: cp437::table(),
            shown: Vec::new(),
            width: 0,
            cursor: None,
            pasted: VecDeque::new(),
            keep,
        };
        execute!(t.out, EnterAlternateScreen, EnableBracketedPaste, Hide)?;
        Ok(t)
    }

    fn draw(&mut self, s: &Screen) -> io::Result<()> {
        if self.shown.len() != s.cells().len() {
            queue!(
                self.out,
                SetAttribute(Attribute::Reset),
                Clear(ClearType::All)
            )?;
            self.width = s.width();
            self.shown = vec![
                Cell {
                    ch: b' ',
                    attr: 0xFF
                };
                s.cells().len()
            ];
        }
        let cursor = s.cursor.then(|| (s.row(), s.col()));
        let mut drawn = false;
        let mut attr = None;
        for row in 1..=ROWS {
            let mut next = 0;
            for col in 1..=self.width {
                let cell = s.cell(row, col);
                let i = usize::from(row - 1) * usize::from(self.width) + usize::from(col - 1);
                if self.shown[i] == cell {
                    continue;
                }
                self.shown[i] = cell;
                if !drawn {
                    queue!(self.out, Hide)?;
                    drawn = true;
                }
                if next != col {
                    queue!(self.out, MoveTo(u16::from(col - 1), u16::from(row - 1)))?;
                }
                if attr != Some(cell.attr) {
                    self.color(cell.attr)?;
                    attr = Some(cell.attr);
                }
                queue!(self.out, Print(self.glyphs[usize::from(cell.ch)]))?;
                next = col + 1;
            }
        }
        if drawn || cursor != self.cursor {
            match cursor {
                Some((row, col)) => queue!(
                    self.out,
                    MoveTo(u16::from(col - 1), u16::from(row - 1)),
                    Show
                )?,
                None => queue!(self.out, Hide)?,
            }
            self.cursor = cursor;
            self.out.flush()?;
        }
        Ok(())
    }

    fn color(&mut self, attr: u8) -> io::Result<()> {
        let color = |n: u8| Color::AnsiValue(COLORS[usize::from(n)]);
        queue!(
            self.out,
            SetAttribute(Attribute::Reset),
            SetForegroundColor(color(attr & 15)),
            SetBackgroundColor(color(attr >> 4 & 7))
        )?;
        if attr & 0x80 != 0 {
            queue!(self.out, SetAttribute(Attribute::SlowBlink))?;
        }
        Ok(())
    }

    /// The screen's text without what is empty at the end.
    fn text(&self) -> String {
        let mut text = String::new();
        if self.width > 0 {
            for row in self.shown.chunks(self.width.into()) {
                let line: String = row.iter().map(|c| self.glyphs[usize::from(c.ch)]).collect();
                text += line.trim_end();
                text += "\r\n";
            }
        }
        text.trim_end().to_string()
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        let text = if self.keep {
            self.text()
        } else {
            String::new()
        };
        // There is nobody left to tell about an error.
        let _ = execute!(
            self.out,
            SetAttribute(Attribute::Reset),
            DisableBracketedPaste,
            LeaveAlternateScreen,
            Show
        );
        if !text.is_empty() {
            let _ = write!(self.out, "{text}\r\n");
            let _ = self.out.flush();
        }
        let _ = disable_raw_mode();
    }
}

impl Display for Term {
    fn suspend(&mut self, on: bool) {
        // If this fails the next look at the keyboard finds out.
        if on {
            let _ = execute!(
                self.out,
                SetAttribute(Attribute::Reset),
                DisableBracketedPaste,
                LeaveAlternateScreen,
                Show
            );
            let _ = disable_raw_mode();
        } else {
            let _ = enable_raw_mode();
            let _ = execute!(self.out, EnterAlternateScreen, EnableBracketedPaste, Hide);
            self.shown.clear();
        }
    }

    fn update(&mut self, screen: &Screen) {
        // If the terminal is gone the next look at the keyboard finds out.
        let _ = self.draw(screen);
    }

    fn key(&mut self, wait: Duration) -> Option<Key> {
        if !wait.is_zero() {
            if let Some(k) = self.pasted.pop_front() {
                return Some(k);
            }
        }
        match event::poll(wait) {
            Ok(true) => {}
            Ok(false) => return None,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return None,
            Err(_) => return Some(Key::Closed),
        }
        match event::read() {
            Ok(Event::Key(k)) if k.kind != KeyEventKind::Release => {
                let key = key(k)?;
                if key == Key::Break {
                    self.pasted.clear();
                }
                Some(key)
            }
            Ok(Event::Paste(text)) => {
                let text = text.replace("\r\n", "\r").replace('\n', "\r");
                let keys = text.chars().filter_map(|c| match c {
                    '\r' | '\t' => Some(c as u8),
                    c => cp437::byte(c),
                });
                self.pasted.extend(keys.map(Key::Char));
                None
            }
            // Draw everything again.
            Ok(Event::Resize(..)) => {
                self.shown.clear();
                None
            }
            Ok(_) => None,
            Err(_) => Some(Key::Closed),
        }
    }
}

/// The scan codes of the letters, by the rows of the keyboard.
fn letter(c: char) -> Option<u8> {
    [(16, "qwertyuiop"), (30, "asdfghjkl"), (44, "zxcvbnm")]
        .iter()
        .find_map(|(first, row)| Some(first + row.find(c.to_ascii_lowercase())? as u8))
}

fn key(k: KeyEvent) -> Option<Key> {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let alt = k.modifiers.contains(KeyModifiers::ALT);
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    let either = |plain, with_ctrl| Key::Scan(if ctrl { with_ctrl } else { plain });
    Some(match k.code {
        KeyCode::Char(c) if ctrl => match c.to_ascii_lowercase() {
            'c' => Key::Break,
            c @ 'a'..='z' => Key::Char(c as u8 & 31),
            '[' => Key::Char(27),
            // Terminals send the codes 28 to 31 and crossterm names them so.
            '\\' | '4' => Key::Char(28),
            ']' | '5' => Key::Char(29),
            '^' | '6' => Key::Char(30),
            '_' | '7' | '-' => Key::Char(31),
            _ => return None,
        },
        KeyCode::Char(c) if alt => match c {
            '1'..='9' => Key::Scan(c as u8 - b'1' + 120),
            '0' => Key::Scan(129),
            // Option and b or f are the word keys of macOS terminals.
            _ => Key::Scan(letter(c)?),
        },
        KeyCode::Char(c) => Key::Char(cp437::byte(c)?),
        KeyCode::Enter => Key::Char(13),
        KeyCode::Tab => Key::Char(9),
        KeyCode::BackTab => Key::Scan(15),
        KeyCode::Backspace => Key::Char(8),
        KeyCode::Esc => Key::Char(27),
        KeyCode::Home => either(71, 119),
        KeyCode::Up => Key::Scan(72),
        KeyCode::PageUp => either(73, 132),
        KeyCode::Left => either(75, 115),
        KeyCode::Right => either(77, 116),
        KeyCode::End => either(79, 117),
        KeyCode::Down => Key::Scan(80),
        KeyCode::PageDown => either(81, 118),
        KeyCode::Insert => Key::Scan(82),
        KeyCode::Delete => Key::Scan(83),
        KeyCode::F(n @ 1..=10) => {
            let first = match (shift, ctrl, alt) {
                (true, ..) => 84,
                (_, true, _) => 94,
                (_, _, true) => 104,
                _ => 59,
            };
            Key::Scan(first + n - 1)
        }
        KeyCode::Pause => Key::Break,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_a_pc() {
        let k = |code, m| key(KeyEvent::new(code, m));
        let none = KeyModifiers::NONE;
        assert_eq!(k(KeyCode::Char('a'), none), Some(Key::Char(b'a')));
        assert_eq!(
            k(KeyCode::Char('c'), KeyModifiers::CONTROL),
            Some(Key::Break)
        );
        assert_eq!(
            k(KeyCode::Char('e'), KeyModifiers::CONTROL),
            Some(Key::Char(5))
        );
        assert_eq!(
            k(KeyCode::Char('p'), KeyModifiers::ALT),
            Some(Key::Scan(25))
        );
        assert_eq!(
            k(KeyCode::Char('m'), KeyModifiers::ALT),
            Some(Key::Scan(50))
        );
        assert_eq!(
            k(KeyCode::Left, KeyModifiers::CONTROL),
            Some(Key::Scan(115))
        );
        assert_eq!(k(KeyCode::F(10), none), Some(Key::Scan(68)));
        assert_eq!(k(KeyCode::Enter, none), Some(Key::Char(13)));
    }
}
