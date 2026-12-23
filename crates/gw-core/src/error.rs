//! Error numbers, as in GWDATA.ASM's error table.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BasicError(pub u8);

impl BasicError {
    pub const SYNTAX: Self = Self(2);
    pub const OVERFLOW: Self = Self(6);
    pub const LINE_BUFFER_OVERFLOW: Self = Self(23);
}
