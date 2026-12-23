//! What the interpreter needs from its host. The core does no I/O itself.

/// Answer to a request for a line of input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Typed {
    Line(Vec<u8>),
    /// Ctrl-Break
    Break,
    /// The input is closed. Ends the session.
    Closed,
}

/// Text in and out. Bytes are code page 437; 10 and 13 move to the start of the next
/// line and 7 is the bell.
pub trait Console {
    /// After the last column the cursor is at the start of the next line at once.
    fn write(&mut self, bytes: &[u8]);
    /// Read a line, showing what is typed. `text` is already on the line, to be edited.
    /// With `newline` false the cursor stays behind the text when Enter is pressed.
    fn read_line(&mut self, text: &[u8], newline: bool) -> Typed;
    /// Next key without waiting, for INKEY$. Extended keys are a zero and a scan code.
    fn key(&mut self) -> Option<Vec<u8>>;
    /// Wait for one character, for INPUT$. None is Ctrl-Break or closed input.
    fn wait_key(&mut self) -> Option<u8>;
    /// Has Ctrl-Break been pressed? Called before every statement.
    fn broke(&mut self) -> bool {
        false
    }
    fn clear(&mut self) {}
    /// Cursor row, from 1.
    fn row(&self) -> u16 {
        1
    }
    fn set_width(&mut self, _columns: u8) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub hundredth: u8,
}

pub trait Clock {
    fn now(&self) -> DateTime;
    /// DATE$ = and TIME$ =. The host keeps the difference, it does not set the system clock.
    fn set(&mut self, to: DateTime);
}
