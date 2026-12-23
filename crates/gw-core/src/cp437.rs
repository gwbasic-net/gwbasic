//! The IBM PC's character set.

/// Characters 0 to 31.
const LOW: &str = " ☺☻♥♦♣♠•◘○◙♂♀♪♫☼►◄↕‼¶§▬↨↑↓→←∟↔▲▼";
/// Characters 128 to 255.
const HIGH: &str = concat!(
    "ÇüéâäàåçêëèïîìÄÅÉæÆôöòûùÿÖÜ¢£¥₧ƒ",
    "áíóúñÑªº¿⌐¬½¼¡«»░▒▓│┤╡╢╖╕╣║╗╝╜╛┐",
    "└┴┬├─┼╞╟╚╔╩╦╠═╬╧╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀",
    "αßΓπΣσµτΦΘΩδ∞φε∩≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{A0}",
);

/// What the PC's screen shows for a byte.
pub fn table() -> [char; 256] {
    let mut t = [' '; 256];
    for (i, c) in t.iter_mut().enumerate().take(127) {
        *c = char::from(i as u8);
    }
    for (c, new) in t.iter_mut().zip(LOW.chars()) {
        *c = new;
    }
    t[127] = '\u{2302}';
    for (c, new) in t[128..].iter_mut().zip(HIGH.chars()) {
        *c = new;
    }
    t
}

/// The byte for a typed character.
pub fn byte(c: char) -> Option<u8> {
    if (' '..='~').contains(&c) {
        return Some(c as u8);
    }
    let n = HIGH.chars().position(|h| h == c)?;
    Some(n as u8 + 128)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways() {
        let t = table();
        assert_eq!((t[1], t[27], t[65]), ('\u{263A}', '\u{2190}', 'A'));
        assert_eq!(
            (t[0x82], t[0xDB], t[0xE1]),
            ('\u{E9}', '\u{2588}', '\u{DF}')
        );
        for n in 32..=255u8 {
            if n != 127 {
                assert_eq!(byte(t[usize::from(n)]), Some(n));
            }
        }
        assert_eq!(byte('\u{4E2D}'), None);
    }
}
