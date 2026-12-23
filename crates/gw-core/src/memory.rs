//! The PC's memory as PEEK, POKE, BSAVE and BLOAD see it.

use crate::error::BasicError;
use crate::interp::{Interp, Stop, R};

const SYNTAX: Stop = Stop::Error(BasicError::SYNTAX);
/// "Bad file mode": not a file that BSAVE wrote.
const BAD_MODE: Stop = Stop::Error(BasicError(54));

/// Where BASIC's own 64K are said to be.
const OWN: u32 = 0x1000 << 4;
const VIDEO: u32 = 0xB8000;
/// The display adapter's 16K are there twice.
const VIDEO_END: u32 = 0xC0000;

/// What BSAVE's files start with.
const MARK: u8 = 0xFD;

enum Place {
    Own(usize),
    Video(u16),
    Nothing,
}

fn place(segment: Option<u16>, offset: u16) -> Place {
    let a = segment.map_or(OWN, |s| u32::from(s) << 4) + u32::from(offset);
    match a & 0xF_FFFF {
        a @ OWN..=0x1_FFFF => Place::Own((a - OWN) as usize),
        a @ VIDEO..VIDEO_END => Place::Video(((a - VIDEO) & 0x3FFF) as u16),
        _ => Place::Nothing,
    }
}

impl Interp {
    pub(crate) fn peek_at(&self, segment: Option<u16>, offset: u16) -> u8 {
        match place(segment, offset) {
            Place::Own(a) => self.mem.bytes[a],
            Place::Video(a) => self.con.video(a),
            Place::Nothing => 0,
        }
    }

    pub(crate) fn poke(&mut self, segment: Option<u16>, offset: u16, byte: u8) {
        match place(segment, offset) {
            Place::Own(a) => self.mem.bytes[a] = byte,
            Place::Video(a) => self.con.set_video(a, byte),
            Place::Nothing => {}
        }
    }

    /// BSAVE file, offset, length
    pub(crate) fn bsave(&mut self) -> R<()> {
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
