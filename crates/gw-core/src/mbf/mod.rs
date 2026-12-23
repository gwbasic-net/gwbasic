//! Microsoft Binary Format arithmetic, ported from MATH1.ASM and MATH2.ASM.
//!
//! Values are the packed little-endian bytes read as an integer:
//! single = exp(31..24) sign(23) mantissa(22..0),
//! double = exp(63..56) sign(55) mantissa(54..0).
//! The exponent is biased by 128, the binary point sits left of the hidden 1,
//! and exponent 0 means zero whatever the mantissa holds.
mod arith;
mod format;
mod funcs;
mod parse;
pub mod tables;
pub use arith::*;
pub use format::{fout, puf, Using};
pub use funcs::*;
pub use parse::{fin, Parsed};

/// Conditions that print a message and carry on with infinity ($OVFLS, $DIV0S).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Overflow,
    DivZero,
}

/// Conditions that abort the statement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MathError {
    /// $FCERR, "Illegal function call"
    IllegalCall,
    /// $OVERR, "Overflow"
    Overflow,
}

/// Events raised by an operation, in order.
#[derive(Default, Debug)]
pub struct Ev(pub Vec<Event>);

/// A numeric value in the FAC together with its $VALTP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Num {
    Int(i16),
    Sng(u32),
    Dbl(u64),
}
