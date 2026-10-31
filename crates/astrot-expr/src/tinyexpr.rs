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
// This file is derived from or incorporates code from Siril
// (https://gitlab.com/free-astro/siril), Copyright (C) 2012-2026 Cyril
// Richard, Vincent Hourdin and the Siril contributors (team free-astro),
// licensed under GPL-3.0-or-later.  Modified by Fabio Tempera (Ft2801)
// in 2026.
// -----------------------------------------------------------------------------

use crate::libm64;

/// Built-in functions and operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Func {
    Abs,
    Acos,
    Acosh,
    Asin,
    Asinh,
    Atan,
    Atan2,
    /// `atanh`, registered by the engine as a two-argument function.
    Atanh2,
    Ceil,
    Cos,
    Cosh,
    E,
    Exp,
    Fac,
    Floor,
    Iif,
    Ln,
    /// `log` and `log10`.
    Log10,
    Log2,
    Max,
    Min,
    Mtf,
    Ncr,
    Npr,
    Pi,
    Pow,
    Sign,
    Sin,
    Sinh,
    Sqrt,
    Tan,
    Tanh,
    Trunc,
    Add,
    Sub,
    Mul,
    Div,
    Fmod,
    /// `1 - a` (unary `~`, and binary `~` which ignores its right operand).
    Inverse,
    Neg,
    Comma,
    Gt,
    Ge,
    Lt,
    Le,
    Eq,
    Ne,
    And,
    Or,
    Not,
    NotNot,
    NegNot,
    NegNotNot,
}

/// The built-in table (`functions[]`): name, function, arity.
const BUILTINS: &[(&str, Func, usize)] = &[
    ("abs", Func::Abs, 1),
    ("acos", Func::Acos, 1),
    ("acosh", Func::Acosh, 1),
    ("asin", Func::Asin, 1),
    ("asinh", Func::Asinh, 1),
    ("atan", Func::Atan, 1),
    ("atan2", Func::Atan2, 2),
    ("atanh", Func::Atanh2, 2),
    ("ceil", Func::Ceil, 1),
    ("cos", Func::Cos, 1),
    ("cosh", Func::Cosh, 1),
    ("e", Func::E, 0),
    ("exp", Func::Exp, 1),
    ("fac", Func::Fac, 1),
    ("floor", Func::Floor, 1),
    ("iif", Func::Iif, 3),
    ("ln", Func::Ln, 1),
    ("log", Func::Log10, 1),
    ("log10", Func::Log10, 1),
    ("log2", Func::Log2, 1),
    ("max", Func::Max, 2),
    ("min", Func::Min, 2),
    ("mtf", Func::Mtf, 2),
    ("ncr", Func::Ncr, 2),
    ("npr", Func::Npr, 2),
    ("pi", Func::Pi, 0),
    ("pow", Func::Pow, 2),
    ("sign", Func::Sign, 1),
    ("sin", Func::Sin, 1),
    ("sinh", Func::Sinh, 1),
    ("sqrt", Func::Sqrt, 1),
    ("tan", Func::Tan, 1),
    ("tanh", Func::Tanh, 1),
    ("trunc", Func::Trunc, 1),
];

/// A compiled expression.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Const(f64),
    /// Index into the variable values given to [`Node::eval`].
    Var(usize),
    Call(Func, Vec<Node>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tok {
    Null,
    Error,
    End,
    Sep,
    Open,
    Close,
    Number(f64),
    Variable(usize),
    Infix(Func),
    Function(Func, usize),
}

struct State<'a> {
    src: &'a [u8],
    next: usize,
    tok: Tok,
    vars: &'a [&'a str],
}

/// C `strtod` on a string starting with a digit or a dot: the value and the number of bytes
/// consumed (0 when no conversion is possible, as for a lone `.`).
pub fn c_strtod(s: &[u8]) -> (f64, usize) {
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    if at(0) == b'0' && (at(1) == b'x' || at(1) == b'X') && (at(2).is_ascii_hexdigit() || (at(2) == b'.' && at(3).is_ascii_hexdigit())) {
        return hex_strtod(s);
    }
    let mut i = 0;
    let mut digits = 0;
    while at(i).is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if at(i) == b'.' {
        i += 1;
        while at(i).is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return (0.0, 0);
    }
    let mant_end = i;
    if at(i) == b'e' || at(i) == b'E' {
        let mut j = i + 1;
        if at(j) == b'+' || at(j) == b'-' {
            j += 1;
        }
        if at(j).is_ascii_digit() {
            while at(j).is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    let mut text = String::from_utf8_lossy(&s[..mant_end]).into_owned();
    if text.starts_with('.') {
        text.insert(0, '0');
    }
    if text.ends_with('.') {
        text.push('0');
    }
    text.push_str(&String::from_utf8_lossy(&s[mant_end..i]));
    (text.parse::<f64>().unwrap_or(0.0), i)
}

/// Hexadecimal `strtod` (`0x1.8p3`).
fn hex_strtod(s: &[u8]) -> (f64, usize) {
    let at = |i: usize| s.get(i).copied().unwrap_or(0);
    let mut i = 2;
    let mut mant: u128 = 0;
    let mut scale: i64 = 0;
    let mut sticky = false;
    let mut seen_dot = false;
    loop {
        let c = at(i);
        if c == b'.' && !seen_dot {
            seen_dot = true;
            i += 1;
            continue;
        }
        let Some(d) = (c as char).to_digit(16) else { break };
        if mant >> 120 == 0 {
            mant = (mant << 4) | u128::from(d);
            if seen_dot {
                scale -= 4;
            }
        } else {
            sticky |= d != 0;
            if !seen_dot {
                scale += 4;
            }
        }
        i += 1;
    }
    if (at(i) == b'p' || at(i) == b'P') && {
        let j = if at(i + 1) == b'+' || at(i + 1) == b'-' { i + 2 } else { i + 1 };
        at(j).is_ascii_digit()
    } {
        let neg = at(i + 1) == b'-';
        let mut j = if at(i + 1) == b'+' || at(i + 1) == b'-' { i + 2 } else { i + 1 };
        let mut e: i64 = 0;
        while at(j).is_ascii_digit() {
            e = (e * 10 + i64::from(at(j) - b'0')).min(1 << 20);
            j += 1;
        }
        scale += if neg { -e } else { e };
        i = j;
    }
    if sticky {
        mant |= 1;
    }
    let v = mant as f64 * 2f64.powi(scale.clamp(-2000, 2000) as i32);
    (v, i)
}

fn builtin(name: &[u8]) -> Option<(Func, usize)> {
    BUILTINS.iter().find(|(n, _, _)| n.as_bytes() == name).map(|&(_, f, a)| (f, a))
}

impl State<'_> {
    fn at(&self, i: usize) -> u8 {
        self.src.get(i).copied().unwrap_or(0)
    }

    /// `next_token`.
    fn next_token(&mut self) {
        self.tok = Tok::Null;
        loop {
            let c = self.at(self.next);
            if c == 0 {
                self.tok = Tok::End;
                return;
            }
            if c.is_ascii_digit() || c == b'.' {
                let (v, used) = c_strtod(&self.src[self.next.min(self.src.len())..]);
                self.next += used;
                self.tok = Tok::Number(v);
            } else if c.is_ascii_alphabetic() {
                let start = self.next;
                while self.at(self.next).is_ascii_alphanumeric() || self.at(self.next) == b'_' {
                    self.next += 1;
                }
                let name = &self.src[start..self.next];
                self.tok = if let Some(i) = self.vars.iter().position(|v| v.as_bytes() == name) {
                    Tok::Variable(i)
                } else if let Some((f, a)) = builtin(name) {
                    Tok::Function(f, a)
                } else {
                    Tok::Error
                };
            } else {
                self.next += 1;
                let d = self.at(self.next);
                self.tok = match c {
                    b'+' => Tok::Infix(Func::Add),
                    b'-' => Tok::Infix(Func::Sub),
                    b'~' => Tok::Infix(Func::Inverse),
                    b'*' => Tok::Infix(Func::Mul),
                    b'/' => Tok::Infix(Func::Div),
                    b'^' => Tok::Infix(Func::Pow),
                    b'%' => Tok::Infix(Func::Fmod),
                    b'!' if d == b'=' => {
                        self.next += 1;
                        Tok::Infix(Func::Ne)
                    }
                    b'!' => Tok::Infix(Func::Not),
                    b'=' => {
                        // The second character is consumed even when it is not `=`.
                        self.next += 1;
                        if d == b'=' { Tok::Infix(Func::Eq) } else { Tok::Error }
                    }
                    b'<' if d == b'=' => {
                        self.next += 1;
                        Tok::Infix(Func::Le)
                    }
                    b'<' => Tok::Infix(Func::Lt),
                    b'>' if d == b'=' => {
                        self.next += 1;
                        Tok::Infix(Func::Ge)
                    }
                    b'>' => Tok::Infix(Func::Gt),
                    b'&' => {
                        self.next += 1;
                        if d == b'&' { Tok::Infix(Func::And) } else { Tok::Error }
                    }
                    b'|' => {
                        self.next += 1;
                        if d == b'|' { Tok::Infix(Func::Or) } else { Tok::Error }
                    }
                    b'(' => Tok::Open,
                    b')' => Tok::Close,
                    b',' => Tok::Sep,
                    b' ' | b'\t' | b'\n' | b'\r' => Tok::Null,
                    _ => Tok::Error,
                };
            }
            if self.tok != Tok::Null {
                return;
            }
        }
    }

    fn infix(&self) -> Option<Func> {
        if let Tok::Infix(f) = self.tok { Some(f) } else { None }
    }

    fn base(&mut self) -> Node {
        match self.tok {
            Tok::Number(v) => {
                self.next_token();
                Node::Const(v)
            }
            Tok::Variable(i) => {
                self.next_token();
                Node::Var(i)
            }
            Tok::Function(f, 0) => {
                self.next_token();
                if self.tok == Tok::Open {
                    self.next_token();
                    if self.tok != Tok::Close {
                        self.tok = Tok::Error;
                    } else {
                        self.next_token();
                    }
                }
                Node::Call(f, Vec::new())
            }
            Tok::Function(f, 1) => {
                self.next_token();
                let p = self.power();
                Node::Call(f, vec![p])
            }
            Tok::Function(f, arity) => {
                self.next_token();
                let mut params = Vec::with_capacity(arity);
                if self.tok != Tok::Open {
                    self.tok = Tok::Error;
                } else {
                    let mut i = 0;
                    while i < arity {
                        self.next_token();
                        params.push(self.expr());
                        if self.tok != Tok::Sep {
                            break;
                        }
                        i += 1;
                    }
                    if self.tok != Tok::Close || i + 1 != arity {
                        self.tok = Tok::Error;
                    } else {
                        self.next_token();
                    }
                }
                // Only reachable on an error, which makes the compilation fail.
                params.resize(arity, Node::Const(f64::NAN));
                Node::Call(f, params)
            }
            Tok::Open => {
                self.next_token();
                let r = self.list();
                if self.tok != Tok::Close {
                    self.tok = Tok::Error;
                } else {
                    self.next_token();
                }
                r
            }
            _ => {
                self.tok = Tok::Error;
                Node::Const(f64::NAN)
            }
        }
    }

    fn power(&mut self) -> Node {
        let mut sign = 1;
        let mut neg = false;
        while let Some(f) = self.infix().filter(|f| matches!(f, Func::Add | Func::Sub | Func::Inverse)) {
            if f != Func::Add {
                sign = -sign;
            }
            if f == Func::Sub {
                neg = true;
            }
            self.next_token();
        }
        let mut logical = 0;
        while let Some(f) = self.infix().filter(|f| matches!(f, Func::Add | Func::Sub | Func::Not | Func::Inverse)) {
            if f == Func::Not {
                logical = if logical == 0 { -1 } else { -logical };
            }
            self.next_token();
        }
        let b = self.base();
        let f = match (sign == 1, logical) {
            (true, 0) => return b,
            (true, -1) => Func::Not,
            (true, _) => Func::NotNot,
            (false, 0) if neg => Func::Neg,
            (false, 0) => Func::Inverse,
            (false, -1) => Func::NegNot,
            (false, _) => Func::NegNotNot,
        };
        Node::Call(f, vec![b])
    }

    fn factor(&mut self) -> Node {
        let mut ret = self.power();
        while self.infix() == Some(Func::Pow) {
            self.next_token();
            let r = self.power();
            ret = Node::Call(Func::Pow, vec![ret, r]);
        }
        ret
    }

    fn term(&mut self) -> Node {
        let mut ret = self.factor();
        while let Some(f) = self.infix().filter(|f| matches!(f, Func::Mul | Func::Div | Func::Fmod)) {
            self.next_token();
            let r = self.factor();
            ret = Node::Call(f, vec![ret, r]);
        }
        ret
    }

    fn sum_expr(&mut self) -> Node {
        let mut ret = self.term();
        while let Some(f) = self.infix().filter(|f| matches!(f, Func::Add | Func::Sub | Func::Inverse)) {
            self.next_token();
            let r = self.term();
            ret = Node::Call(f, vec![ret, r]);
        }
        ret
    }

    fn test_expr(&mut self) -> Node {
        let mut ret = self.sum_expr();
        while let Some(f) = self.infix().filter(|f| matches!(f, Func::Gt | Func::Ge | Func::Lt | Func::Le | Func::Eq | Func::Ne)) {
            self.next_token();
            let r = self.sum_expr();
            ret = Node::Call(f, vec![ret, r]);
        }
        ret
    }

    fn expr(&mut self) -> Node {
        let mut ret = self.test_expr();
        while let Some(f) = self.infix().filter(|f| matches!(f, Func::And | Func::Or)) {
            self.next_token();
            let r = self.test_expr();
            ret = Node::Call(f, vec![ret, r]);
        }
        ret
    }

    fn list(&mut self) -> Node {
        let mut ret = self.expr();
        while self.tok == Tok::Sep {
            self.next_token();
            let r = self.expr();
            ret = Node::Call(Func::Comma, vec![ret, r]);
        }
        ret
    }
}

/// `te_compile`: parse `expression` with the variables `vars` (looked up before the
/// built-ins). On failure returns the error position the engine reports (`at character %d`).
pub fn compile(expression: &str, vars: &[&str]) -> Result<Node, usize> {
    let mut s = State { src: expression.as_bytes(), next: 0, tok: Tok::Null, vars };
    s.next_token();
    let mut root = s.list();
    if s.tok != Tok::End {
        return Err(s.next.max(1));
    }
    optimize(&mut root);
    Ok(root)
}

/// `optimize`: fold every call whose arguments are all constants (all functions are pure).
fn optimize(n: &mut Node) {
    if let Node::Call(_, args) = n {
        let mut known = true;
        for a in args.iter_mut() {
            optimize(a);
            known &= matches!(a, Node::Const(_));
        }
        if known {
            *n = Node::Const(n.eval(&[]));
        }
    }
}

/// `(unsigned int) d` as GCC compiles it on x86-64 (`cvttsd2si` to 64 bits, low half kept).
fn c_uint(d: f64) -> u64 {
    const TWO63: f64 = 9_223_372_036_854_775_808.0;
    let v = if d.is_nan() || !(-TWO63..TWO63).contains(&d) { i64::MIN } else { d as i64 };
    u64::from(v as u32)
}

const UINT_MAX: f64 = 4_294_967_295.0;

fn fac(a: f64) -> f64 {
    if a < 0.0 {
        return f64::NAN;
    }
    if a > UINT_MAX {
        return f64::INFINITY;
    }
    let ua = c_uint(a);
    let mut result: u64 = 1;
    let mut i: u64 = 1;
    while i <= ua {
        if i > u64::MAX / result {
            return f64::INFINITY;
        }
        result *= i;
        i += 1;
    }
    result as f64
}

fn ncr(n: f64, r: f64) -> f64 {
    if n < 0.0 || r < 0.0 || n < r {
        return f64::NAN;
    }
    if n > UINT_MAX || r > UINT_MAX {
        return f64::INFINITY;
    }
    let un = c_uint(n);
    let mut ur = c_uint(r);
    let mut result: u64 = 1;
    if ur > un / 2 {
        ur = un - ur;
    }
    let mut i: u64 = 1;
    while i <= ur {
        if result > u64::MAX / (un - ur + i) {
            return f64::INFINITY;
        }
        result *= un - ur + i;
        result /= i;
        i += 1;
    }
    result as f64
}

/// the engine's `MTF(x, m)` in double precision.
fn mtf(x: f64, m: f64) -> f64 {
    ((m - 1.0) * x) / (((2.0 * m - 1.0) * x) - m)
}

fn truth(b: bool) -> f64 {
    if b { 1.0 } else { 0.0 }
}

impl Node {
    /// `te_eval` with the variable values `x`.
    pub fn eval(&self, x: &[f64]) -> f64 {
        match self {
            Node::Const(v) => *v,
            Node::Var(i) => x.get(*i).copied().unwrap_or(f64::NAN),
            Node::Call(f, a) => {
                let m = |k: usize| a.get(k).map_or(f64::NAN, |n| n.eval(x));
                match f {
                    Func::Abs => m(0).abs(),
                    Func::Acos => m(0).acos(),
                    Func::Acosh => libm64::acosh(m(0)),
                    Func::Asin => m(0).asin(),
                    Func::Asinh => libm64::asinh(m(0)),
                    Func::Atan => m(0).atan(),
                    Func::Atan2 => m(0).atan2(m(1)),
                    Func::Atanh2 => libm64::atanh(m(0)),
                    Func::Ceil => m(0).ceil(),
                    Func::Cos => m(0).cos(),
                    Func::Cosh => m(0).cosh(),
                    Func::E => std::f64::consts::E,
                    Func::Exp => m(0).exp(),
                    Func::Fac => fac(m(0)),
                    Func::Floor => m(0).floor(),
                    Func::Iif => {
                        let (c, t, e) = (m(0), m(1), m(2));
                        if c > 0.0 { t } else { e }
                    }
                    Func::Ln => m(0).ln(),
                    Func::Log10 => m(0).log10(),
                    Func::Log2 => m(0).log2(),
                    Func::Max => {
                        let (p, q) = (m(0), m(1));
                        if p > q { p } else { q }
                    }
                    Func::Min => {
                        let (p, q) = (m(0), m(1));
                        if p < q { p } else { q }
                    }
                    Func::Mtf => mtf(m(1), m(0)),
                    Func::Ncr => ncr(m(0), m(1)),
                    Func::Npr => {
                        let r = m(1);
                        ncr(m(0), r) * fac(r)
                    }
                    Func::Pi => std::f64::consts::PI,
                    Func::Pow => m(0).powf(m(1)),
                    Func::Sign => {
                        let v = m(0);
                        if v > 0.0 {
                            1.0
                        } else if v < 0.0 {
                            -1.0
                        } else {
                            0.0
                        }
                    }
                    Func::Sin => m(0).sin(),
                    Func::Sinh => m(0).sinh(),
                    Func::Sqrt => m(0).sqrt(),
                    Func::Tan => m(0).tan(),
                    Func::Tanh => m(0).tanh(),
                    Func::Trunc => m(0).trunc(),
                    Func::Add => m(0) + m(1),
                    Func::Sub => m(0) - m(1),
                    Func::Mul => m(0) * m(1),
                    Func::Div => {
                        let (p, q) = (m(0), m(1));
                        if q == 0.0 { 1.0 } else { p / q }
                    }
                    Func::Fmod => m(0) % m(1),
                    Func::Inverse => 1.0 - m(0),
                    Func::Neg => -m(0),
                    Func::Comma => m(1),
                    Func::Gt => truth(m(0) > m(1)),
                    Func::Ge => truth(m(0) >= m(1)),
                    Func::Lt => truth(m(0) < m(1)),
                    Func::Le => truth(m(0) <= m(1)),
                    Func::Eq => truth(m(0) == m(1)),
                    Func::Ne => truth(m(0) != m(1)),
                    Func::And => {
                        let (p, q) = (m(0), m(1));
                        truth(p != 0.0 && q != 0.0)
                    }
                    Func::Or => {
                        let (p, q) = (m(0), m(1));
                        truth(p != 0.0 || q != 0.0)
                    }
                    Func::Not => truth(m(0) == 0.0),
                    Func::NotNot => truth(m(0) != 0.0),
                    Func::NegNot => -truth(m(0) == 0.0) + 0.0,
                    Func::NegNotNot => -truth(m(0) != 0.0) + 0.0,
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn ev(s: &str) -> f64 {
        compile(s, &["x", "y"]).unwrap().eval(&[0.25, 2.0])
    }

    #[test]
    fn arithmetic_and_precedence() {
        assert_eq!(ev("1+2*3"), 7.0);
        assert_eq!(ev("(1+2)*3"), 9.0);
        assert_eq!(ev("2^3^2"), 64.0);
        assert_eq!(ev("-2^2"), 4.0);
        assert_eq!(ev("7%4"), 3.0);
        assert_eq!(ev("x*4+y"), 3.0);
        assert_eq!(ev("1,2,3"), 3.0);
        assert_eq!(ev("1/0"), 1.0);
        assert_eq!(ev("0/0"), 1.0);
    }

    #[test]
    fn prefix_operators_follow_plan() {
        assert_eq!(ev("~x"), 0.75);
        assert_eq!(ev("-x"), -0.25);
        assert_eq!(ev("-~x"), 0.25);
        assert_eq!(ev("~-x"), 0.25);
        assert_eq!(ev("~~x"), 0.25);
        assert_eq!(ev("-+x"), -0.25);
        assert_eq!(ev("!x"), 0.0);
        assert_eq!(ev("!!x"), 1.0);
        assert_eq!(ev("!-x"), 0.0);
        assert_eq!(ev("-!x").to_bits(), 0.0f64.to_bits());
        assert_eq!(ev("-!0"), -1.0);
        assert_eq!(ev("--x"), 0.25);
        // binary ~ keeps 1 - left
        assert_eq!(ev("x~y"), 0.75);
    }

    #[test]
    fn comparisons_and_logic() {
        assert_eq!(ev("x<y"), 1.0);
        assert_eq!(ev("x>=y"), 0.0);
        assert_eq!(ev("x==0.25"), 1.0);
        assert_eq!(ev("x!=0.25"), 0.0);
        assert_eq!(ev("x&&0"), 0.0);
        assert_eq!(ev("x||0"), 1.0);
        assert_eq!(ev("1+1==2"), 1.0);
    }

    #[test]
    fn functions() {
        assert_eq!(ev("iif(x>0.2,1,2)"), 1.0);
        assert_eq!(ev("iif(-1,1,2)"), 2.0);
        assert_eq!(ev("max(x,y)"), 2.0);
        assert_eq!(ev("min(x,y)"), 0.25);
        assert_eq!(ev("log(100)"), 2.0);
        assert!((ev("ln(e)") - 1.0).abs() < 1e-15);
        assert_eq!(ev("log2(8)"), 3.0);
        assert_eq!(ev("fac(5)"), 120.0);
        assert_eq!(ev("ncr(5,2)"), 10.0);
        assert_eq!(ev("npr(5,2)"), 20.0);
        assert_eq!(ev("sign(-3)"), -1.0);
        assert_eq!(ev("trunc(-2.7)"), -2.0);
        assert_eq!(ev("sqrt 16"), 4.0);
        assert_eq!(ev("sqrt(16)^2"), 16.0);
        assert_eq!(ev("pi()"), std::f64::consts::PI);
        assert_eq!(ev("mtf(0.5,x)"), 0.25);
        assert!((ev("mtf(0.1,x)") - 0.75).abs() < 1e-15);
        assert_eq!(ev("atanh(0.5,9)"), libm64::atanh(0.5));
        assert_eq!(ev("fac(30)"), f64::INFINITY);
    }

    #[test]
    fn errors_report_plan_positions() {
        assert_eq!(compile("x*", &["x"]), Err(2));
        assert_eq!(compile("foo(x)", &["x"]), Err(3));
        assert_eq!(compile("atanh(x)", &["x"]), Err(8));
        assert_eq!(compile("x=1", &["x"]), Err(3));
        assert_eq!(compile("min(x)", &["x"]), Err(6));
        assert_eq!(compile("(x", &["x"]), Err(2));
        assert!(compile("", &[]).is_err());
        assert!(compile(".", &[]).is_err());
    }

    #[test]
    fn numbers_parse_like_strtod() {
        assert_eq!(c_strtod(b"1.5e3x"), (1500.0, 5));
        assert_eq!(c_strtod(b".5"), (0.5, 2));
        assert_eq!(c_strtod(b"2."), (2.0, 2));
        assert_eq!(c_strtod(b"1e"), (1.0, 1));
        assert_eq!(c_strtod(b"1e+"), (1.0, 1));
        assert_eq!(c_strtod(b"."), (0.0, 0));
        assert_eq!(c_strtod(b"0x1.8p1"), (3.0, 7));
        assert_eq!(c_strtod(b"0x"), (0.0, 1));
        assert_eq!(c_strtod(b"0.1"), (0.1, 3));
    }

    #[test]
    fn constants_fold() {
        assert_eq!(compile("2*3+x", &["x"]).unwrap(), Node::Call(Func::Add, vec![Node::Const(6.0), Node::Var(0)]));
    }
}
