//! Error numbers and messages, from ERRTAB in GWDATA.ASM. 70 and
//! 75 to 77 read as in 3.23, which reworded or added them.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BasicError(pub u8);

impl BasicError {
    pub const NEXT_WITHOUT_FOR: Self = Self(1);
    pub const SYNTAX: Self = Self(2);
    pub const RETURN_WITHOUT_GOSUB: Self = Self(3);
    pub const OUT_OF_DATA: Self = Self(4);
    pub const ILLEGAL_CALL: Self = Self(5);
    pub const OVERFLOW: Self = Self(6);
    pub const OUT_OF_MEMORY: Self = Self(7);
    pub const UNDEFINED_LINE: Self = Self(8);
    pub const SUBSCRIPT: Self = Self(9);
    pub const DUPLICATE: Self = Self(10);
    pub const DIVISION_BY_ZERO: Self = Self(11);
    pub const ILLEGAL_DIRECT: Self = Self(12);
    pub const TYPE_MISMATCH: Self = Self(13);
    pub const OUT_OF_STRING_SPACE: Self = Self(14);
    pub const STRING_TOO_LONG: Self = Self(15);
    pub const FORMULA_TOO_COMPLEX: Self = Self(16);
    pub const CANT_CONTINUE: Self = Self(17);
    pub const UNDEFINED_FUNCTION: Self = Self(18);
    pub const NO_RESUME: Self = Self(19);
    pub const RESUME_WITHOUT_ERROR: Self = Self(20);
    pub const MISSING_OPERAND: Self = Self(22);
    pub const LINE_BUFFER_OVERFLOW: Self = Self(23);
    pub const FOR_WITHOUT_NEXT: Self = Self(26);
    pub const BAD_FILE_NUMBER: Self = Self(52);
    pub const BAD_FILE_MODE: Self = Self(54);
    pub const WHILE_WITHOUT_WEND: Self = Self(29);
    pub const WEND_WITHOUT_WHILE: Self = Self(30);

    /// The text ERROR prints. Numbers without one are "Unprintable error".
    pub fn message(self) -> &'static str {
        let find = |n: u8| MESSAGES.iter().find(|m| m.0 == n).map(|m| m.1);
        find(self.0).or_else(|| find(21)).unwrap_or_default()
    }
}

/// ERRTAB, checked against 3.23 for every number from 1 to 85.
const MESSAGES: &[(u8, &str)] = &[
    (1, "NEXT without FOR"),
    (2, "Syntax error"),
    (3, "RETURN without GOSUB"),
    (4, "Out of DATA"),
    (5, "Illegal function call"),
    (6, "Overflow"),
    (7, "Out of memory"),
    (8, "Undefined line number"),
    (9, "Subscript out of range"),
    (10, "Duplicate Definition"),
    (11, "Division by zero"),
    (12, "Illegal direct"),
    (13, "Type mismatch"),
    (14, "Out of string space"),
    (15, "String too long"),
    (16, "String formula too complex"),
    (17, "Can't continue"),
    (18, "Undefined user function"),
    (19, "No RESUME"),
    (20, "RESUME without error"),
    (21, "Unprintable error"),
    (22, "Missing operand"),
    (23, "Line buffer overflow"),
    (24, "Device Timeout"),
    (25, "Device Fault"),
    (26, "FOR Without NEXT"),
    (27, "Out of Paper"),
    (29, "WHILE without WEND"),
    (30, "WEND without WHILE"),
    (50, "FIELD overflow"),
    (51, "Internal error"),
    (52, "Bad file number"),
    (53, "File not found"),
    (54, "Bad file mode"),
    (55, "File already open"),
    (57, "Device I/O Error"),
    (58, "File already exists"),
    (61, "Disk full"),
    (62, "Input past end"),
    (63, "Bad record number"),
    (64, "Bad file name"),
    (66, "Direct statement in file"),
    (67, "Too many files"),
    (68, "Device Unavailable"),
    (69, "Communication buffer overflow"),
    (70, "Permission Denied"),
    (71, "Disk not Ready"),
    (72, "Disk media error"),
    (73, "Advanced Feature"),
    (74, "Rename across disks"),
    (75, "Path/File Access Error"),
    (76, "Path not found"),
    (77, "Deadlock"),
];
