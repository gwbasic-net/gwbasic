//! File names as DOS has them.

/// A name cut to 8 and 3 characters, in upper case.
pub fn short(name: &str) -> (String, String) {
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    };
    let cut = |s: &str, n: usize| -> String {
        let s = s.chars().filter(|c| !matches!(c, ' ' | '.'));
        s.take(n).collect::<String>().to_uppercase()
    };
    (cut(stem, 8), cut(ext, 3))
}

/// The same as one text
pub fn dos(name: &str) -> String {
    match short(name) {
        (stem, ext) if ext.is_empty() => stem,
        (stem, ext) => format!("{stem}.{ext}"),
    }
}

/// `*` and `?` in one part of a name, as DOS compares it.
pub fn fits(pattern: &str, text: &str) -> bool {
    let mut text = text.chars();
    for p in pattern.chars() {
        match p {
            '*' => return true,
            '?' => {
                text.next();
            }
            c => {
                if text.next() != Some(c) {
                    return false;
                }
            }
        }
    }
    text.next().is_none()
}
