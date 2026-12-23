//! Detokenizer. Port of BUFLIN (GWLIST.ASM) and LISTX (IBMRES.ASM).

use crate::crunch::is_alnum;
use crate::mbf::{fout, Num};
use crate::tokens::{self as t, Tok};

/// BUFLEN: longer lines are cut.
const BUFLEN: usize = 255;

/// TEMPA: what was written last, to decide on spaces.
#[derive(Clone, Copy, PartialEq)]
enum Last {
    Special,
    Name,
    Word,
}

/// Length of the token at `i`, counting an embedded constant's operand.
pub fn token_len(b: u8) -> usize {
    match b {
        t::OCTCON..=t::LINCON | t::INTCON => 3,
        t::IN2CON => 2,
        t::SNGCON => 5,
        t::DBLCON => 9,
        t::PFX_XFUN..=t::PFX_FUN => 2,
        _ => 1,
    }
}

fn spelling(tok: Tok) -> Option<Vec<u8>> {
    // The PCjr's own. 3.23 shows what happens to be in memory for these.
    match tok {
        Tok::X(0xA4) => return Some(b"NOISE".to_vec()),
        Tok::X(0xA6) => return Some(b"TERM".to_vec()),
        _ => {}
    }
    if let Tok::S(b) = tok {
        if let Some((c, _)) = t::SPCTAB.iter().find(|(_, v)| *v == b) {
            return Some(vec![*c]);
        }
    }
    let table = if matches!(tok, Tok::S(_) | Tok::F(_)) {
        t::RESLST
    } else {
        t::RESLSX
    };
    table
        .iter()
        .find(|(_, v)| *v == tok)
        .map(|(w, _)| w.as_bytes().to_vec())
}

/// NUMLIN: a constant as text, with a type mark only when the digits do not show it.
fn constant(tok: u8, arg: &[u8]) -> Vec<u8> {
    let word = || u16::from_le_bytes([arg[0], arg[1]]);
    let typed = |n: Num, mark: char, shown: &[char]| {
        let mut s = String::from_utf8_lossy(&fout(n)).trim_start().to_string();
        if !s.contains(shown) {
            s.push(mark);
        }
        s
    };
    match tok {
        t::OCTCON => format!("&O{:o}", word()),
        t::HEXCON => format!("&H{:X}", word()),
        t::PTRCON | t::LINCON => word().to_string(),
        t::IN2CON => arg[0].to_string(),
        t::INTCON => (word() as i16).to_string(),
        t::SNGCON => {
            let v = u32::from_le_bytes(arg[..4].try_into().unwrap());
            typed(Num::Sng(v), '!', &['.', 'E', 'D'])
        }
        t::DBLCON => {
            let v = u64::from_le_bytes(arg[..8].try_into().unwrap());
            typed(Num::Dbl(v), '#', &['E', 'D'])
        }
        _ => (tok.saturating_sub(t::ONECON)).to_string(),
    }
    .into_bytes()
}

/// The text of a crunched line, without its line number.
pub fn list(code: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut last = Last::Special;
    let (mut quote, mut data, mut rem) = (false, false, false);
    let mut i = 0;
    while i < code.len() && out.len() < BUFLEN {
        let c = code[i];
        if c == 0 {
            break;
        }
        if (t::OCTCON..=t::DBLCON).contains(&c) {
            if last == Last::Word {
                out.push(b' ');
            }
            last = Last::Name;
            let n = token_len(c);
            let mut arg = code[i + 1..]
                .iter()
                .copied()
                .take(n - 1)
                .collect::<Vec<_>>();
            arg.resize(8, 0);
            out.extend(constant(c, &arg));
            i += n;
            continue;
        }
        if c < 0x80 {
            if c == b'"' {
                quote = !quote;
            } else if c == b':' && !quote {
                data = false;
            }
            // TSTANM goes through ISLET2, which knows upper case only.
            if c == b'.' || is_alnum(c) {
                if last == Last::Word {
                    out.push(b' ');
                }
                last = Last::Name;
            } else {
                last = Last::Special;
            }
            out.push(c);
            i += 1;
            continue;
        }
        // PLOOPR
        if quote || (data && !rem) {
            out.push(c);
            i += 1;
            continue;
        }
        if rem {
            if c != t::SNGQ || !out.ends_with(b":REM") {
                out.push(c);
                i += 1;
                continue;
            }
            out.truncate(out.len() - 4);
        }
        data |= c == t::DATA;
        rem |= c == t::REM;
        let arg = code.get(i + 1).copied().unwrap_or(0);
        i += token_len(c);
        let tok = match c {
            t::PFX_FUN => Tok::F(arg),
            t::PFX_XSTMT => Tok::X(arg),
            t::PFX_XFUN => Tok::G(arg),
            _ => Tok::S(c),
        };
        if c == t::ELSE {
            out.pop();
        }
        if c == t::WHILE && arg == t::PLUS {
            i += 1;
        }
        let Some(word) = spelling(tok) else { continue };
        if !word[0].is_ascii_alphabetic() {
            last = Last::Special;
            out.extend(word);
            continue;
        }
        if last != Last::Special {
            out.push(b' ');
        }
        last = if matches!(c, t::FN | t::USR | t::SPC | t::TAB) {
            Last::Special
        } else {
            Last::Word
        };
        out.extend(word);
    }
    out.truncate(BUFLEN);
    out
}
