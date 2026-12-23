//! From a program file to the words of each line. The interpreter's own tokenizer and LIST do the
//! first part, so that FORI=1TO5 is taken apart as in GW-BASIC.

use gw_core::crunch::{crunch, linget};
use gw_core::list::list;
use gw_core::mbf::Ev;
use gw_core::program::Memory;
use gw_core::tokens::{RESLST, RESLSX};

#[derive(Debug, Clone, PartialEq)]
pub enum Word {
    /// A reserved word of GW-BASIC
    Key(String),
    /// Any other name, with its type mark
    Name(String),
    Number(String),
    Text(Vec<u8>),
    /// The items behind DATA
    Data(Vec<Vec<u8>>),
    Sign(char),
}

pub struct Line {
    pub number: u16,
    pub words: Vec<Word>,
}

fn reserved(s: &str) -> bool {
    let is = |w: &str| w.trim_end_matches('(') == s;
    RESLST.iter().chain(RESLSX).any(|(w, _)| is(w))
}

/// Read a program, in ASCII or as SAVE writes it.
pub fn read(file: &[u8]) -> Result<Vec<Line>, String> {
    let mut mem = Memory::new();
    match file.first() {
        Some(0xFE) => return Err("the program is protected (saved with ,P)".into()),
        Some(0xFF) => mem
            .load_binary(&file[1..])
            .map_err(|e| e.message().to_string())?,
        _ => {
            let text = file.split(|c| *c == 26).next().unwrap_or_default();
            for l in text.split(|c| matches!(c, 10 | 13)) {
                let l = l.trim_ascii();
                if l.is_empty() {
                    continue;
                }
                let shown = || String::from_utf8_lossy(&l[..l.len().min(40)]).into_owned();
                if !l[0].is_ascii_digit() {
                    return Err(format!("a line without a number: {}", shown()));
                }
                let (n, end) = linget(l, 0);
                let code = crunch(&l[end.min(l.len())..], &mut Ev::default())
                    .map_err(|e| format!("{} in {n}", e.message()))?;
                if !code.is_empty() {
                    mem.store_line(n, &code)
                        .map_err(|e| format!("{} in {n}", e.message()))?;
                }
            }
        }
    }
    let mut lines = Vec::new();
    for a in mem.lines() {
        let number = mem.line_number(a);
        let words = words(&list(mem.line_text(a))).map_err(|e| format!("{e} in {number}"))?;
        lines.push(Line { number, words });
    }
    Ok(lines)
}

fn words(s: &[u8]) -> Result<Vec<Word>, String> {
    let mut out = Vec::new();
    let mut i = 0;
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    while i < s.len() {
        let c = s[i];
        let start = i;
        if matches!(c, b' ' | 9 | 10) {
            i += 1;
        } else if c == b'\'' {
            break;
        } else if c == b'"' {
            i += 1;
            while i < s.len() && s[i] != b'"' {
                i += 1;
            }
            out.push(Word::Text(s[start + 1..i].to_vec()));
            i += 1;
        } else if c.is_ascii_digit() || c == b'.' {
            while at(i).is_ascii_digit() || at(i) == b'.' {
                i += 1;
            }
            let sign = usize::from(matches!(at(i + 1), b'+' | b'-'));
            if matches!(at(i), b'E' | b'D') && at(i + 1 + sign).is_ascii_digit() {
                i += 1 + sign;
                while at(i).is_ascii_digit() {
                    i += 1;
                }
            }
            if matches!(at(i), b'!' | b'#' | b'%') {
                i += 1;
            }
            out.push(Word::Number(String::from_utf8_lossy(&s[start..i]).into()));
        } else if c == b'&' {
            i += 2;
            while at(i).is_ascii_hexdigit() {
                i += 1;
            }
            out.push(Word::Number(String::from_utf8_lossy(&s[start..i]).into()));
        } else if c.is_ascii_alphabetic() {
            while at(i).is_ascii_alphanumeric() || at(i) == b'.' {
                i += 1;
            }
            let bare = String::from_utf8_lossy(&s[start..i]).to_ascii_uppercase();
            let mark = at(i);
            if matches!(mark, b'$' | b'%' | b'!' | b'#') {
                let full = format!("{bare}{}", char::from(mark));
                if reserved(&full) || !reserved(&bare) {
                    i += 1;
                    out.push(match reserved(&full) {
                        true => Word::Key(full),
                        false => Word::Name(full),
                    });
                    continue;
                }
            }
            if bare == "REM" {
                break;
            }
            if bare == "DATA" {
                let (items, end) = data(s, i);
                out.push(Word::Data(items));
                i = end;
                continue;
            }
            out.push(match reserved(&bare) {
                true => Word::Key(bare),
                false => Word::Name(bare),
            });
        } else {
            out.push(Word::Sign(char::from(c)));
            i += 1;
        }
    }
    Ok(out)
}

fn data(s: &[u8], mut i: usize) -> (Vec<Vec<u8>>, usize) {
    let mut items = Vec::new();
    let mut quoted = false;
    let mut start = i;
    loop {
        let c = s.get(i).copied();
        if c == Some(b'"') {
            quoted = !quoted;
        }
        if c.is_none() || !quoted && matches!(c, Some(b',' | b':')) {
            let t = s[start..i].trim_ascii();
            let t = match t.strip_prefix(b"\"") {
                Some(t) => t.strip_suffix(b"\"").unwrap_or(t),
                None => t,
            };
            items.push(t.to_vec());
            if c != Some(b',') {
                return (items, i);
            }
            start = i + 1;
        }
        i += 1;
    }
}
