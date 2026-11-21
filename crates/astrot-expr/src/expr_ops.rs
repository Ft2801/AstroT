// -----------------------------------------------------------------------------
// This file is part of AstroT, a Professional Astrophotography Processing Suite.
// Copyright (C) 2026 Fabio Tempera (Ft2801)
//
// AstroT is free software: you can redistribute it and/or modify it under the
// terms of the GNU General Public License as published by the Free Software
// Foundation, either version 3 of the License, or (at your option) any later
// version.
//
// AstroT is distributed in the hope that it will be useful, but WITHOUT ANY
// WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS FOR
// A PARTICULAR PURPOSE.  See the GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License along with
// AstroT.  If not, see <https://www.gnu.org/licenses/>.
//
// -----------------------------------------------------------------------------
// Prominent Notice of Modification and Original Copyright
// -----------------------------------------------------------------------------
// This file is derived from or incorporates code from TStar
// (https://github.com/Ft2801/TStar), a Professional Astrophotography
// Processing Suite, Copyright (C) 2026 Fabio Tempera (Ft2801), licensed
// under GPL-3.0.  Modified by Fabio Tempera (Ft2801) in 2026.
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
    Mod,
    Mtf,
    Gamma,
    Clamp,
    Min,
    Max,
    Iif,
    Abs,
    Sqrt,
    Log,
    Sin,
    Cos,
    Exp,
    Ln,
    Log2,
    Floor,
    Ceil,
    Tan,
    PowF,
    Sign,
    Trunc,
    Asin,
    Acos,
    Atan,
    Atan2,
    Sinh,
    Cosh,
    Tanh,
    Gt,
    Ge,
    Lt,
    Le,
    Eq,
    Ne,
    And,
    Or,
    Not,
}

/// A parsed expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Const(f64),
    R,
    G,
    B,
    /// 1-based image index, channel (`None`: the target channel).
    Img(usize, Option<usize>),
    Call(Op, Vec<Node>),
}

/// An image reference (`PMEvalCtx::ImgRef`): planar samples, TStar row order.
#[derive(Debug, Clone, Copy)]
pub struct ImgRef<'a> {
    pub planes: &'a [Vec<f32>],
    pub width: usize,
    pub height: usize,
}

impl ImgRef<'_> {
    fn get(&self, px: usize, py: usize, chan: usize) -> f32 {
        if self.planes.is_empty() || px >= self.width || py >= self.height {
            return 0.0;
        }
        let c = chan.min(self.planes.len() - 1);
        self.planes[c][py * self.width + px]
    }
}

/// Per-pixel evaluation context (`PMEvalCtx`).
#[derive(Debug)]
pub struct Ctx<'a> {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub target: usize,
    pub imgs: &'a [ImgRef<'a>],
    pub px: usize,
    pub py: usize,
}

/// libstdc++ `std::min` / `std::max` / `std::clamp` (argument order matters for NaN).
fn std_min(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}
fn std_max(a: f64, b: f64) -> f64 {
    if a < b { b } else { a }
}
fn std_clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if hi < v {
        hi
    } else {
        v
    }
}

fn truth(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

impl Node {
    /// `ASTNode::eval`.
    pub fn eval(&self, ctx: &Ctx) -> f64 {
        match self {
            Node::Const(v) => *v,
            Node::R => ctx.r,
            Node::G => ctx.g,
            Node::B => ctx.b,
            Node::Img(i, chan) => {
                if *i < 1 || *i > ctx.imgs.len() {
                    return 0.0;
                }
                f64::from(ctx.imgs[*i - 1].get(ctx.px, ctx.py, chan.unwrap_or(ctx.target)))
            }
            Node::Call(op, c) => {
                let m = |k: usize| c.get(k).map_or(0.0, |n| n.eval(ctx));
                match op {
                    Op::Add => m(0) + m(1),
                    Op::Sub => m(0) - m(1),
                    Op::Mul => m(0) * m(1),
                    Op::Div => {
                        let d = m(1);
                        if d == 0.0 { 1.0 } else { m(0) / d }
                    }
                    Op::Mod => {
                        let d = m(1);
                        if d == 0.0 { 0.0 } else { m(0) % d }
                    }
                    Op::Pow | Op::PowF => m(0).powf(m(1)),
                    Op::Abs => m(0).abs(),
                    Op::Sqrt => std_max(0.0, m(0)).sqrt(),
                    Op::Log => std_max(1e-300, m(0)).log10(),
                    Op::Ln => std_max(1e-300, m(0)).ln(),
                    Op::Log2 => std_max(1e-300, m(0)).log2(),
                    Op::Exp => m(0).exp(),
                    Op::Sin => m(0).sin(),
                    Op::Cos => m(0).cos(),
                    Op::Tan => m(0).tan(),
                    Op::Asin => m(0).asin(),
                    Op::Acos => m(0).acos(),
                    Op::Atan => m(0).atan(),
                    Op::Atan2 => m(0).atan2(m(1)),
                    Op::Sinh => m(0).sinh(),
                    Op::Cosh => m(0).cosh(),
                    Op::Tanh => m(0).tanh(),
                    Op::Floor => m(0).floor(),
                    Op::Ceil => m(0).ceil(),
                    Op::Trunc => m(0).trunc(),
                    Op::Sign => {
                        let x = m(0);
                        if x > 0.0 {
                            1.0
                        } else if x < 0.0 {
                            -1.0
                        } else {
                            0.0
                        }
                    }
                    Op::Min => std_min(m(0), m(1)),
                    Op::Max => std_max(m(0), m(1)),
                    Op::Mtf => {
                        let (mm, x) = (m(0), m(1));
                        let den = ((2.0 * mm - 1.0) * x) - mm;
                        if den.abs() < 1e-15 { x } else { ((mm - 1.0) * x) / den }
                    }
                    Op::Gamma => std_max(0.0, m(0)).powf(m(1)),
                    Op::Clamp => std_clamp(m(0), m(1), m(2)),
                    Op::Iif => {
                        if m(0) > 0.0 {
                            m(1)
                        } else {
                            m(2)
                        }
                    }
                    Op::Gt => truth(m(0) > m(1)),
                    Op::Ge => truth(m(0) >= m(1)),
                    Op::Lt => truth(m(0) < m(1)),
                    Op::Le => truth(m(0) <= m(1)),
                    Op::Eq => truth(m(0) == m(1)),
                    Op::Ne => truth(m(0) != m(1)),
                    Op::And => truth(m(0) != 0.0 && m(1) != 0.0),
                    Op::Or => truth(m(0) != 0.0 || m(1) != 0.0),
                    Op::Not => truth(m(0) == 0.0),
                }
            }
        }
    }
}

/// `PMParser`.
struct Parser {
    s: Vec<char>,
    pos: usize,
    error: Option<String>,
}

/// `QString::toDouble` on a numeric token: the whole token must convert, else 0.
fn qt_to_double(t: &str) -> f64 {
    let (v, used) = crate::tinyexpr::c_strtod(t.as_bytes());
    if used == t.len() && used > 0 { v } else { 0.0 }
}

/// `QString::toInt(&ok)` (base 10, optional sign, surrounding blanks allowed).
fn qt_to_int(t: &str) -> Option<i64> {
    let t = t.trim();
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: i64 = t.parse().ok()?;
    i32::try_from(v).ok().map(i64::from)
}

impl Parser {
    fn len(&self) -> usize {
        self.s.len()
    }
    fn at(&self, i: usize) -> char {
        self.s.get(i).copied().unwrap_or('\0')
    }
    fn skip_ws(&mut self) {
        while self.pos < self.len() && self.s[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }
    fn match_str(&mut self, m: &str) -> bool {
        let n = m.chars().count();
        if self.pos + n > self.len() {
            return false;
        }
        if m.chars().enumerate().all(|(i, c)| self.s[self.pos + i] == c) {
            self.pos += n;
            true
        } else {
            false
        }
    }
    fn set_error(&mut self, e: String) {
        self.error = Some(e);
    }

    fn logical_or(&mut self) -> Node {
        let mut node = self.logical_and();
        while self.pos < self.len() {
            self.skip_ws();
            if self.match_str("||") {
                let r = self.logical_and();
                node = Node::Call(Op::Or, vec![node, r]);
            } else {
                break;
            }
        }
        node
    }

    fn logical_and(&mut self) -> Node {
        let mut node = self.comparison();
        while self.pos < self.len() {
            self.skip_ws();
            if self.match_str("&&") {
                let r = self.comparison();
                node = Node::Call(Op::And, vec![node, r]);
            } else {
                break;
            }
        }
        node
    }

    fn comparison(&mut self) -> Node {
        let mut node = self.expression();
        while self.pos < self.len() {
            self.skip_ws();
            if self.pos >= self.len() {
                break;
            }
            let op = if self.match_str("==") {
                Op::Eq
            } else if self.match_str("!=") {
                Op::Ne
            } else if self.match_str(">=") {
                Op::Ge
            } else if self.match_str("<=") {
                Op::Le
            } else if self.at(self.pos) == '>' && (self.pos + 1 >= self.len() || self.at(self.pos + 1) != '=') {
                self.pos += 1;
                Op::Gt
            } else if self.at(self.pos) == '<' && (self.pos + 1 >= self.len() || self.at(self.pos + 1) != '=') {
                self.pos += 1;
                Op::Lt
            } else {
                break;
            };
            let r = self.expression();
            node = Node::Call(op, vec![node, r]);
        }
        node
    }

    fn expression(&mut self) -> Node {
        let mut node = self.term();
        while self.pos < self.len() {
            self.skip_ws();
            if self.pos >= self.len() {
                break;
            }
            let op = match self.at(self.pos) {
                '+' => Op::Add,
                '-' => Op::Sub,
                _ => break,
            };
            self.pos += 1;
            let r = self.term();
            node = Node::Call(op, vec![node, r]);
        }
        node
    }

    fn term(&mut self) -> Node {
        let mut node = self.power();
        while self.pos < self.len() {
            self.skip_ws();
            if self.pos >= self.len() {
                break;
            }
            let op = match self.at(self.pos) {
                '*' => Op::Mul,
                '/' => Op::Div,
                '%' => Op::Mod,
                _ => break,
            };
            self.pos += 1;
            let r = self.power();
            node = Node::Call(op, vec![node, r]);
        }
        node
    }

    fn power(&mut self) -> Node {
        let node = self.factor();
        self.skip_ws();
        if self.pos < self.len() && self.at(self.pos) == '^' {
            self.pos += 1;
            let r = self.factor();
            return Node::Call(Op::Pow, vec![node, r]);
        }
        node
    }

    fn factor(&mut self) -> Node {
        self.skip_ws();
        if self.pos >= self.len() {
            return Node::Const(0.0);
        }
        let c = self.at(self.pos);
        match c {
            '~' => {
                self.pos += 1;
                let f = self.factor();
                return Node::Call(Op::Sub, vec![Node::Const(1.0), f]);
            }
            '!' => {
                self.pos += 1;
                let f = self.factor();
                return Node::Call(Op::Not, vec![f]);
            }
            '-' => {
                self.pos += 1;
                let f = self.factor();
                return Node::Call(Op::Sub, vec![Node::Const(0.0), f]);
            }
            '(' => {
                self.pos += 1;
                let node = self.logical_or();
                self.skip_ws();
                if self.pos >= self.len() {
                    self.set_error("Missing closing parenthesis".into());
                    return node;
                }
                if self.at(self.pos) == ')' {
                    self.pos += 1;
                } else {
                    let found = self.at(self.pos);
                    self.set_error(format!("Expected ')' but found '{found}'"));
                }
                return node;
            }
            _ => {}
        }
        if c.is_numeric() || c == '.' {
            let start = self.pos;
            while self.pos < self.len() {
                let d = self.at(self.pos);
                let exp_sign = (d == '+' || d == '-') && self.pos > start && matches!(self.at(self.pos - 1), 'e' | 'E');
                if d.is_numeric() || d == '.' || d == 'e' || d == 'E' || exp_sign {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            let tok: String = self.s[start..self.pos].iter().collect();
            return Node::Const(qt_to_double(&tok));
        }
        if c.is_alphabetic() {
            let start = self.pos;
            while self.pos < self.len() && (self.at(self.pos).is_alphanumeric() || self.at(self.pos) == '_') {
                self.pos += 1;
            }
            let name: String = self.s[start..self.pos].iter().collect::<String>().to_lowercase();
            match name.as_str() {
                "pi" => return Node::Const(std::f64::consts::PI),
                "e" => return Node::Const(std::f64::consts::E),
                "r" => return Node::R,
                "g" => return Node::G,
                "b" => return Node::B,
                _ => {}
            }
            if name.chars().count() >= 2 && name.starts_with('i') {
                if let Some(idx) = qt_to_int(&name[1..]).filter(|v| (1..=10).contains(v)) {
                    let mut chan = None;
                    self.skip_ws();
                    if self.pos < self.len() && self.at(self.pos) == '.' {
                        let saved = self.pos;
                        self.pos += 1;
                        let cs = self.pos;
                        while self.pos < self.len() && self.at(self.pos).is_alphabetic() {
                            self.pos += 1;
                        }
                        let ch: String = self.s[cs..self.pos].iter().collect::<String>().to_lowercase();
                        match ch.as_str() {
                            "r" => chan = Some(0),
                            "g" => chan = Some(1),
                            "b" => chan = Some(2),
                            _ => self.pos = saved,
                        }
                    }
                    return Node::Img(idx as usize, chan);
                }
            }
            self.skip_ws();
            if self.pos < self.len() && self.at(self.pos) == '(' {
                self.pos += 1;
                let mut args = Vec::new();
                self.skip_ws();
                if self.pos < self.len() && self.at(self.pos) != ')' {
                    args.push(self.logical_or());
                    self.skip_ws();
                    while self.pos < self.len() && self.at(self.pos) == ',' {
                        self.pos += 1;
                        self.skip_ws();
                        args.push(self.logical_or());
                        self.skip_ws();
                    }
                }
                if self.pos >= self.len() {
                    self.set_error(format!("Unclosed function call: {name}"));
                    return Node::Const(0.0);
                }
                // The closing character is skipped whatever it is.
                self.pos += 1;
                return match resolve_function(&name, args.len()) {
                    Ok(op) => Node::Call(op, args),
                    Err(e) => {
                        self.set_error(e);
                        Node::Const(0.0)
                    }
                };
            }
            self.set_error(format!("Unknown variable '{name}'. Use r, g, b, or I1..I10 (with optional .r/.g/.b)."));
        }
        Node::Const(0.0)
    }
}

/// `PMParser::resolveFunction`.
fn resolve_function(name: &str, n: usize) -> Result<Op, String> {
    let op = match (n, name) {
        (2, "mtf") => Some(Op::Mtf),
        (2, "gamma") => Some(Op::Gamma),
        (2, "pow") => Some(Op::PowF),
        (2, "min") => Some(Op::Min),
        (2, "max") => Some(Op::Max),
        (2, "atan2") => Some(Op::Atan2),
        (3, "clamp") => Some(Op::Clamp),
        (3, "iif" | "iff") => Some(Op::Iif),
        (1, "abs") => Some(Op::Abs),
        (1, "sqrt") => Some(Op::Sqrt),
        (1, "log" | "log10") => Some(Op::Log),
        (1, "ln") => Some(Op::Ln),
        (1, "log2") => Some(Op::Log2),
        (1, "exp") => Some(Op::Exp),
        (1, "sin") => Some(Op::Sin),
        (1, "cos") => Some(Op::Cos),
        (1, "tan") => Some(Op::Tan),
        (1, "asin") => Some(Op::Asin),
        (1, "acos") => Some(Op::Acos),
        (1, "atan") => Some(Op::Atan),
        (1, "sinh") => Some(Op::Sinh),
        (1, "cosh") => Some(Op::Cosh),
        (1, "tanh") => Some(Op::Tanh),
        (1, "floor") => Some(Op::Floor),
        (1, "ceil") => Some(Op::Ceil),
        (1, "trunc") => Some(Op::Trunc),
        (1, "sign") => Some(Op::Sign),
        _ => None,
    };
    op.ok_or_else(|| {
        if n > 0 { format!("Unknown function '{name}' with {n} arguments") } else { format!("Unknown variable or function: '{name}'") }
    })
}

/// Parse one expression (`PMParser(s).parse()`); `Err` carries the last error message.
pub fn parse(s: &str) -> Result<Node, String> {
    let mut p = Parser { s: s.chars().collect(), pos: 0, error: None };
    let n = p.logical_or();
    match p.error {
        Some(e) => Err(e),
        None => Ok(n),
    }
}

/// Channel expressions of an input (`R = ...; G = ...; B = ...;`), or the shared expression.
#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub channels: [Option<Node>; 3],
}

/// `\s` of PCRE2 without Unicode properties (QRegularExpression's default).
fn pcre_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r')
}

/// Global matches of `([RGB])\s*=\s*([^;]+);?` (case-insensitive): (target index, part).
fn assignments(expr: &str) -> Vec<(usize, String)> {
    let s: Vec<char> = expr.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let t = match s[i] {
            'R' | 'r' => 0,
            'G' | 'g' => 1,
            'B' | 'b' => 2,
            _ => {
                i += 1;
                continue;
            }
        };
        let mut j = i + 1;
        while j < s.len() && pcre_space(s[j]) {
            j += 1;
        }
        if j >= s.len() || s[j] != '=' {
            i += 1;
            continue;
        }
        let ws_start = j + 1;
        let mut k = ws_start;
        while k < s.len() && pcre_space(s[k]) {
            k += 1;
        }
        // `\s*` gives back blanks when `[^;]+` would otherwise be empty.
        let mut cap = k;
        while cap > ws_start && (cap >= s.len() || s[cap] == ';') {
            cap -= 1;
        }
        if cap >= s.len() || s[cap] == ';' {
            i += 1;
            continue;
        }
        let mut end = cap;
        while end < s.len() && s[end] != ';' {
            end += 1;
        }
        out.push((t, s[cap..end].iter().collect()));
        i = if end < s.len() { end + 1 } else { end };
    }
    out
}

/// Parse an input like `evaluateExpression`.
pub fn compile(expr: &str) -> Result<Program, String> {
    let mut channels: [Option<Node>; 3] = [None, None, None];
    for (t, part) in assignments(expr) {
        let node = parse(part.trim()).map_err(|e| format!("Parse error in {} expression: {e}", ['R', 'G', 'B'][t]))?;
        channels[t] = Some(node);
    }
    if channels.iter().all(Option::is_none) {
        let node = parse(expr.trim()).map_err(|e| format!("Parse error: {e}"))?;
        channels = [Some(node.clone()), Some(node.clone()), Some(node)];
    }
    Ok(Program { channels })
}

/// `evaluateExpression` on planar data (TStar row order) of `width` x `height`.
pub fn evaluate(prog: &Program, planes: &mut [Vec<f32>], width: usize, height: usize, refs: &[ImgRef], rescale: bool) {
    let nchans = planes.len();
    let max_chan = nchans.min(3);
    let src: Vec<Vec<f32>> = planes.to_vec();
    let (mut gmin, mut gmax) = (1e30f64, -1e30f64);
    crate::parx::simd(|| {
        for py in 0..height {
            for px in 0..width {
                let i = py * width + px;
                let mut ctx = Ctx {
                    r: if nchans > 0 { f64::from(src[0][i]) } else { 0.0 },
                    g: if nchans > 1 { f64::from(src[1][i]) } else { 0.0 },
                    b: if nchans > 2 { f64::from(src[2][i]) } else { 0.0 },
                    target: 0,
                    imgs: refs,
                    px,
                    py,
                };
                for (c, slot) in prog.channels.iter().enumerate().take(max_chan) {
                    let Some(node) = slot.as_ref() else { continue };
                    ctx.target = c;
                    let res = node.eval(&ctx);
                    if rescale {
                        if res < gmin {
                            gmin = res;
                        }
                        if res > gmax {
                            gmax = res;
                        }
                        planes[c][i] = res as f32;
                    } else {
                        planes[c][i] = std_clamp(res, 0.0, 1.0) as f32;
                    }
                }
            }
        }
    });
    if rescale && gmax > gmin {
        let den = gmax - gmin;
        for v in planes.iter_mut().flatten() {
            *v = ((f64::from(*v) - gmin) / den) as f32;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ev(s: &str) -> f64 {
        let n = parse(s).unwrap();
        n.eval(&Ctx { r: 0.25, g: 0.5, b: 0.75, target: 0, imgs: &[], px: 0, py: 0 })
    }

    #[test]
    fn grammar_follows_tstar() {
        assert_eq!(ev("r + g * b"), 0.25 + 0.375);
        assert_eq!(ev("2^3^2"), 8.0);
        assert_eq!(ev("-2^2"), 4.0);
        assert_eq!(ev("~r"), 0.75);
        assert_eq!(ev("!r"), 0.0);
        assert_eq!(ev("r + * 2"), 0.25);
        assert_eq!(ev("r )"), 0.25);
        assert_eq!(ev("1/0"), 1.0);
        assert_eq!(ev("5%0"), 0.0);
        assert_eq!(ev("R"), 0.25);
        assert_eq!(ev("PI"), std::f64::consts::PI);
        assert_eq!(ev("2e"), 0.0);
        assert_eq!(ev("1.5e1"), 15.0);
        assert_eq!(ev("iif(r>0.2, g, b)"), 0.5);
        assert_eq!(ev("clamp(b*2, 0, 1)"), 1.0);
        assert_eq!(ev("mtf(0.5, r)"), 0.25);
        assert_eq!(ev("sqrt(-1)"), 0.0);
        assert_eq!(ev("I3"), 0.0);
    }

    #[test]
    fn errors_keep_the_last_message() {
        assert_eq!(parse("foo + bar"), Err("Unknown variable 'bar'. Use r, g, b, or I1..I10 (with optional .r/.g/.b).".into()));
        assert_eq!(parse("min(r)"), Err("Unknown function 'min' with 1 arguments".into()));
        assert_eq!(parse("(r"), Err("Missing closing parenthesis".into()));
        assert_eq!(parse("sqrt(r"), Err("Unclosed function call: sqrt".into()));
    }

    #[test]
    fn channel_assignments() {
        assert_eq!(assignments("R = r*0.5; G = g"), vec![(0, "r*0.5".to_string()), (1, "g".to_string())]);
        assert_eq!(assignments("r == g"), vec![(0, "= g".to_string())]);
        assert_eq!(assignments("R = ;"), vec![(0, " ".to_string())]);
        assert!(assignments("R =;").is_empty());
        let p = compile("B = I1.b; R = 1 - r").unwrap();
        assert!(p.channels[1].is_none());
        assert_eq!(p.channels[2], Some(Node::Img(1, Some(2))));
    }

    #[test]
    fn evaluation_clamps_or_rescales() {
        let mut planes = vec![vec![0.2f32, 0.4], vec![0.6, 0.8], vec![0.1, 0.9]];
        evaluate(&compile("r * 3").unwrap(), &mut planes, 2, 1, &[], false);
        assert_eq!(planes[0], vec![(f64::from(0.2f32) * 3.0) as f32, 1.0]);
        let mut planes = vec![vec![0.2f32, 0.4]];
        evaluate(&compile("r * 3").unwrap(), &mut planes, 2, 1, &[], true);
        // TStar rescales the float-rounded results with the double minimum and maximum.
        let lo = f64::from(0.2f32) * 3.0;
        let hi = f64::from(0.4f32) * 3.0;
        assert_eq!(planes[0], vec![((f64::from(lo as f32) - lo) / (hi - lo)) as f32, ((f64::from(hi as f32) - lo) / (hi - lo)) as f32]);
    }
}
