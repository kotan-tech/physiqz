//! Formulas as trees: read, evaluate, check the units, solve for one variable, print.

use crate::core::error::{err, Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(f64),
    Var(String),
    Neg(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Pow(Box<Expr>, Box<Expr>),
    Call(&'static str, Box<Expr>),
}
use Expr::*;

const FUNCTIONS: [&str; 14] =
    ["sqrt", "sin", "cos", "tan", "asin", "acos", "atan", "exp", "ln", "log10", "abs", "tanh", "atanh", "pow10"];

/// Exponents of the SI base units. Roots make them fractions.
pub type Dims = [f64; 7];
pub const PURE: Dims = [0.0; 7];

pub fn same(a: &Dims, b: &Dims) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-9)
}

fn bx(e: Expr) -> Box<Expr> {
    Box::new(e)
}

// Constructors that keep solved formulas tidy.
fn add(a: Expr, b: Expr) -> Expr {
    match (a, b) {
        (Num(0.0), b) => b,
        (a, Num(0.0)) => a,
        (a, Neg(b)) => Sub(bx(a), b),
        (Neg(a), b) => Sub(bx(b), a),
        (a, b) => Add(bx(a), bx(b)),
    }
}

fn sub(a: Expr, b: Expr) -> Expr {
    match (a, b) {
        (a, Num(0.0)) => a,
        (Num(0.0), b) => neg(b),
        (a, Neg(b)) => Add(bx(a), b),
        (a, b) => Sub(bx(a), bx(b)),
    }
}

fn neg(a: Expr) -> Expr {
    match a {
        Num(x) => Num(-x),
        Neg(a) => *a,
        Sub(a, b) => sub(*b, *a),
        Add(a, b) if matches!(*a, Neg(_)) => sub(neg(*a), *b),
        a => Neg(bx(a)),
    }
}

/// The number in front, and the rest. Only fractions that are exact as decimals count as numbers.
fn split(e: Expr) -> (f64, Expr) {
    let exact = |x: f64| (x * 1024.0).fract() == 0.0;
    match e {
        Num(x) => (x, Num(1.0)),
        Neg(a) => {
            let (x, a) = split(*a);
            (-x, a)
        }
        Mul(a, b) => {
            let (x, a) = split(*a);
            (x, if a == Num(1.0) { *b } else { Mul(bx(a), b) })
        }
        Div(a, b) => match (split(*a), *b) {
            ((x, a), Num(y)) if exact(x / y) && y != 0.0 => (x / y, a),
            ((x, a), b) => (x, Div(bx(a), bx(b))),
        },
        e => (1.0, e),
    }
}

fn mul(a: Expr, b: Expr) -> Expr {
    let ((x, a), (y, b)) = (split(a), split(b));
    let rest = product(a, b);
    match x * y {
        0.0 => Num(0.0),
        1.0 => rest,
        -1.0 => neg(rest),
        n if rest == Num(1.0) => Num(n),
        n if n < 0.0 => neg(front(-n, rest)),
        n => front(n, rest),
    }
}

/// `n*(a/b)` as `(n*a)/b`.
fn front(n: f64, e: Expr) -> Expr {
    match e {
        Div(a, b) => Div(bx(if *a == Num(1.0) { Num(n) } else { front(n, *a) }), b),
        Mul(a, b) if matches!(*a, Mul(..)) => Mul(bx(front(n, *a)), b),
        Mul(a, b) => Mul(bx(Mul(bx(Num(n)), a)), b),
        e => Mul(bx(Num(n)), bx(e)),
    }
}

fn product(a: Expr, b: Expr) -> Expr {
    match (a, b) {
        (Num(1.0), b) => b,
        (a, Num(1.0)) => a,
        (Num(0.0), _) | (_, Num(0.0)) => Num(0.0),
        (Num(x), Num(y)) => Num(x * y),
        (Div(a, b), Div(c, d)) => div(mul(*a, *c), mul(*b, *d)),
        (Div(a, b), c) => div(mul(*a, c), *b),
        (a, Div(c, d)) => div(mul(a, *c), *d),
        (a, Num(y)) => Mul(bx(Num(y)), bx(a)),
        (a, b) => Mul(bx(a), bx(b)),
    }
}

fn div(a: Expr, b: Expr) -> Expr {
    // Over 1/2 is times 2; signs go to the front.
    let b = match split(b.clone()) {
        (y, rest) if y < 0.0 => return div(neg(a), mul(Num(-y), rest)),
        (y, rest) if y.abs() < 1.0 && y != 0.0 && (1.0 / y).fract() == 0.0 => return div(mul(Num(1.0 / y), a), rest),
        _ => b,
    };
    match (a, b) {
        (a, Num(1.0)) => a,
        (Num(x), Num(y)) if (x / y).fract() == 0.0 => Num(x / y),
        (a, Div(c, d)) => div(mul(a, *d), *c),
        (Div(a, b), c) => div(*a, mul(*b, c)),
        (a, b) if a == b => Num(1.0),
        (Mul(a, b), c) if *a == c => *b,
        (Mul(a, b), c) if *b == c => *a,
        (Num(x), Mul(a, b)) if matches!(*a, Num(y) if (x / y).fract() == 0.0 && x / y != 0.0) => {
            let Num(y) = *a else { unreachable!() };
            div(Num(x / y), *b)
        }
        (a, b) => Div(bx(a), bx(b)),
    }
}

fn root(a: Expr, n: f64) -> Expr {
    if n == 2.0 {
        match a {
            Pow(x, e) if *e == Num(4.0) => Pow(x, bx(Num(2.0))),
            a => Call("sqrt", bx(a)),
        }
    } else {
        let e = 1.0 / n;
        Pow(bx(a), bx(if e.fract() == 0.0 { Num(e) } else { Div(bx(Num(1.0)), bx(Num(n))) }))
    }
}

impl Expr {
    pub fn parse(text: &str) -> Result<Expr> {
        let c: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
        let mut p = Parser { c, at: 0, deep: 0 };
        let e = p.sum()?;
        if p.at != p.c.len() {
            return err(format!("cannot read the formula '{}' from '{}'", text.trim(), p.c[p.at]));
        }
        Ok(e)
    }

    /// Both sides of `left = right`.
    pub fn equation(text: &str) -> Result<(Expr, Expr)> {
        match text.split_once('=') {
            Some((l, r)) if !r.contains('=') => Ok((Expr::parse(l)?, Expr::parse(r)?)),
            _ => err(format!("'{}' is not an equation; write it like 'F = m*a'", text.trim())),
        }
    }

    pub fn eval(&self, get: &dyn Fn(&str) -> f64) -> f64 {
        match self {
            Num(x) => *x,
            Var(v) => get(v),
            Neg(a) => -a.eval(get),
            Add(a, b) => a.eval(get) + b.eval(get),
            Sub(a, b) => a.eval(get) - b.eval(get),
            Mul(a, b) => a.eval(get) * b.eval(get),
            Div(a, b) => a.eval(get) / b.eval(get),
            Pow(a, b) => {
                let (a, b) = (a.eval(get), b.eval(get));
                // An odd root of a negative number is real.
                let n = 1.0 / b;
                if a < 0.0 && b.fract() != 0.0 && (n - n.round()).abs() < 1e-9 && n.round() % 2.0 != 0.0 {
                    -(-a).powf(b)
                } else {
                    a.powf(b)
                }
            }
            Call(f, inner) => {
                let a = inner.eval(get);
                match *f {
                    // Rounding may leave the smallest bit below zero, or above one.
                    "sqrt" if a < 0.0 && -a < 1e-12 * inner.size(get) => 0.0,
                    "asin" | "acos" if a.abs() > 1.0 && a.abs() < 1.0 + 1e-12 => if *f == "asin" { a.signum().asin() } else { a.signum().acos() },
                    "sqrt" => a.sqrt(),
                    "sin" => a.sin(),
                    "cos" => a.cos(),
                    "tan" => a.tan(),
                    "asin" => a.asin(),
                    "acos" => a.acos(),
                    "atan" => a.atan(),
                    "exp" => a.exp(),
                    "ln" => a.ln(),
                    "log10" => a.log10(),
                    "abs" => a.abs(),
                    "tanh" => a.tanh(),
                    "atanh" => a.atanh(),
                    _ => 10f64.powf(a),
                }
            }
        }
    }

    /// The value and a bound of its rounding error, when the variables have the given ones.
    pub fn bounded(&self, get: &dyn Fn(&str) -> (f64, f64)) -> (f64, f64) {
        const EPS: f64 = f64::EPSILON;
        // The same formula with plain numbers in place of its parts.
        let apply = |parts: &[f64]| -> f64 {
            let p = |i: usize| bx(Num(parts[i]));
            let e = match self {
                Pow(..) => Pow(p(0), p(1)),
                Call(f, _) => Call(f, p(0)),
                _ => unreachable!("only for powers and functions"),
            };
            e.eval(&|_| f64::NAN)
        };
        match self {
            Num(x) => (*x, 0.0),
            Var(v) => get(v),
            Neg(a) => {
                let (x, e) = a.bounded(get);
                (-x, e)
            }
            Add(a, b) | Sub(a, b) => {
                let ((x, e), (y, d)) = (a.bounded(get), b.bounded(get));
                let r = if matches!(self, Add(..)) { x + y } else { x - y };
                (r, e + d + EPS * r.abs())
            }
            Mul(a, b) => {
                let ((x, e), (y, d)) = (a.bounded(get), b.bounded(get));
                (x * y, x.abs() * d + y.abs() * e + e * d + EPS * (x * y).abs())
            }
            Div(a, b) => {
                let ((x, e), (y, d)) = (a.bounded(get), b.bounded(get));
                let r = x / y;
                let least = y.abs() - d;
                (r, if least > 0.0 { (e + r.abs() * d) / least + EPS * r.abs() } else { f64::INFINITY })
            }
            Pow(a, b) => {
                let ((x, e), (y, d)) = (a.bounded(get), b.bounded(get));
                let r = apply(&[x, y]);
                let around = [[x - e, y], [x + e, y], [x, y - d], [x, y + d]].iter().map(|p| (apply(p) - r).abs()).filter(|x| x.is_finite()).fold(0.0, f64::max);
                (r, 2.0 * around + 2.0 * EPS * r.abs())
            }
            Call(_, a) => {
                let (x, e) = a.bounded(get);
                let r = apply(&[x]);
                let around = [x - e, x + e].iter().map(|p| (apply(&[*p]) - r).abs()).filter(|x| x.is_finite()).fold(0.0, f64::max);
                // At the ends of arcus and root, and at the extremes of sine and cosine.
                let more = match self {
                    Call("asin" | "acos", _) => (2.0 * e).sqrt().min(around.max(e) * 1e3),
                    Call("sin" | "cos", _) => e,
                    Call("sqrt", _) if x <= e => e.sqrt(),
                    _ => 0.0,
                };
                (r, around + more + 2.0 * EPS * r.abs())
            }
        }
    }

    /// Size of the largest term of a sum: what is far below it is rounding.
    pub fn size(&self, get: &dyn Fn(&str) -> f64) -> f64 {
        match self {
            Add(a, b) | Sub(a, b) => a.size(get).max(b.size(get)),
            Neg(a) => a.size(get),
            Mul(a, b) => a.size(get) * b.size(get),
            Div(a, b) => a.size(get) / b.eval(get).abs(),
            e => e.eval(get).abs(),
        }
    }

    pub fn count(&self, v: &str) -> usize {
        match self {
            Num(_) => 0,
            Var(x) => usize::from(x == v),
            Neg(a) | Call(_, a) => a.count(v),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => a.count(v) + b.count(v),
        }
    }

    pub fn variables(&self, out: &mut Vec<String>) {
        match self {
            Num(_) => {}
            Var(x) => {
                if x != "pi" && !out.contains(x) {
                    out.push(x.clone());
                }
            }
            Neg(a) | Call(_, a) => a.variables(out),
            Add(a, b) | Sub(a, b) | Mul(a, b) | Div(a, b) | Pow(a, b) => {
                a.variables(out);
                b.variables(out);
            }
        }
    }

    /// Dimensions of the value; `None` if a variable has none known yet.
    pub fn dims(&self, get: &dyn Fn(&str) -> Option<Dims>) -> Result<Option<Dims>> {
        let both = |a: &Expr, b: &Expr, f: fn(f64, f64) -> f64| -> Result<Option<Dims>> {
            Ok(match (a.dims(get)?, b.dims(get)?) {
                (Some(a), Some(b)) => Some(std::array::from_fn(|i| f(a[i], b[i]))),
                _ => None,
            })
        };
        Ok(match self {
            Num(_) => Some(PURE),
            Var(v) if v == "pi" => Some(PURE),
            Var(v) => get(v),
            Neg(a) => a.dims(get)?,
            Add(a, b) | Sub(a, b) => match (a.dims(get)?, b.dims(get)?) {
                // Zero has every dimension.
                (d, _) if **b == Num(0.0) => d,
                (_, d) if **a == Num(0.0) => d,
                (Some(x), Some(y)) if !same(&x, &y) => {
                    return err(format!("the units of {} and {} differ", a.text(), b.text()));
                }
                (x, y) => x.or(y),
            },
            Mul(a, b) => both(a, b, |a, b| a + b)?,
            Div(a, b) => both(a, b, |a, b| a - b)?,
            Pow(a, b) => match (a.dims(get)?, b.dims(get)?) {
                (_, Some(e)) if !same(&e, &PURE) => return err(format!("the exponent {} has a unit", b.text())),
                (Some(d), _) if same(&d, &PURE) => Some(PURE),
                (Some(d), _) => {
                    let mut names = Vec::new();
                    b.variables(&mut names);
                    if !names.is_empty() {
                        return err(format!("{} has a unit but a variable exponent", a.text()));
                    }
                    let e = b.eval(&|_| f64::NAN);
                    Some(d.map(|x| x * e))
                }
                _ => None,
            },
            Call("sqrt", a) => a.dims(get)?.map(|d| d.map(|x| x / 2.0)),
            Call("abs", a) => a.dims(get)?,
            Call(f, a) => match a.dims(get)? {
                Some(d) if !same(&d, &PURE) => return err(format!("{f} of {}, which has a unit", a.text())),
                _ => Some(PURE),
            },
        })
    }

    pub fn replace(&self, put: &dyn Fn(&str) -> Option<Expr>) -> Expr {
        let r = |a: &Expr| bx(a.replace(put));
        match self {
            Num(x) => Num(*x),
            Var(v) => put(v).unwrap_or_else(|| self.clone()),
            Neg(a) => Neg(r(a)),
            Call(f, a) => Call(f, r(a)),
            Add(a, b) => Add(r(a), r(b)),
            Sub(a, b) => Sub(r(a), r(b)),
            Mul(a, b) => Mul(r(a), r(b)),
            Div(a, b) => Div(r(a), r(b)),
            Pow(a, b) => Pow(r(a), r(b)),
        }
    }

    fn rank(&self) -> u8 {
        match self {
            Add(..) | Sub(..) => 1,
            Neg(_) => 2,
            Mul(a, _) | Div(a, _) if a.rank() == 2 => 2,
            Mul(..) | Div(..) => 3,
            Pow(..) => 4,
            Num(x) if *x < 0.0 => 2,
            _ => 5,
        }
    }

    /// The formula as it is typed.
    pub fn text(&self) -> String {
        let wrap = |e: &Expr, least: u8| {
            if e.rank() < least { format!("({})", e.text()) } else { e.text() }
        };
        match self {
            Num(x) => number(*x),
            Var(v) => v.clone(),
            Neg(a) => format!("-{}", wrap(a, 3)),
            Add(a, b) => format!("{} + {}", a.text(), wrap(b, 2)),
            Sub(a, b) => format!("{} - {}", a.text(), wrap(b, 3)),
            Mul(a, b) => format!("{}*{}", wrap(a, 2), wrap(b, if matches!(**b, Div(..)) { 4 } else { 3 })),
            Div(a, b) => match &**a {
                Neg(a) => format!("-{}/{}", wrap(a, 3), wrap(b, 4)),
                _ => format!("{}/{}", wrap(a, 2), wrap(b, 4)),
            },
            Pow(a, b) => format!("{}^{}", wrap(a, 5), wrap(b, 5)),
            Call(f, a) => format!("{f}({})", a.text()),
        }
    }

    /// LaTeX, with `name` giving the symbol of a variable.
    pub fn latex(&self, name: &dyn Fn(&str) -> String) -> String {
        let wrap = |e: &Expr, least: u8| {
            let t = e.latex(name);
            if e.rank() < least { format!("\\left({t}\\right)") } else { t }
        };
        match self {
            Num(x) => match number(*x).split_once('e') {
                Some((m, p)) => format!("{m} \\times 10^{{{p}}}"),
                None => number(*x),
            },
            Var(v) if v == "pi" => "\\pi".into(),
            Var(v) => name(v),
            Neg(a) => format!("-{}", wrap(a, 3)),
            Add(a, b) => format!("{} + {}", a.latex(name), wrap(b, 2)),
            Sub(a, b) => format!("{} - {}", a.latex(name), wrap(b, 3)),
            Mul(a, b) => {
                let dot = if starts_with_number(b) { " \\cdot " } else { "\\, " };
                format!("{}{dot}{}", wrap(a, 2), wrap(b, 3))
            }
            Div(a, b) => format!("\\frac{{{}}}{{{}}}", a.latex(name), b.latex(name)),
            Pow(a, b) => match &**a {
                // sin² x
                Call(f, x) if matches!(*f, "sin" | "cos" | "tan") => {
                    format!("\\{f}^{{{}}}\\left({}\\right)", b.latex(name), x.latex(name))
                }
                _ => format!("{}^{{{}}}", wrap(a, 5), b.latex(name)),
            },
            Call("sqrt", a) => format!("\\sqrt{{{}}}", a.latex(name)),
            Call("abs", a) => format!("\\left|{}\\right|", a.latex(name)),
            Call("pow10", a) => format!("10^{{{}}}", a.latex(name)),
            Call("log10", a) => format!("\\log_{{10}}\\left({}\\right)", a.latex(name)),
            Call(f, a) => {
                let f = match *f {
                    "asin" => "arcsin",
                    "acos" => "arccos",
                    "atan" => "arctan",
                    "atanh" => "operatorname{artanh}",
                    f => f,
                };
                format!("\\{f}\\left({}\\right)", a.latex(name))
            }
        }
    }

    /// A tree of lists for programs that lay out formulas: `["/", a, b]`, `["var", "v0"]`, `["num", "2"]`.
    pub fn tree(&self) -> serde_json::Value {
        use serde_json::json;
        match self {
            Num(x) => json!(["num", number(*x)]),
            Var(v) => json!(["var", v]),
            Neg(a) => json!(["neg", a.tree()]),
            Add(a, b) => json!(["+", a.tree(), b.tree()]),
            Sub(a, b) => json!(["-", a.tree(), b.tree()]),
            Mul(a, b) => json!(["*", a.tree(), b.tree()]),
            Div(a, b) => json!(["/", a.tree(), b.tree()]),
            Pow(a, b) => json!(["^", a.tree(), b.tree()]),
            Call(f, a) => json!([f, a.tree()]),
        }
    }
}

fn starts_with_number(e: &Expr) -> bool {
    match e {
        Num(_) => true,
        Mul(a, _) | Pow(a, _) | Add(a, _) | Sub(a, _) => starts_with_number(a),
        // Values stand for variables in a formula with numbers.
        Var(v) => v.starts_with(|c: char| c.is_ascii_digit() || c == '-'),
        _ => false,
    }
}

/// A number with at most six digits, without needless zeros.
pub fn number(x: f64) -> String {
    digits(x, 6)
}

pub fn digits(x: f64, n: usize) -> String {
    if x == 0.0 || !x.is_finite() {
        return if x == 0.0 { "0".into() } else { x.to_string() };
    }
    let e = format!("{:.*e}", n - 1, x);
    let (m, p) = e.split_once('e').expect("an exponent");
    let p: i32 = p.parse().expect("a whole exponent");
    let trim = |t: &str| if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t.to_string() };
    if (-4..6).contains(&p) {
        trim(&format!("{:.*}", (n as i32 - 1 - p).max(0) as usize, x))
    } else {
        format!("{}e{p}", trim(m))
    }
}

/// Coefficients of 1, v and v².
type Polynomial = [Expr; 3];

fn zero() -> Polynomial {
    [Num(0.0), Num(0.0), Num(0.0)]
}

fn times(p: &Polynomial, q: &Polynomial) -> Option<Polynomial> {
    let mut out = zero();
    for (i, a) in p.iter().enumerate() {
        for (j, b) in q.iter().enumerate() {
            let term = mul(a.clone(), b.clone());
            if term != Num(0.0) {
                let slot = out.get_mut(i + j)?;
                *slot = add(std::mem::replace(slot, Num(0.0)), term);
            }
        }
    }
    Some(out)
}

fn both(p: Polynomial, q: Polynomial, f: fn(Expr, Expr) -> Expr) -> Polynomial {
    let mut q = q.into_iter();
    p.map(|x| f(x, q.next().expect("three coefficients")))
}

/// The formula as a quotient of polynomials of `v` of at most second degree, if it is one.
fn rational(e: &Expr, v: &str) -> Option<(Polynomial, Polynomial)> {
    let one = || [Num(1.0), Num(0.0), Num(0.0)];
    if e.count(v) == 0 {
        return Some(([e.clone(), Num(0.0), Num(0.0)], one()));
    }
    Some(match e {
        Var(_) => ([Num(0.0), Num(1.0), Num(0.0)], one()),
        Neg(a) => {
            let (p, q) = rational(a, v)?;
            (p.map(neg_or_zero), q)
        }
        Add(a, b) | Sub(a, b) => {
            let ((p, q), (r, s)) = (rational(a, v)?, rational(b, v)?);
            let f = if matches!(e, Add(..)) { add } else { sub };
            if q == s { (both(p, r, f), q) } else { (both(times(&p, &s)?, times(&r, &q)?, f), times(&q, &s)?) }
        }
        Mul(a, b) => {
            let ((p, q), (r, s)) = (rational(a, v)?, rational(b, v)?);
            (times(&p, &r)?, times(&q, &s)?)
        }
        Div(a, b) => {
            let ((p, q), (r, s)) = (rational(a, v)?, rational(b, v)?);
            (times(&p, &s)?, times(&q, &r)?)
        }
        Pow(a, n) if **n == Num(2.0) => {
            if **a == Var(v.into()) {
                return Some(([Num(0.0), Num(0.0), Num(1.0)], one()));
            }
            let (p, q) = rational(a, v)?;
            (times(&p, &p)?, times(&q, &q)?)
        }
        _ => return None,
    })
}

fn neg_or_zero(a: Expr) -> Expr {
    if a == Num(0.0) { a } else { neg(a) }
}

/// The formulas for a `v` that stands more than once, where that is a quadratic or linear equation.
fn quadratic(left: &Expr, right: &Expr, v: &str) -> Vec<Expr> {
    let whole = || {
        let ((p, q), (r, s)) = (rational(left, v)?, rational(right, v)?);
        Some(both(times(&r, &q)?, times(&p, &s)?, sub))
    };
    let Some(mut p) = whole() else { return Vec::new() };
    // Without a minus in front of the highest power.
    if let Some(Neg(_)) = p.iter().rev().find(|x| **x != Num(0.0)) {
        p = p.map(neg_or_zero);
    }
    let [c, b, a] = p;
    let is = |x: &Expr| *x != Num(0.0);
    match (is(&a), is(&b), is(&c)) {
        (false, true, _) => vec![div(neg_or_zero(c), b)],
        (true, true, false) => vec![div(neg(b), a), Num(0.0)],
        (true, false, _) => {
            let root = Call("sqrt", bx(div(neg_or_zero(c), a)));
            vec![root.clone(), neg(root)]
        }
        (true, true, true) => {
            let square = match b.clone() {
                Neg(b) => *b,
                b => b,
            };
            let inside = sub(Pow(bx(square), bx(Num(2.0))), mul(Num(4.0), mul(a.clone(), c)));
            let root = Call("sqrt", bx(inside));
            let under = mul(Num(2.0), a);
            vec![div(add(neg(b.clone()), root.clone()), under.clone()), div(sub(neg(b), root), under)]
        }
        _ => Vec::new(),
    }
}

/// Every formula for `v` that follows from `left = right`; none if it cannot be written down.
pub fn isolate(left: &Expr, right: &Expr, v: &str) -> Vec<Expr> {
    let (mut side, other) = match (left.count(v), right.count(v)) {
        (1, 0) => (left.clone(), right.clone()),
        (0, 1) => (right.clone(), left.clone()),
        _ => return quadratic(left, right, v),
    };
    let mut found = vec![other];
    loop {
        let all = |found: Vec<Expr>, f: &dyn Fn(Expr) -> Expr| -> Vec<Expr> { found.into_iter().map(f).collect() };
        let inside = |e: &Expr| e.count(v) == 1;
        side = match side {
            Num(_) => return Vec::new(),
            Var(_) => return found,
            Neg(a) => {
                found = all(found, &neg);
                *a
            }
            Add(a, b) => {
                let (x, rest) = if inside(&a) { (a, b) } else { (b, a) };
                found = all(found, &|r| sub(r, (*rest).clone()));
                *x
            }
            Sub(a, b) => {
                if inside(&a) {
                    found = all(found, &|r| add(r, (*b).clone()));
                    *a
                } else {
                    found = all(found, &|r| sub((*a).clone(), r));
                    *b
                }
            }
            Mul(a, b) => {
                let (x, rest) = if inside(&a) { (a, b) } else { (b, a) };
                found = all(found, &|r| div(r, (*rest).clone()));
                *x
            }
            Div(a, b) => {
                if inside(&a) {
                    found = all(found, &|r| mul(r, (*b).clone()));
                    *a
                } else {
                    found = all(found, &|r| div((*a).clone(), r));
                    *b
                }
            }
            Pow(a, b) => {
                if inside(&a) {
                    let n = b.eval(&|_| f64::NAN);
                    found = if n.is_nan() {
                        all(found, &|r| Pow(bx(r), bx(div(Num(1.0), (*b).clone()))))
                    } else {
                        let roots = all(found, &|r| root(r, n));
                        if n % 2.0 == 0.0 {
                            roots.into_iter().flat_map(|r| [r.clone(), neg(r)]).collect()
                        } else {
                            roots
                        }
                    };
                    *a
                } else {
                    found = all(found, &|r| div(Call("ln", bx(r)), Call("ln", a.clone())));
                    *b
                }
            }
            Call(f, a) => {
                let call = |g: &'static str, r: Expr| Call(g, bx(r));
                // An angle is wanted once; a time or a place inside sin comes back every period.
                let plain = matches!(*a, Var(_));
                let turns = |list: Vec<Expr>, period: f64| -> Vec<Expr> {
                    if plain {
                        return list;
                    }
                    let pi = || bx(Var("pi".into()));
                    let more = |e: &Expr, k: f64| Add(bx(e.clone()), if k * period == 1.0 { pi() } else { bx(Mul(bx(Num(k * period)), pi())) });
                    let next: Vec<Expr> = [1.0, 2.0].iter().flat_map(|k| list.iter().map(|e| more(e, *k)).collect::<Vec<_>>()).collect();
                    list.into_iter().chain(next).collect()
                };
                found = found
                    .into_iter()
                    .flat_map(|r| match f {
                        "sqrt" => vec![Pow(bx(r), bx(Num(2.0)))],
                        "sin" => turns(vec![call("asin", r.clone()), Sub(bx(Var("pi".into())), bx(call("asin", r)))], 2.0),
                        "cos" => turns(vec![call("acos", r.clone()), neg(call("acos", r))], 2.0),
                        "tan" => if plain { vec![call("atan", r.clone()), Add(bx(call("atan", r)), bx(Var("pi".into())))] } else { turns(vec![call("atan", r)], 1.0) },
                        "asin" => vec![call("sin", r)],
                        "acos" => vec![call("cos", r)],
                        "atan" => vec![call("tan", r)],
                        "exp" => vec![call("ln", r)],
                        "ln" => vec![call("exp", r)],
                        "log10" => vec![call("pow10", r)],
                        "pow10" => vec![call("log10", r)],
                        "tanh" => vec![call("atanh", r)],
                        "atanh" => vec![call("tanh", r)],
                        _ => vec![r.clone(), neg(r)],
                    })
                    .collect();
                *a
            }
        };
    }
}

struct Parser {
    c: Vec<char>,
    at: usize,
    deep: usize,
}

impl Parser {
    fn take(&mut self, ch: char) -> bool {
        let hit = self.c.get(self.at) == Some(&ch);
        self.at += usize::from(hit);
        hit
    }

    fn sum(&mut self) -> Result<Expr> {
        self.deep += 1;
        if self.deep > 60 {
            return err("too many brackets in the formula");
        }
        let mut e = self.product()?;
        loop {
            if self.take('+') {
                e = Add(bx(e), bx(self.product()?));
            } else if self.take('-') || self.take('−') {
                e = Sub(bx(e), bx(self.product()?));
            } else {
                self.deep -= 1;
                return Ok(e);
            }
        }
    }

    fn product(&mut self) -> Result<Expr> {
        let mut e = self.sign()?;
        loop {
            if self.take('*') || self.take('·') {
                e = Mul(bx(e), bx(self.sign()?));
            } else if self.take('/') {
                e = Div(bx(e), bx(self.sign()?));
            } else {
                return Ok(e);
            }
        }
    }

    fn sign(&mut self) -> Result<Expr> {
        let mut minus = false;
        while let Some('-' | '−' | '+') = self.c.get(self.at) {
            minus ^= self.c[self.at] != '+';
            self.at += 1;
        }
        let e = self.power()?;
        Ok(if minus { neg(e) } else { e })
    }

    fn power(&mut self) -> Result<Expr> {
        let base = self.atom()?;
        if !self.take('^') {
            return Ok(base);
        }
        let minus = self.take('-');
        let e = self.atom()?;
        Ok(Pow(bx(base), bx(if minus { neg(e) } else { e })))
    }

    fn atom(&mut self) -> Result<Expr> {
        let Some(&ch) = self.c.get(self.at) else { return err("the formula ends too early") };
        if self.take('(') {
            let e = self.sum()?;
            return if self.take(')') { Ok(e) } else { err("a bracket in the formula is not closed") };
        }
        let start = self.at;
        if ch.is_ascii_digit() || ch == '.' {
            while let Some(&d) = self.c.get(self.at) {
                let exponent = matches!(d, 'e' | 'E')
                    && self.c.get(self.at + 1).is_some_and(|n| n.is_ascii_digit() || (matches!(n, '+' | '-') && self.c.get(self.at + 2).is_some_and(char::is_ascii_digit)));
                if exponent {
                    self.at += 2;
                } else if d.is_ascii_digit() || d == '.' {
                    self.at += 1;
                } else {
                    break;
                }
            }
            let text: String = self.c[start..self.at].iter().collect();
            return text.parse().map(Num).map_err(|_| Error(format!("'{text}' is not a number")));
        }
        if !(ch.is_alphabetic() || ch == '_') {
            return err(format!("unexpected '{ch}' in the formula"));
        }
        while self.c.get(self.at).is_some_and(|c| c.is_alphanumeric() || *c == '_') {
            self.at += 1;
        }
        let name: String = self.c[start..self.at].iter().collect();
        if self.c.get(self.at) != Some(&'(') {
            return Ok(Var(name));
        }
        let Some(f) = FUNCTIONS.iter().find(|f| **f == name) else {
            return err(format!("unknown function '{name}'; write * between factors"));
        };
        self.at += 1;
        let e = self.sum()?;
        if self.take(')') { Ok(Call(f, bx(e))) } else { err("a bracket in the formula is not closed") }
    }
}
