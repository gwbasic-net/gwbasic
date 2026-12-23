//! Reserved words and token values. Port of the tables in IBMRES.ASM
//! (STMDSP, FUNDSP, STMDSX, FUNDSX, RESLST, SPCTAB, RESLSX).

macro_rules! tokens { ($($name:ident = $v:expr;)*) => { $(pub const $name: u8 = $v;)* } }

// Statements, STMDSP order from 81h.
tokens! {
    END = 0x81; FOR = 0x82; NEXT = 0x83; DATA = 0x84; INPUT = 0x85; DIM = 0x86; READ = 0x87;
    LET = 0x88; GOTO = 0x89; RUN = 0x8A; IF = 0x8B; RESTORE = 0x8C; GOSUB = 0x8D; RETURN = 0x8E;
    REM = 0x8F; STOP = 0x90; PRINT = 0x91; CLEAR = 0x92; LIST = 0x93; NEW = 0x94; ON = 0x95;
    WAIT = 0x96; DEF = 0x97; POKE = 0x98; CONT = 0x99; OUT = 0x9C; LPRINT = 0x9D; LLIST = 0x9E;
    WIDTH = 0xA0; ELSE = 0xA1; TRON = 0xA2; TROFF = 0xA3; SWAP = 0xA4; ERASE = 0xA5; EDIT = 0xA6;
    ERROR = 0xA7; RESUME = 0xA8; DELETE = 0xA9; AUTO = 0xAA; RENUM = 0xAB; DEFSTR = 0xAC;
    DEFINT = 0xAD; DEFSNG = 0xAE; DEFDBL = 0xAF; LINE = 0xB0; WHILE = 0xB1; WEND = 0xB2;
    CALL = 0xB3; WRITE = 0xB7; OPTION = 0xB8; RANDOMIZE = 0xB9; OPEN = 0xBA; CLOSE = 0xBB;
    LOAD = 0xBC; MERGE = 0xBD; SAVE = 0xBE; COLOR = 0xBF; CLS = 0xC0; MOTOR = 0xC1; BSAVE = 0xC2;
    BLOAD = 0xC3; SOUND = 0xC4; BEEP = 0xC5; PSET = 0xC6; PRESET = 0xC7; SCREEN = 0xC8; KEY = 0xC9;
    LOCATE = 0xCA;
}
// Other single byte tokens, then the operators.
tokens! {
    TO = 0xCC; THEN = 0xCD; TAB = 0xCE; STEP = 0xCF; USR = 0xD0; FN = 0xD1; SPC = 0xD2; NOT = 0xD3;
    ERL = 0xD4; ERR = 0xD5; STRING_S = 0xD6; USING = 0xD7; INSTR = 0xD8; SNGQ = 0xD9;
    VARPTR = 0xDA; CSRLIN = 0xDB; POINT = 0xDC; OFF = 0xDD; INKEY_S = 0xDE;
    GREA = 0xE6; EQUL = 0xE7; LESS = 0xE8; PLUS = 0xE9; MINU = 0xEA; MUL = 0xEB; DIV = 0xEC;
    EXP = 0xED; AND = 0xEE; OR = 0xEF; XOR = 0xF0; EQV = 0xF1; IMP = 0xF2; MOD = 0xF3; IDIV = 0xF4;
}
// Prefix bytes: FF functions, FE extended statements, FD extended functions.
tokens! { PFX_FUN = 0xFF; PFX_XSTMT = 0xFE; PFX_XFUN = 0xFD; }
// Embedded constants (GWMAIN.ASM, CHRGTR).
tokens! {
    OCTCON = 11; HEXCON = 12; PTRCON = 13; LINCON = 14; IN2CON = 15; ONECON = 17; INTCON = 28;
    SNGCON = 29; DBLCON = 31;
}

/// How a word is stored: `S` one byte, `F` after FFh, `X` after FEh, `G` after FDh.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tok {
    S(u8),
    F(u8),
    X(u8),
    G(u8),
}
use Tok::*;

/// RESLST. Order matters inside a letter: the first full match wins, and a match that
/// is followed by a letter, digit or dot ends the search of this table.
#[rustfmt::skip]
pub const RESLST: &[(&str, Tok)] = &[
    ("AUTO", S(AUTO)), ("AND", S(AND)), ("ABS", F(0x86)), ("ATN", F(0x8E)), ("ASC", F(0x95)),
    ("BSAVE", S(BSAVE)), ("BLOAD", S(BLOAD)), ("BEEP", S(BEEP)),
    ("COLOR", S(COLOR)), ("CLOSE", S(CLOSE)), ("CONT", S(CONT)), ("CLEAR", S(CLEAR)),
    ("CSRLIN", S(CSRLIN)), ("CINT", F(0x9C)), ("CSNG", F(0x9D)), ("CDBL", F(0x9E)),
    ("COS", F(0x8C)), ("CHR$", F(0x96)), ("CALL", S(CALL)), ("CLS", S(CLS)),
    ("DELETE", S(DELETE)), ("DATA", S(DATA)), ("DIM", S(DIM)), ("DEFSTR", S(DEFSTR)),
    ("DEFINT", S(DEFINT)), ("DEFSNG", S(DEFSNG)), ("DEFDBL", S(DEFDBL)), ("DEF", S(DEF)),
    ("ELSE", S(ELSE)), ("END", S(END)), ("ERASE", S(ERASE)), ("EDIT", S(EDIT)),
    ("ERROR", S(ERROR)), ("ERL", S(ERL)), ("ERR", S(ERR)), ("EXP", F(0x8B)), ("EOF", F(0xA3)),
    ("EQV", S(EQV)),
    ("FOR", S(FOR)), ("FN", S(FN)), ("FRE", F(0x8F)), ("FIX", F(0x9F)),
    ("GOTO", S(GOTO)), ("GO TO", S(GOTO)), ("GOSUB", S(GOSUB)),
    ("HEX$", F(0x9A)),
    ("INPUT", S(INPUT)), ("IF", S(IF)), ("INSTR", S(INSTR)), ("INT", F(0x85)), ("INP", F(0x90)),
    ("IMP", S(IMP)), ("INKEY$", S(INKEY_S)),
    ("KEY", S(KEY)),
    ("LOCATE", S(LOCATE)), ("LPRINT", S(LPRINT)), ("LLIST", S(LLIST)), ("LPOS", F(0x9B)),
    ("LET", S(LET)), ("LINE", S(LINE)), ("LOAD", S(LOAD)), ("LIST", S(LIST)), ("LOG", F(0x8A)),
    ("LOC", F(0xA4)), ("LEN", F(0x92)), ("LEFT$", F(0x81)), ("LOF", F(0xA5)),
    ("MOTOR", S(MOTOR)), ("MERGE", S(MERGE)), ("MOD", S(MOD)), ("MID$", F(0x83)),
    ("NEXT", S(NEXT)), ("NEW", S(NEW)), ("NOT", S(NOT)),
    ("OPEN", S(OPEN)), ("OUT", S(OUT)), ("ON", S(ON)), ("OR", S(OR)), ("OCT$", F(0x99)),
    ("OPTION", S(OPTION)), ("OFF", S(OFF)),
    ("PRINT", S(PRINT)), ("POKE", S(POKE)), ("POS", F(0x91)), ("PEEK", F(0x97)),
    ("PSET", S(PSET)), ("PRESET", S(PRESET)), ("POINT", S(POINT)), ("PEN", F(0xA0)),
    ("RUN", S(RUN)), ("RETURN", S(RETURN)), ("READ", S(READ)), ("RESTORE", S(RESTORE)),
    ("REM", S(REM)), ("RESUME", S(RESUME)), ("RIGHT$", F(0x82)), ("RND", F(0x88)),
    ("RENUM", S(RENUM)), ("RANDOMIZE", S(RANDOMIZE)),
    ("SCREEN", S(SCREEN)), ("STOP", S(STOP)), ("SWAP", S(SWAP)), ("SAVE", S(SAVE)),
    ("SPC(", S(SPC)), ("STEP", S(STEP)), ("SGN", F(0x84)), ("SQR", F(0x87)), ("SIN", F(0x89)),
    ("STR$", F(0x93)), ("STRING$", S(STRING_S)), ("SPACE$", F(0x98)), ("SOUND", S(SOUND)),
    ("STICK", F(0xA1)), ("STRIG", F(0xA2)),
    ("THEN", S(THEN)), ("TRON", S(TRON)), ("TROFF", S(TROFF)), ("TAB(", S(TAB)), ("TO", S(TO)),
    ("TAN", F(0x8D)),
    ("USING", S(USING)), ("USR", S(USR)),
    ("VAL", F(0x94)), ("VARPTR", S(VARPTR)),
    ("WIDTH", S(WIDTH)), ("WAIT", S(WAIT)), ("WHILE", S(WHILE)), ("WEND", S(WEND)),
    ("WRITE", S(WRITE)),
    ("XOR", S(XOR)),
];

/// SPCTAB.
#[rustfmt::skip]
pub const SPCTAB: &[(u8, u8)] = &[
    (b'+', PLUS), (b'-', MINU), (b'*', MUL), (b'/', DIV), (b'^', EXP), (b'\\', IDIV),
    (b'\'', SNGQ), (b'>', GREA), (b'=', EQUL), (b'<', LESS),
];

/// RESLSX. The second group has dispatch slots in STMDSX but no spelling in the 1983
/// tables; the last group is newer than the source. See docs/decisions.md.
#[rustfmt::skip]
pub const RESLSX: &[(&str, Tok)] = &[
    ("CHAIN", X(0x8C)), ("CVI", G(0x81)), ("CVS", G(0x82)), ("CVD", G(0x83)),
    ("COMMON", X(0x8B)), ("COM", X(0x90)), ("CIRCLE", X(0x91)), ("CALLS", X(0xA1)),
    ("DATE$", X(0x8D)), ("DRAW", X(0x92)), ("FIELD", X(0x82)), ("FILES", X(0x81)),
    ("GET", X(0x89)), ("IOCTL", X(0x96)), ("KILL", X(0x87)), ("LSET", X(0x85)),
    ("LCOPY", X(0xA0)), ("MKI$", G(0x84)), ("MKS$", G(0x85)), ("MKD$", G(0x86)),
    ("NAME", X(0x84)), ("PUT", X(0x88)), ("PAINT", X(0x8F)), ("PLAY", X(0x93)),
    ("RSET", X(0x86)), ("RESET", X(0x8A)), ("SYSTEM", X(0x83)), ("TIME$", X(0x8E)),
    ("TIMER", X(0x94)), ("ERDEV", X(0x95)), ("CHDIR", X(0x97)), ("MKDIR", X(0x98)),
    ("RMDIR", X(0x99)), ("SHELL", X(0x9A)), ("ENVIRON", X(0x9B)), ("VIEW", X(0x9C)),
    ("WINDOW", X(0x9D)), ("PMAP", X(0x9E)), ("PALETTE", X(0x9F)),
    ("PCOPY", X(0xA5)), ("LOCK", X(0xA7)), ("UNLOCK", X(0xA8)), ("EXTERR", G(0x8B)),
];

/// LINRES: words after which numbers are stored as line numbers.
pub const LINRES: &[u8] = &[
    RESTORE, AUTO, RENUM, DELETE, EDIT, RESUME, ERL, ELSE, RUN, LIST, LLIST, GOTO, RETURN, THEN,
    GOSUB,
];
