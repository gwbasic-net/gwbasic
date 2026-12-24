//! The PC's memory as PEEK, POKE, BSAVE and BLOAD see it.

use crate::error::BasicError;
use crate::interp::{Interp, Stop, R};

const SYNTAX: Stop = Stop::Error(BasicError::SYNTAX);
/// "Bad file mode": not a file that BSAVE wrote.
const BAD_MODE: Stop = Stop::Error(BasicError(54));

/// Where BASIC's own 64K are said to be.
const OWN: u32 = 0x1000 << 4;
/// The BIOS's own data.
const BIOS: u32 = 0x400;
const BIOS_END: u32 = 0x500;
/// The buffer of the keyboard, for 15 keys of 2 bytes, and where its first key and its end are.
const KEYS: u16 = 0x1E;
const KEYS_END: u16 = 0x3E;
const HEAD: u16 = 0x1A;
const TAIL: u16 = 0x1C;
const EGA: u32 = 0xA0000;
const EGA_END: u32 = 0xB0000;
const VIDEO: u32 = 0xB8000;
/// The display adapter's 16K are there twice.
const VIDEO_END: u32 = 0xC0000;

const MODEL: u32 = 0xF_FFFE;

/// What BSAVE's files start with.
const MARK: u8 = 0xFD;

enum Place {
    Own(usize),
    Bios(u16),
    Video(u16),
    /// The planes of SCREEN 7 to 9
    Planes(u16),
    /// The byte that tells the kinds of PC apart.
    Model,
    Nothing,
}

fn place(segment: Option<u16>, offset: u16) -> Place {
    let a = segment.map_or(OWN, |s| u32::from(s) << 4) + u32::from(offset);
    match a & 0xF_FFFF {
        a @ OWN..=0x1_FFFF => Place::Own((a - OWN) as usize),
        a @ BIOS..BIOS_END => Place::Bios((a - BIOS) as u16),
        MODEL => Place::Model,
        a @ EGA..EGA_END => Place::Planes((a - EGA) as u16),
        a @ VIDEO..VIDEO_END => Place::Video(((a - VIDEO) & 0x3FFF) as u16),
        _ => Place::Nothing,
    }
}

impl Interp {
    pub(crate) fn peek_at(&self, segment: Option<u16>, offset: u16) -> u8 {
        match place(segment, offset) {
            Place::Own(a) => self.mem.bytes[a],
            Place::Bios(a) => self.bios(a),
            Place::Video(a) => self.con.video(a),
            Place::Planes(a) => self.con.plane(a),
            // An AT
            Place::Model => 0xFC,
            Place::Nothing => 0,
        }
    }

    pub(crate) fn poke(&mut self, segment: Option<u16>, offset: u16, byte: u8) {
        match place(segment, offset) {
            Place::Own(a) => self.mem.bytes[a] = byte,
            Place::Video(a) => self.con.set_video(a, byte),
            Place::Planes(a) => {
                if let Some(c) = self.con.canvas() {
                    c.poke_plane(a, byte);
                }
            }
            Place::Bios(a) => self.set_bios(a, byte),
            Place::Model | Place::Nothing => {}
        }
    }

    /// The addresses of the BIOS's data that programs read. The others are 0.
    fn bios(&self, a: u16) -> u8 {
        let half = |word: u16, high: u16| word.to_le_bytes()[usize::from(high)];
        match a {
            // Two disk drives and a color display
            0x10 => 0x61,
            // 640K of memory
            0x13 | 0x14 => half(640, a - 0x13),
            HEAD | 0x1B => half(KEYS, a - HEAD),
            TAIL | 0x1D => {
                let n = self.con.typed().len().min(15) as u16;
                half(KEYS + 2 * n, a - TAIL)
            }
            KEYS..KEYS_END => {
                let i = usize::from(a - KEYS);
                match self.con.typed().get(i / 2) {
                    Some(k) if i % 2 == 0 => k.0,
                    Some(k) => k.1,
                    None => self.key_buffer[i],
                }
            }
            0x49 => match (self.graphics.mode, self.screen.width) {
                (1, _) => 5,
                (2, _) => 6,
                (7, _) => 13,
                (8, _) => 14,
                (9, _) => 16,
                (_, 40) => 1,
                _ => 3,
            },
            0x4A => self.screen.width,
            // The cursor on page 0
            0x50 => self.con.column().map_or(self.screen.pos, |c| c - 1),
            0x51 => (self.con.row() as u8).wrapping_sub(1),
            // The size of a page
            0x4C | 0x4D => {
                let size = match (self.graphics.mode, self.screen.width) {
                    (0, 40) => 0x800,
                    (0, _) => 0x1000,
                    (7, _) => 0x2000,
                    (9, _) => 0x8000,
                    _ => 0x4000,
                };
                half(size, a - 0x4C)
            }
            0x62 => self.pages.1,
            // The last row, and the height of a character
            0x84 => 24,
            0x85 => match self.graphics.mode {
                0 => 16,
                9 => 14,
                _ => 8,
            },
            // The port of a CGA
            0x63 | 0x64 => half(0x3D4, a - 0x63),
            // Ticks since midnight, 1193180 / 65536 in a second
            0x6C..=0x6F => {
                let now = self.clock.now();
                let minutes = u64::from(now.hour) * 60 + u64::from(now.minute);
                let hundredths =
                    (minutes * 60 + u64::from(now.second)) * 100 + u64::from(now.hundredth);
                let ticks = hundredths * 1_193_180 / 6_553_600;
                (ticks >> (8 * (a - 0x6C))) as u8
            }
            _ => 0,
        }
    }

    /// Only the keyboard's buffer can be changed. Its end where its start is empties it.
    fn set_bios(&mut self, a: u16, byte: u8) {
        match a {
            KEYS..KEYS_END => {
                // What was typed stays there for a program that moves the end later.
                for (i, k) in self.con.typed().iter().take(15).enumerate() {
                    self.key_buffer[2 * i] = k.0;
                    self.key_buffer[2 * i + 1] = k.1;
                }
                self.key_buffer[usize::from(a - KEYS)] = byte;
                let n = self.con.typed().len().min(15);
                let keys: Vec<_> = self.key_buffer.chunks(2).map(|k| (k[0], k[1])).collect();
                self.con.set_typed(&keys[..n]);
            }
            HEAD | TAIL => {
                let start = u16::from(self.bios(HEAD));
                let end = u16::from(self.bios(TAIL));
                let (from, to) = if a == HEAD {
                    (byte.into(), end)
                } else {
                    (start, byte.into())
                };
                let inside = |p: u16| (KEYS..KEYS_END).contains(&p) && p.is_multiple_of(2);
                if !inside(from) || !inside(to) {
                    return;
                }
                for (i, k) in self.con.typed().iter().take(15).enumerate() {
                    self.key_buffer[2 * i] = k.0;
                    self.key_buffer[2 * i + 1] = k.1;
                }
                let mut keys = Vec::new();
                let mut p = from;
                while p != to {
                    let i = usize::from(p - KEYS);
                    keys.push((self.key_buffer[i], self.key_buffer[i + 1]));
                    p = if p + 2 == KEYS_END { KEYS } else { p + 2 };
                }
                self.con.set_typed(&keys);
            }
            _ => {}
        }
    }

    /// BSAVE file, offset, length
    pub(crate) fn bsave(&mut self) -> R<()> {
        self.unprotected_direct()?;
        let name = self.program_name()?;
        self.expect(b',')?;
        let offset = self.getadr()?;
        self.expect(b',')?;
        let len = self.getadr()?;
        if !self.end() {
            return Err(SYNTAX);
        }
        let segment = self.segment.unwrap_or((OWN >> 4) as u16);
        let mut data = vec![MARK];
        for n in [segment, offset, len] {
            data.extend(n.to_le_bytes());
        }
        for i in 0..len {
            data.push(self.peek_at(Some(segment), offset.wrapping_add(i)));
        }
        data.push(0x1A);
        self.write_to(&name, &data)
    }

    /// BLOAD file [, offset]: to where it came from, or to DEF SEG's segment.
    pub(crate) fn bload(&mut self) -> R<()> {
        self.unprotected_direct()?;
        let name = self.program_name()?;
        let mut to = None;
        if !self.end() {
            self.expect(b',')?;
            to = Some(self.getadr()?);
            if !self.end() {
                return Err(SYNTAX);
            }
        }
        let data = self.read_file(&name)?;
        let Some((&[MARK, s0, s1, o0, o1, l0, l1], bytes)) = data.split_first_chunk() else {
            return Err(BAD_MODE);
        };
        let (segment, offset) = match to {
            Some(offset) => (self.segment, offset),
            None => (
                Some(u16::from_le_bytes([s0, s1])),
                u16::from_le_bytes([o0, o1]),
            ),
        };
        let len = u16::from_le_bytes([l0, l1]);
        for (i, b) in (0..len).zip(bytes) {
            self.poke(segment, offset.wrapping_add(i), *b);
        }
        Ok(())
    }
}
