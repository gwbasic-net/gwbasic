//! The compiler: one C++ function with a label for each line, and a variable for each of BASIC's.

use crate::lex::{Line, Word};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

const RUNTIME: &str = include_str!("runtime.h");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Ty {
    Int,
    /// What + - * of two integers gives, which GW-BASIC turns into a single if it has to.
    Long,
    Single,
    Double,
    Text,
}
use Ty::*;

impl Ty {
    fn c(self) -> &'static str {
        match self {
            Int => "int16_t",
            Long => "int32_t",
            Single => "float",
            Double => "double",
            Text => "Str",
        }
    }
}

#[derive(Debug, Clone)]
struct Ex {
    code: String,
    ty: Ty,
}

type Res<T> = Result<T, String>;

const MISMATCH: &str = "Type mismatch";
const SYNTAX: &str = "Syntax error";

impl Ex {
    fn new(ty: Ty, code: String) -> Self {
        Ex { code, ty }
    }
    fn number(self) -> Res<Ex> {
        if self.ty == Text {
            return Err(MISMATCH.into());
        }
        Ok(self)
    }
    fn text(self) -> Res<String> {
        if self.ty != Text {
            return Err(MISMATCH.into());
        }
        Ok(self.code)
    }
    fn int(self) -> Res<String> {
        Ok(match self.number()? {
            Ex { ty: Int, code } => code,
            Ex { code, .. } => format!("gw_i({code})"),
        })
    }
    fn to(self, ty: Ty) -> Res<String> {
        match (self.ty, ty) {
            (a, b) if a == b => Ok(self.code),
            (Text, _) | (_, Text) => Err(MISMATCH.into()),
            (_, Int) => self.int(),
            _ => Ok(format!("({})({})", ty.c(), self.code)),
        }
    }
}

struct Array {
    dims: Vec<u32>,
    ty: Ty,
}

/// What a program became.
pub struct Output {
    pub cpp: String,
    /// Statements that were left out, such as CLS
    pub notes: Vec<String>,
}

struct Compiler<'a> {
    words: &'a [Word],
    at: usize,
    line: u16,
    numbers: BTreeSet<u16>,
    vars: BTreeMap<String, Ty>,
    arrays: BTreeMap<String, Array>,
    /// Types of names without a mark, by first letter
    letters: [Ty; 26],
    base: u8,
    out: String,
    functions: String,
    points: u16,
    labels: u16,
    data: Vec<Vec<u8>>,
    data_lines: BTreeMap<u16, usize>,
    /// Open loops: the line and the label of each
    fors: Vec<(u16, u16)>,
    whiles: Vec<(u16, u16)>,
    /// The parameters of the DEF FN being read
    params: Vec<String>,
    known: BTreeMap<String, Vec<Ty>>,
    notes: Vec<String>,
}

pub fn compile(lines: &[Line], baud: u32) -> Result<Output, String> {
    let mut c = Compiler {
        words: &[],
        at: 0,
        line: 0,
        numbers: lines.iter().map(|l| l.number).collect(),
        vars: BTreeMap::new(),
        arrays: BTreeMap::new(),
        letters: [Single; 26],
        base: 0,
        out: String::new(),
        functions: String::new(),
        points: 0,
        labels: 0,
        data: Vec::new(),
        data_lines: BTreeMap::new(),
        fors: Vec::new(),
        whiles: Vec::new(),
        params: Vec::new(),
        known: BTreeMap::new(),
        notes: Vec::new(),
    };
    // What later lines say already counts in earlier ones: DATA, and the sizes of arrays.
    for l in lines {
        c.data_lines.insert(l.number, c.data.len());
        for w in &l.words {
            if let Word::Data(items) = w {
                c.data.extend(items.iter().cloned());
            }
        }
    }
    for l in lines {
        (c.words, c.at, c.line) = (&l.words, 0, l.number);
        c.first_look().map_err(|e| format!("{e} in {}", l.number))?;
    }
    c.letters = [Single; 26];
    for l in lines {
        (c.words, c.at, c.line) = (&l.words, 0, l.number);
        let _ = writeln!(c.out, "L{}: gw_ln = {};", l.number, l.number);
        c.statements().map_err(|e| format!("{e} in {}", l.number))?;
    }
    if let Some((line, _)) = c.fors.first() {
        return Err(format!("FOR without NEXT in {line}"));
    }
    if let Some((n, _)) = c.whiles.first() {
        return Err(format!("WHILE without WEND in {n}"));
    }
    Ok(c.finish(baud))
}

fn quoted(s: &[u8]) -> String {
    let mut o = String::from("\"");
    for &b in s {
        match b {
            b'"' | b'\\' | b'?' => {
                o.push('\\');
                o.push(b.into());
            }
            32..=126 => o.push(b.into()),
            _ => {
                let _ = write!(o, "\\{b:03o}");
            }
        }
    }
    o + "\""
}

fn flash(s: &[u8]) -> String {
    format!("PSTR({}), {}", quoted(s), s.len())
}

impl Compiler<'_> {
    fn finish(self, baud: u32) -> Output {
        let mut o = String::from("// Made by gwbasic-board from a GW-BASIC program.\n");
        o += RUNTIME;
        o += "\n// The program\n";
        let size: usize = self.data.iter().map(|d| d.len() + 1).sum();
        if size > 0 {
            o += "static const char gw_data[] PROGMEM =";
            for d in &self.data {
                let _ = write!(o, "\n  {} \"\\0\"", quoted(d));
            }
            o += ";\n";
        }
        for (v, ty) in &self.vars {
            let _ = writeln!(o, "static {} {v};", ty.c());
        }
        for (v, a) in &self.arrays {
            let n: u32 = a.dims.iter().product();
            let _ = writeln!(o, "static {} {v}[{n}];", a.ty.c());
        }
        o += &self.functions;
        o += "\nstatic void gw_run() {\n  goto start;\nback:\n  gw_tick();\n  switch (gw_pc) {\n";
        for p in 1..=self.points {
            let _ = writeln!(o, "    case {p}: goto P{p};");
        }
        o += "  }\nstart:\n";
        o += &self.out;
        o += "  gw_end();\n  goto back;\n}\n\n";
        let _ = writeln!(
            o,
            "void setup() {{\n  Serial.begin({baud});\n  gw_run();\n}}\n\nvoid loop() {{}}"
        );
        Output {
            cpp: o,
            notes: self.notes,
        }
    }

    fn put(&mut self, s: &str) {
        self.out += "  ";
        self.out += s;
        self.out += "\n";
    }

    fn peek(&self) -> Option<&Word> {
        self.words.get(self.at)
    }
    fn next(&mut self) -> Option<Word> {
        let w = self.words.get(self.at).cloned();
        self.at += 1;
        w
    }
    fn is_sign(&self, c: char) -> bool {
        self.peek() == Some(&Word::Sign(c))
    }
    fn sign(&mut self, c: char) -> bool {
        let yes = self.is_sign(c);
        self.at += usize::from(yes);
        yes
    }
    fn need(&mut self, c: char) -> Res<()> {
        self.sign(c).then_some(()).ok_or_else(|| SYNTAX.into())
    }
    fn is_key(&self, k: &str) -> bool {
        matches!(self.peek(), Some(Word::Key(w)) if w == k)
    }
    fn key(&mut self, k: &str) -> bool {
        let yes = self.is_key(k);
        self.at += usize::from(yes);
        yes
    }
    fn end(&self) -> bool {
        self.peek().is_none() || self.is_sign(':') || self.is_key("ELSE")
    }
    fn point(&mut self) -> u16 {
        self.points += 1;
        self.points
    }
    fn label(&mut self) -> u16 {
        self.labels += 1;
        self.labels
    }

    /// A line number that exists.
    fn target(&mut self) -> Res<u16> {
        let n = match self.next() {
            Some(Word::Number(n)) => n.parse().map_err(|_| SYNTAX)?,
            _ => return Err(SYNTAX.into()),
        };
        if !self.numbers.contains(&n) {
            return Err(format!("Undefined line number {n}"));
        }
        Ok(n)
    }

    fn type_of(&self, name: &str) -> Ty {
        match name.as_bytes()[name.len() - 1] {
            b'%' => Int,
            b'!' => Single,
            b'#' => Double,
            b'$' => Text,
            _ => {
                // The type of FNA is that of A.
                let from = name.strip_prefix("FN").filter(|r| !r.is_empty());
                let c = from.unwrap_or(name).as_bytes()[0];
                self.letters[usize::from(c - b'A')]
            }
        }
    }

    fn c_name(&self, prefix: char, name: &str) -> (String, Ty) {
        let ty = self.type_of(name);
        let mark = match ty {
            Int | Long => 'i',
            Single => 'f',
            Double => 'd',
            Text => 's',
        };
        let bare = name.trim_end_matches(['%', '!', '#', '$']);
        (format!("{prefix}_{}_{mark}", bare.replace('.', "__")), ty)
    }

    /// DEFINT and so on.
    fn def_type(&mut self) -> Res<bool> {
        let ty = match self.peek() {
            Some(Word::Key(k)) => match k.as_str() {
                "DEFINT" => Int,
                "DEFSNG" => Single,
                "DEFDBL" => Double,
                "DEFSTR" => Text,
                _ => return Ok(false),
            },
            _ => return Ok(false),
        };
        self.at += 1;
        loop {
            let a = self.letter()?;
            let b = if self.sign('-') { self.letter()? } else { a };
            self.letters.get_mut(a..=b).ok_or(SYNTAX)?.fill(ty);
            if !self.sign(',') {
                return Ok(true);
            }
        }
    }
    fn letter(&mut self) -> Res<usize> {
        match self.next() {
            Some(Word::Name(n)) if n.len() == 1 => Ok(usize::from(n.as_bytes()[0] - b'A')),
            _ => Err(SYNTAX.into()),
        }
    }

    /// Before compiling: DIM, OPTION BASE and the names of DEF FN.
    fn first_look(&mut self) -> Res<()> {
        while self.at < self.words.len() {
            if self.def_type()? {
                continue;
            }
            if self.key("DIM") {
                loop {
                    let Some(Word::Name(n)) = self.next() else {
                        return Err(SYNTAX.into());
                    };
                    let (name, ty) = self.c_name('a', &n);
                    if !self.sign('(') && !self.sign('[') {
                        return Err(format!("DIM {n} needs a size"));
                    }
                    let mut dims = Vec::new();
                    loop {
                        match self.next() {
                            Some(Word::Number(n)) => {
                                dims.push(n.parse::<u32>().map_err(|_| SYNTAX)? + 1)
                            }
                            _ => return Err("the size in DIM has to be a number".into()),
                        }
                        if !self.sign(',') {
                            break;
                        }
                    }
                    if !self.sign(')') && !self.sign(']') {
                        return Err("the size in DIM has to be a number".into());
                    }
                    if self.arrays.insert(name, Array { dims, ty }).is_some() {
                        return Err("Duplicate Definition".into());
                    }
                    if !self.sign(',') {
                        break;
                    }
                }
            } else if self.key("OPTION") {
                self.at += 1;
                if self.next() == Some(Word::Number("1".into())) {
                    self.base = 1;
                }
            } else if self.key("DEF") {
                if let Some(Word::Name(f)) = self.next() {
                    let mut types = Vec::new();
                    if self.sign('(') {
                        while let Some(Word::Name(p)) = self.next() {
                            types.push(self.type_of(&p));
                            if !self.sign(',') {
                                break;
                            }
                        }
                    }
                    let name = self.c_name('f', &f).0;
                    self.known.insert(name, types);
                }
            } else {
                self.at += 1;
            }
        }
        Ok(())
    }

    /// Statements up to the end of the line, or up to ELSE inside IF.
    fn statements(&mut self) -> Res<()> {
        loop {
            while self.sign(':') {}
            if self.peek().is_none() || self.is_key("ELSE") {
                return Ok(());
            }
            self.statement()?;
            if !self.end() {
                return Err(SYNTAX.into());
            }
        }
    }

    fn jump(&mut self, n: u16) {
        self.put(&format!("gw_tick(); goto L{n};"));
    }

    fn statement(&mut self) -> Res<()> {
        if self.def_type()? {
            return Ok(());
        }
        match self.next() {
            Some(Word::Data(_)) => Ok(()),
            Some(Word::Name(n)) => self.board_or_let(&n),
            Some(Word::Key(k)) => self.keyword(&k),
            _ => Err(SYNTAX.into()),
        }
    }

    fn board_or_let(&mut self, n: &str) -> Res<()> {
        let args = |c: &mut Self, count: usize| -> Res<Vec<Ex>> {
            let mut v = vec![c.expr()?];
            while c.sign(',') {
                v.push(c.expr()?);
            }
            if v.len() != count {
                return Err(SYNTAX.into());
            }
            Ok(v)
        };
        let code = match n {
            "PINMODE" => {
                let pin = self.expr()?.int()?;
                self.need(',')?;
                let mode = match self.next() {
                    Some(Word::Key(k)) if k == "INPUT" => "INPUT",
                    Some(Word::Name(k)) if k == "OUTPUT" => "OUTPUT",
                    Some(Word::Name(k)) if k == "PULLUP" => "INPUT_PULLUP",
                    _ => return Err("PINMODE needs INPUT, OUTPUT or PULLUP".into()),
                };
                format!("pinMode({pin}, {mode});")
            }
            "DIGITALWRITE" | "ANALOGWRITE" => {
                let mut a = args(self, 2)?.into_iter();
                let (pin, v) = (a.next().unwrap().int()?, a.next().unwrap().int()?);
                if n == "DIGITALWRITE" {
                    format!("digitalWrite({pin}, {v} ? HIGH : LOW);")
                } else {
                    format!("analogWrite({pin}, {v});")
                }
            }
            "DELAY" => format!("delay(gw_u({}));", self.expr()?.number()?.code),
            "DELAYMICROS" => {
                format!("delayMicroseconds(gw_u({}));", self.expr()?.number()?.code)
            }
            "TONE" => {
                let pin = self.expr()?.int()?;
                self.need(',')?;
                let f = self.expr()?.number()?.code;
                if self.sign(',') {
                    let ms = self.expr()?.number()?.code;
                    format!("tone({pin}, gw_u({f}), gw_u({ms}));")
                } else {
                    format!("tone({pin}, gw_u({f}));")
                }
            }
            "NOTONE" => format!("noTone({});", self.expr()?.int()?),
            _ => {
                self.at -= 1;
                return self.let_();
            }
        };
        self.put(&code);
        Ok(())
    }

    fn let_(&mut self) -> Res<()> {
        let v = self.variable()?;
        self.need('=')?;
        let e = self.expr()?.to(v.ty)?;
        self.put(&format!("{} = {e};", v.code));
        Ok(())
    }

    fn keyword(&mut self, k: &str) -> Res<()> {
        match k {
            "LET" => self.let_(),
            "PRINT" => self.print(),
            "IF" => self.if_(),
            "GOTO" => {
                let n = self.target()?;
                self.jump(n);
                Ok(())
            }
            "GOSUB" => {
                let (n, p) = (self.target()?, self.point());
                self.put(&format!("gw_push({p}); goto L{n}; P{p}:;"));
                Ok(())
            }
            "RETURN" => {
                if self.end() {
                    self.put("gw_pop(); goto back;");
                } else {
                    let n = self.target()?;
                    self.put(&format!("gw_pop(); goto L{n};"));
                }
                Ok(())
            }
            "ON" => self.on(),
            "FOR" => self.for_(),
            "NEXT" => self.next_(),
            "WHILE" => {
                let n = self.label();
                let e = self.expr()?.number()?.code;
                self.put(&format!(
                    "W{n}: gw_ln = {}; if (!({e})) goto E{n};",
                    self.line
                ));
                self.whiles.push((self.line, n));
                Ok(())
            }
            "WEND" => {
                let (_, n) = self.whiles.pop().ok_or("WEND without WHILE")?;
                self.put(&format!("gw_tick(); goto W{n}; E{n}:;"));
                Ok(())
            }
            "END" | "STOP" | "SYSTEM" => {
                self.put("gw_end();");
                Ok(())
            }
            "DIM" | "OPTION" => {
                // Done in first_look
                while !self.end() {
                    self.at += 1;
                }
                Ok(())
            }
            "DEF" => self.def_fn(),
            "INPUT" => self.input(false),
            "LINE" if self.key("INPUT") => self.input(true),
            "READ" => loop {
                let v = self.variable()?;
                let e = match v.ty {
                    Text => Ex::new(Text, "gw_read(gw_data, sizeof gw_data - 1)".into()),
                    _ => Ex::new(Double, "gw_readn(gw_data, sizeof gw_data - 1)".into()),
                };
                if self.data.is_empty() {
                    return Err("READ, but there is no DATA".into());
                }
                let e = e.to(v.ty)?;
                self.put(&format!("{} = {e};", v.code));
                if !self.sign(',') {
                    return Ok(());
                }
            },
            "RESTORE" => {
                let first = match self.end() {
                    true => 0,
                    false => {
                        let n = self.target()?;
                        self.data_lines[&n]
                    }
                };
                let at: usize = self.data[..first].iter().map(|d| d.len() + 1).sum();
                self.put(&format!("gw_dp = {at};"));
                Ok(())
            }
            "SWAP" => {
                let a = self.variable()?;
                self.need(',')?;
                let b = self.variable()?;
                if a.ty != b.ty {
                    return Err(MISMATCH.into());
                }
                self.put(&format!("gw_swap({}, {});", a.code, b.code));
                Ok(())
            }
            "RANDOMIZE" => {
                let e = match self.end() {
                    true => "(float)micros()".into(),
                    false => self.expr()?.to(Single)?,
                };
                self.put(&format!("gw_randomize({e});"));
                Ok(())
            }
            "MID$" => {
                self.need('(')?;
                let v = self.variable()?;
                let v = v.text()?;
                self.need(',')?;
                let f = self.expr()?.int()?;
                let n = match self.sign(',') {
                    true => self.expr()?.int()?,
                    false => "(int16_t)255".into(),
                };
                self.need(')')?;
                self.need('=')?;
                let e = self.expr()?.text()?;
                self.put(&format!("gw_midset({v}, {f}, {n}, {e});"));
                Ok(())
            }
            "CLS" | "KEY" | "CLEAR" | "WIDTH" | "COLOR" | "LOCATE" => {
                self.notes.push(format!("{k} in {} is left out", self.line));
                while !self.end() {
                    self.at += 1;
                }
                Ok(())
            }
            "SOUND" | "PLAY" | "BEEP" => Err(format!(
                "{k} does not work on a board, use TONE pin, frequency, milliseconds,"
            )),
            _ => Err(format!("{k} does not work on a board,")),
        }
    }

    fn print(&mut self) -> Res<()> {
        if self.is_sign('#') || self.is_key("USING") {
            return Err("PRINT # and PRINT USING do not work on a board,".into());
        }
        let mut newline = true;
        while !self.end() {
            newline = false;
            if self.sign(';') {
            } else if self.sign(',') {
                self.put("gw_zone();");
            } else if self.is_key("TAB") || self.is_key("SPC") {
                let f = if self.is_key("TAB") {
                    "gw_tab"
                } else {
                    "gw_spc"
                };
                self.at += 1;
                self.need('(')?;
                let e = self.expr()?.int()?;
                self.need(')')?;
                self.put(&format!("{f}({e});"));
            } else {
                let alone = |w: Option<&Word>| {
                    matches!(w, None | Some(Word::Sign(';' | ',' | ':')))
                        || matches!(w, Some(Word::Key(k)) if k == "ELSE")
                };
                if let (Some(Word::Text(t)), true) =
                    (self.peek().cloned(), alone(self.words.get(self.at + 1)))
                {
                    self.at += 1;
                    self.put(&format!("gw_prl({});", flash(&t)));
                } else {
                    let e = self.expr()?.code;
                    self.put(&format!("gw_pr({e});"));
                }
                newline = true;
            }
            // A TAB or SPC at the end keeps the line open too.
        }
        if newline {
            self.put("gw_nl();");
        }
        Ok(())
    }

    fn if_(&mut self) -> Res<()> {
        let e = self.expr()?.number()?.code;
        self.sign(',');
        let n = self.label();
        self.put(&format!("if (!({e})) goto E{n};"));
        if self.is_key("GOTO") {
            self.at += 1;
            let t = self.target()?;
            self.jump(t);
        } else if self.key("THEN") {
            self.branch()?;
        } else {
            return Err(SYNTAX.into());
        }
        while self.sign(':') {}
        if self.key("ELSE") {
            let m = self.label();
            self.put(&format!("goto E{m}; E{n}:;"));
            self.branch()?;
            self.put(&format!("E{m}:;"));
        } else {
            self.put(&format!("E{n}:;"));
        }
        Ok(())
    }

    fn branch(&mut self) -> Res<()> {
        if matches!(self.peek(), Some(Word::Number(_))) {
            let t = self.target()?;
            self.jump(t);
            // What stands behind the number is never reached, but it is checked.
        }
        self.statements()
    }

    fn on(&mut self) -> Res<()> {
        if self.is_key("ERROR") {
            return Err("ON ERROR does not work on a board,".into());
        }
        let e = self.expr()?.int()?;
        let sub = match self.next() {
            Some(Word::Key(k)) if k == "GOTO" => false,
            Some(Word::Key(k)) if k == "GOSUB" => true,
            _ => return Err(SYNTAX.into()),
        };
        let mut code = format!("switch (gw_b({e})) {{");
        let p = if sub { self.point() } else { 0 };
        let mut i = 0;
        loop {
            i += 1;
            if !self.is_sign(',') {
                let n = self.target()?;
                let push = if sub {
                    format!("gw_push({p}); ")
                } else {
                    String::new()
                };
                let _ = write!(code, " case {i}: {push}gw_tick(); goto L{n};");
            }
            if !self.sign(',') {
                break;
            }
        }
        code += " }";
        if sub {
            let _ = write!(code, " P{p}:;");
        }
        self.put(&code);
        Ok(())
    }

    fn for_(&mut self) -> Res<()> {
        let v = self.variable()?;
        if !matches!(v.ty, Int | Single) || v.code.contains('[') {
            return Err(MISMATCH.into());
        }
        self.need('=')?;
        let from = self.expr()?.to(v.ty)?;
        if !self.key("TO") {
            return Err(SYNTAX.into());
        }
        let to = self.expr()?;
        let step = match self.key("STEP") {
            true => self.expr()?,
            false => Ex::new(Single, "1.f".into()),
        };
        // The limits are of the variable's type, too.
        let limit = |e: Ex| match v.ty {
            Int => e.int(),
            _ => e.to(Single),
        };
        let (to, step) = (limit(to)?, limit(step)?);
        let p = self.point();
        self.put(&format!("{} = {from};", v.code));
        self.put(&format!(
            "if (!gw_for(&{}, {}, {to}, {step}, {p})) goto N{p}; P{p}:;",
            v.code,
            u8::from(v.ty == Single)
        ));
        self.fors.push((self.line, p));
        Ok(())
    }

    /// NEXT J,I is NEXT J:NEXT I.
    fn next_(&mut self) -> Res<()> {
        loop {
            let v = match self.end() {
                true => None,
                false => Some(self.variable()?.code),
            };
            let var = v.as_ref().map_or("0".into(), |v| format!("&{v}"));
            self.put(&format!("if (gw_next({var})) goto back;"));
            // A loop that does not run goes on behind the NEXT that belongs to it in the text.
            if let Some((_, p)) = self.fors.pop() {
                self.put(&format!("N{p}:;"));
            }
            if !self.sign(',') {
                return Ok(());
            }
        }
    }

    fn def_fn(&mut self) -> Res<()> {
        let Some(Word::Name(f)) = self.next() else {
            return Err("only DEF FN works on a board,".into());
        };
        if !f.starts_with("FN") {
            return Err(SYNTAX.into());
        }
        let mut params = Vec::new();
        if self.sign('(') {
            loop {
                let Some(Word::Name(p)) = self.next() else {
                    return Err(SYNTAX.into());
                };
                let (name, ty) = self.c_name('v', &p);
                params.push(format!("{} {name}", ty.c()));
                self.params.push(name);
                if !self.sign(',') {
                    break;
                }
            }
            self.need(')')?;
        }
        self.need('=')?;
        let (name, ty) = self.c_name('f', &f);
        let e = self.expr()?.to(ty)?;
        self.params.clear();
        let _ = writeln!(
            self.functions,
            "static {} {name}({}) {{ return {e}; }}",
            ty.c(),
            params.join(", ")
        );
        Ok(())
    }

    fn input(&mut self, whole: bool) -> Res<()> {
        self.sign(';');
        let mut prompt = Vec::new();
        let mut mark = !whole;
        if let Some(Word::Text(t)) = self.peek().cloned() {
            self.at += 1;
            prompt = t;
            if self.sign(',') {
                mark = false;
            } else {
                self.need(';')?;
            }
        }
        if self.is_sign('#') {
            return Err("INPUT # does not work on a board,".into());
        }
        if mark {
            prompt.extend(b"? ");
        }
        let say = format!("gw_prl({}); gw_readline();", flash(&prompt));
        if whole {
            let v = self.variable()?.text()?;
            self.put(&format!("{say} {v} = gw_whole();"));
            return Ok(());
        }
        let mut vars = vec![self.variable()?];
        while self.sign(',') {
            vars.push(self.variable()?);
        }
        let types: Vec<u8> = vars
            .iter()
            .map(|v| if v.ty == Text { b's' } else { b'n' })
            .collect();
        self.put(&format!(
            "do {{ {say} }} while (!gw_fits({}));",
            flash(&types)
        ));
        for v in vars {
            let e = match v.ty {
                Text => "gw_part()".into(),
                ty => Ex::new(Double, "gw_val(gw_part())".into()).to(ty)?,
            };
            self.put(&format!("{} = {e};", v.code));
        }
        Ok(())
    }

    /// A variable to read or to set.
    fn variable(&mut self) -> Res<Ex> {
        let Some(Word::Name(n)) = self.next() else {
            return Err(SYNTAX.into());
        };
        if ["LED", "HIGH", "LOW", "MILLIS", "MICROS"].contains(&n.as_str()) {
            return Err(format!(
                "{n} has a meaning of its own here, use another name,"
            ));
        }
        if self.sign('(') || self.sign('[') {
            let (name, ty) = self.c_name('a', &n);
            let mut index = vec![self.expr()?.int()?];
            while self.sign(',') {
                index.push(self.expr()?.int()?);
            }
            if !self.sign(')') && !self.sign(']') {
                return Err(SYNTAX.into());
            }
            let a = self.arrays.entry(name.clone()).or_insert(Array {
                dims: vec![11; index.len()],
                ty,
            });
            if a.dims.len() != index.len() {
                return Err("Subscript out of range".into());
            }
            let mut code = String::new();
            for (i, d) in index.iter().zip(&a.dims) {
                let ix = format!("gw_ix({i}, {d}, {})", self.base);
                code = match code.is_empty() {
                    true => ix,
                    false => format!("({code}) * {d} + {ix}"),
                };
            }
            return Ok(Ex::new(ty, format!("{name}[{code}]")));
        }
        let (name, ty) = self.c_name('v', &n);
        if !self.params.contains(&name) {
            self.vars.insert(name.clone(), ty);
        }
        Ok(Ex::new(ty, name))
    }

    fn expr(&mut self) -> Res<Ex> {
        self.binary(0)
    }

    /// The operators from weakest to strongest, down to NOT.
    fn binary(&mut self, level: usize) -> Res<Ex> {
        const LOGIC: [&str; 5] = ["IMP", "EQV", "XOR", "OR", "AND"];
        let Some(op) = LOGIC.get(level) else {
            return self.not();
        };
        let mut a = self.binary(level + 1)?;
        while self.key(op) {
            let (x, y) = (a.int()?, self.binary(level + 1)?.int()?);
            let code = match *op {
                "AND" => format!("{x} & {y}"),
                "OR" => format!("{x} | {y}"),
                "XOR" => format!("{x} ^ {y}"),
                "EQV" => format!("~({x} ^ {y})"),
                _ => format!("~{x} | {y}"),
            };
            a = Ex::new(Int, format!("(int16_t)({code})"));
        }
        Ok(a)
    }

    fn not(&mut self) -> Res<Ex> {
        if self.key("NOT") {
            let e = self.not()?.int()?;
            return Ok(Ex::new(Int, format!("(int16_t)(~{e})")));
        }
        self.relation()
    }

    fn relation(&mut self) -> Res<Ex> {
        let mut a = self.sum()?;
        loop {
            let (mut less, mut equal, mut more) = (false, false, false);
            loop {
                if self.sign('<') {
                    less = true;
                } else if self.sign('=') {
                    equal = true;
                } else if self.sign('>') {
                    more = true;
                } else {
                    break;
                }
            }
            let op = match (less, equal, more) {
                (false, false, false) => return Ok(a),
                (true, false, false) => "<",
                (true, true, false) => "<=",
                (false, true, false) => "==",
                (false, true, true) => ">=",
                (false, false, true) => ">",
                (true, false, true) => "!=",
                _ => return Err(SYNTAX.into()),
            };
            let b = self.sum()?;
            let code = if a.ty == Text || b.ty == Text {
                format!("gw_cmp({}, {}) {op} 0", a.text()?, b.text()?)
            } else {
                let ty = a.ty.max(b.ty);
                format!("{} {op} {}", a.to(ty)?, b.to(ty)?)
            };
            a = Ex::new(Int, format!("(int16_t)-({code})"));
        }
    }

    fn sum(&mut self) -> Res<Ex> {
        let mut a = self.modulo()?;
        loop {
            let op = match () {
                () if self.sign('+') => '+',
                () if self.sign('-') => '-',
                () => return Ok(a),
            };
            let b = self.modulo()?;
            if op == '+' && a.ty == Text {
                a = Ex::new(Text, format!("gw_cat({}, {})", a.code, b.text()?));
            } else {
                a = arithmetic(a, op, b)?;
            }
        }
    }

    fn modulo(&mut self) -> Res<Ex> {
        let mut a = self.whole_division()?;
        while self.key("MOD") {
            let b = self.whole_division()?;
            a = Ex::new(Int, format!("gw_mod({}, {})", a.int()?, b.int()?));
        }
        Ok(a)
    }

    fn whole_division(&mut self) -> Res<Ex> {
        let mut a = self.product()?;
        while self.sign('\\') {
            let b = self.product()?;
            a = Ex::new(Int, format!("gw_idiv({}, {})", a.int()?, b.int()?));
        }
        Ok(a)
    }

    fn product(&mut self) -> Res<Ex> {
        let mut a = self.negative()?;
        loop {
            if self.sign('*') {
                a = arithmetic(a, '*', self.negative()?)?;
            } else if self.sign('/') {
                let b = self.negative()?.number()?;
                let ty = a.ty.max(b.ty).max(Single);
                a = Ex::new(
                    ty,
                    format!("gw_div<{}>({}, {})", ty.c(), a.to(ty)?, b.to(ty)?),
                );
            } else {
                return Ok(a);
            }
        }
    }

    fn negative(&mut self) -> Res<Ex> {
        if self.sign('+') {
            return self.negative()?.number();
        }
        if !self.sign('-') {
            return self.power();
        }
        let e = self.negative()?.number()?;
        Ok(match e.ty {
            // -32768 fits, 32768 does not.
            Int if e.code.starts_with("(int16_t)")
                && e.code[9..].bytes().all(|c| c.is_ascii_digit()) =>
            {
                Ex::new(Int, format!("(int16_t)-{}", &e.code[9..]))
            }
            Int | Long => Ex::new(Long, format!("(int32_t)-(int32_t){}", e.code)),
            ty => Ex::new(ty, format!("(-{})", e.code)),
        })
    }

    fn power(&mut self) -> Res<Ex> {
        let mut a = self.atom()?;
        while self.sign('^') {
            // 2^-1
            let b = match self.is_sign('-') || self.is_sign('+') {
                true => {
                    let minus = self.is_sign('-');
                    self.at += 1;
                    let e = self.atom()?.to(Single)?;
                    if minus {
                        format!("-{e}")
                    } else {
                        e
                    }
                }
                false => self.atom()?.to(Single)?,
            };
            a = Ex::new(Single, format!("gw_pow({}, {b})", a.to(Single)?));
        }
        Ok(a)
    }

    fn atom(&mut self) -> Res<Ex> {
        match self.next() {
            Some(Word::Number(n)) => number(&n),
            Some(Word::Text(t)) => Ok(Ex::new(Text, format!("gw_lit({})", flash(&t)))),
            Some(Word::Sign('(')) => {
                let mut e = self.expr()?;
                self.need(')')?;
                if e.ty != Text {
                    e.code = format!("({})", e.code);
                }
                Ok(e)
            }
            Some(Word::Key(k)) => self.function(&k),
            Some(Word::Name(n)) => self.named(&n),
            _ => Err(SYNTAX.into()),
        }
    }

    fn named(&mut self, n: &str) -> Res<Ex> {
        let one = |c: &mut Self| -> Res<String> {
            c.need('(')?;
            let e = c.expr()?.int()?;
            c.need(')')?;
            Ok(e)
        };
        Ok(match n {
            "LED" => Ex::new(Int, "(int16_t)LED_BUILTIN".into()),
            "HIGH" => Ex::new(Int, "(int16_t)1".into()),
            "LOW" => Ex::new(Int, "(int16_t)0".into()),
            "MILLIS" => Ex::new(Double, "(double)millis()".into()),
            "MICROS" => Ex::new(Double, "(double)micros()".into()),
            "DIGITALREAD" => Ex::new(Int, format!("(int16_t)digitalRead({})", one(self)?)),
            "ANALOGREAD" => Ex::new(Int, format!("(int16_t)analogRead({})", one(self)?)),
            _ => {
                let (f, ty) = self.c_name('f', n);
                if let Some(types) = self.known.get(&f).cloned() {
                    let mut args = Vec::new();
                    for (i, t) in types.iter().enumerate() {
                        self.need(if i == 0 { '(' } else { ',' })?;
                        args.push(self.expr()?.to(*t)?);
                    }
                    if !types.is_empty() {
                        self.need(')')?;
                    }
                    return Ok(Ex::new(ty, format!("{f}({})", args.join(", "))));
                }
                if n.starts_with("FN") {
                    return Err("Undefined user function".into());
                }
                self.at -= 1;
                self.variable()?
            }
        })
    }

    fn function(&mut self, k: &str) -> Res<Ex> {
        match k {
            "INKEY$" => return Ok(Ex::new(Text, "gw_inkey()".into())),
            "TIMER" => return Ok(Ex::new(Single, "gw_timer()".into())),
            "INPUT" if self.sign('$') => {
                self.need('(')?;
                let n = self.expr()?.int()?;
                self.need(')')?;
                return Ok(Ex::new(Text, format!("gw_chars({n})")));
            }
            "RND" if !self.is_sign('(') => {
                return Ok(Ex::new(Single, "gw_rnd(1.f)".into()));
            }
            _ => {}
        }
        const KNOWN: &str = " ABS SGN INT FIX CINT CSNG CDBL SQR SIN COS TAN ATN EXP LOG RND LEN \
            ASC CHR$ STR$ VAL SPACE$ STRING$ LEFT$ RIGHT$ MID$ INSTR HEX$ OCT$ FRE ";
        if !KNOWN.contains(&format!(" {k} ")) {
            return Err(format!("{k} does not work on a board,"));
        }
        self.need('(')?;
        let mut a = vec![self.expr()?];
        while self.sign(',') {
            a.push(self.expr()?);
        }
        self.need(')')?;
        let count = a.len();
        let mut a = a.into_iter();
        let x = a.next().expect("one at least");
        let mut more = || a.next().ok_or_else(|| SYNTAX.to_string());
        let (ty, code) = match k {
            "ABS" => match x.number()? {
                Ex {
                    ty: Int | Long,
                    code,
                } => (Long, format!("(int32_t)labs({code})")),
                Ex { ty, code } => (ty, format!("({})fabs({code})", ty.c())),
            },
            "SGN" => (Int, format!("gw_sgn({})", x.number()?.code)),
            "INT" | "FIX" => match x.number()? {
                e @ Ex { ty: Int | Long, .. } => (e.ty, e.code),
                Ex { ty, code } => {
                    let f = if k == "INT" { "floor" } else { "trunc" };
                    (ty, format!("({})({f}({code}))", ty.c()))
                }
            },
            "CINT" => (Int, x.int()?),
            "CSNG" => (Single, x.to(Single)?),
            "CDBL" => (Double, x.to(Double)?),
            "SQR" => (Single, format!("gw_sqr({})", x.to(Single)?)),
            "LOG" => (Single, format!("gw_log({})", x.to(Single)?)),
            "SIN" | "COS" | "TAN" | "ATN" | "EXP" => {
                let f = match k {
                    "SIN" => "sinf",
                    "COS" => "cosf",
                    "TAN" => "tanf",
                    "ATN" => "atanf",
                    _ => "expf",
                };
                (Single, format!("{f}({})", x.to(Single)?))
            }
            "RND" => (Single, format!("gw_rnd({})", x.to(Single)?)),
            "LEN" => (Int, format!("(int16_t)({}).n", x.text()?)),
            "ASC" => (Int, format!("gw_asc({})", x.text()?)),
            "CHR$" => (Text, format!("gw_chr({})", x.int()?)),
            "STR$" => (Text, format!("gw_str({})", x.number()?.code)),
            "VAL" => (Double, format!("gw_val({})", x.text()?)),
            "SPACE$" => (Text, format!("gw_fill({}, (int16_t)32)", x.int()?)),
            "STRING$" => {
                let c = match more()? {
                    e if e.ty == Text => e.code,
                    e => e.int()?,
                };
                (Text, format!("gw_fill({}, {c})", x.int()?))
            }
            "LEFT$" => (Text, format!("gw_left({}, {})", x.text()?, more()?.int()?)),
            "RIGHT$" => (Text, format!("gw_right({}, {})", x.text()?, more()?.int()?)),
            "MID$" => {
                let f = more()?.int()?;
                let n = match count {
                    2 => "(int16_t)255".into(),
                    _ => more()?.int()?,
                };
                (Text, format!("gw_mid({}, {f}, {n})", x.text()?))
            }
            "INSTR" => match count {
                2 => {
                    let b = more()?.text()?;
                    (Int, format!("gw_instr(1, {}, {b})", x.text()?))
                }
                _ => {
                    let (s, b) = (more()?.text()?, more()?.text()?);
                    (Int, format!("gw_instr({}, {s}, {b})", x.int()?))
                }
            },
            "HEX$" => (Text, format!("gw_base({}, 4)", x.to(Single)?)),
            "OCT$" => (Text, format!("gw_base({}, 3)", x.to(Single)?)),
            _ => return Err(format!("{k} does not work on a board,")),
        };
        if more().is_ok() {
            return Err(SYNTAX.into());
        }
        Ok(Ex::new(ty, code))
    }
}

fn arithmetic(a: Ex, op: char, b: Ex) -> Res<Ex> {
    let (a, b) = (a.number()?, b.number()?);
    let ty = match (a.ty, b.ty) {
        (Int, Int) => Long,
        (x, y) => x.max(y).max(Single),
    };
    Ok(Ex::new(
        ty,
        format!("({}){op}({})", a.to(ty)?, b.to(ty)?).replacen('(', &format!("({})((", ty.c()), 1)
            + ")",
    ))
}

fn number(n: &str) -> Res<Ex> {
    if let Some(r) = n.strip_prefix('&') {
        let (base, digits) = match r.as_bytes().first() {
            Some(b'H' | b'h') => (16, &r[1..]),
            Some(b'O' | b'o') => (8, &r[1..]),
            _ => (8, r),
        };
        let v = u16::from_str_radix(digits, base).map_err(|_| SYNTAX)?;
        return Ok(Ex::new(Int, format!("(int16_t){}", v as i16)));
    }
    let digits = n.bytes().filter(u8::is_ascii_digit).count();
    let bare = n.trim_end_matches(['!', '#', '%']).replace('D', "E");
    if let (Ok(v), false) = (bare.parse::<i16>(), n.ends_with(['!', '#'])) {
        return Ok(Ex::new(Int, format!("(int16_t){v}")));
    }
    let v: f64 = bare.parse().map_err(|_| SYNTAX)?;
    let double =
        n.ends_with('#') || n.contains('D') || digits > 7 && !n.ends_with('!') && !n.contains('E');
    Ok(match double {
        true => Ex::new(Double, format!("{v:e}")),
        false => Ex::new(Single, format!("{v:e}f")),
    })
}
