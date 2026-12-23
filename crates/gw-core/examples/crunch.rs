//! Reads numbered lines on stdin, prints "number<TAB>token hex<TAB>listing" for each.
use gw_core::{crunch, list, mbf::Ev};
use std::io::{BufRead, Write};

fn main() {
    let (stdin, stdout) = (std::io::stdin().lock(), std::io::stdout().lock());
    let mut out = std::io::BufWriter::new(stdout);
    for line in stdin.split(b'\n') {
        let line = line.unwrap();
        let line = line.strip_suffix(b"\r").unwrap_or(&line);
        let (n, mut i) = crunch::linget(line, 0);
        if line.get(i.wrapping_sub(1)) == Some(&b' ') {
            while i > 0 && line[i - 1] == b' ' {
                i -= 1;
            }
            i += 1;
        }
        match crunch::crunch(&line[i..], &mut Ev::default()) {
            Ok(code) => {
                let hex: String = code.iter().map(|b| format!("{b:02x}")).collect();
                write!(out, "{n}\t{hex}\t").unwrap();
                out.write_all(&list::list(&code)).unwrap();
                writeln!(out).unwrap();
            }
            Err(e) => writeln!(out, "{n}\terror {}\t", e.0).unwrap(),
        }
    }
}
