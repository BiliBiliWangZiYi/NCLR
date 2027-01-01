//! A pattern as one line of arithmetic: `0.5 + 0.5 * sin(x * 3)`. x, y and z count patches; the
//! result is cut to 0..1. Read once, then worked out for every block, so it is a small tree.
use super::{edge, mix, nearest, simplex, unit};

#[derive(Clone, PartialEq, Debug)]
enum Node {
    Number(f64),
    Axis(usize),
    Two(u8, Box<[Node; 2]>),
    Call(usize, Vec<Node>),
}
/// Name, how many values it takes, what it gives.
pub const CALLS: [(&str, usize, &str); 17] = [
    ("sin", 1, "a wave from -1 to 1, one every 6.28"),
    ("cos", 1, "the same wave, a quarter later"),
    ("abs", 1, "without its sign"),
    ("floor", 1, "the whole number below"),
    ("fract", 1, "the part after the point: runs from 0 to 1 again and again"),
    ("sqrt", 1, "the square root"),
    ("min", 2, "the smaller one"),
    ("max", 2, "the larger one"),
    ("mod", 2, "what is left after dividing"),
    ("dist", 2, "how far from the middle"),
    ("angle", 2, "the way round the middle, 0 to 1"),
    ("clamp", 3, "a value kept between two others"),
    ("if", 3, "the second value where the first is above 0, else the third"),
    ("noise", 3, "soft clouds, 0 to 1"),
    ("cells", 3, "patches of one value each, 0 to 1"),
    ("edges", 3, "how far from the border of such a patch"),
    ("rand", 3, "chance for each whole place, 0 to 1"),
];
/// Longer or deeper ones are refused: they would only be slow.
const LONGEST: usize = 400;
const DEEPEST: usize = 40;

#[derive(Clone, PartialEq, Debug)]
pub struct Formula(Node);
impl Formula {
    pub fn read(text: &str) -> Result<Self, String> {
        if text.trim().is_empty() {
            return Err("Write a formula, such as fract(x + z)".into());
        }
        if text.len() > LONGEST {
            return Err(format!("A formula has at most {LONGEST} letters"));
        }
        let mut r = Reading { text: text.as_bytes(), at: 0, deep: 0 };
        let node = r.compare()?;
        match r.next() {
            None => Ok(Self(node)),
            Some(c) => Err(format!("\"{}\" does not fit there", c as char)),
        }
    }
    pub fn at(&self, p: [f64; 3], seed: u64) -> f32 {
        let v = self.0.value(p, seed);
        if v.is_finite() { v.clamp(0.0, 1.0) as f32 } else { 0.0 }
    }
}
impl Node {
    fn value(&self, p: [f64; 3], seed: u64) -> f64 {
        match self {
            Node::Number(n) => *n,
            Node::Axis(i) => p[*i],
            Node::Two(sign, both) => {
                let (a, b) = (both[0].value(p, seed), both[1].value(p, seed));
                match sign {
                    b'+' => a + b,
                    b'-' => a - b,
                    b'*' => a * b,
                    b'/' => a / b,
                    b'%' => a.rem_euclid(b),
                    b'^' => a.powf(b),
                    b'<' => f64::from(a < b),
                    _ => f64::from(a > b),
                }
            }
            Node::Call(which, all) => {
                let v = |i: usize| all[i].value(p, seed);
                let place = || [v(0), v(1), v(2)];
                match CALLS[*which].0 {
                    "sin" => v(0).sin(),
                    "cos" => v(0).cos(),
                    "abs" => v(0).abs(),
                    "floor" => v(0).floor(),
                    "fract" => v(0) - v(0).floor(),
                    "sqrt" => v(0).max(0.0).sqrt(),
                    "min" => v(0).min(v(1)),
                    "max" => v(0).max(v(1)),
                    "mod" => v(0).rem_euclid(v(1)),
                    "dist" => v(0).hypot(v(1)),
                    "angle" => v(1).atan2(v(0)) / std::f64::consts::TAU + 0.5,
                    "clamp" => v(0).max(v(1)).min(v(2)),
                    "if" => if v(0) > 0.0 { v(1) } else { v(2) },
                    "noise" => f64::from(simplex(place(), seed)) * 0.5 + 0.5,
                    "cells" => f64::from(unit(nearest(place(), seed, 1.0).id)),
                    "edges" => f64::from(edge(place(), seed, 1.0)),
                    _ => f64::from(unit(mix(seed, place().map(|v| v.floor() as i64)))),
                }
            }
        }
    }
}
struct Reading<'a> {
    text: &'a [u8],
    at: usize,
    deep: usize,
}
impl Reading<'_> {
    fn next(&mut self) -> Option<u8> {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }
    fn sign(&mut self, all: &[u8]) -> Option<u8> {
        let c = self.next().filter(|c| all.contains(c))?;
        self.at += 1;
        Some(c)
    }
    fn row(&mut self, signs: &[u8], one: fn(&mut Self) -> Result<Node, String>) -> Result<Node, String> {
        let mut left = one(self)?;
        while let Some(s) = self.sign(signs) {
            left = Node::Two(s, Box::new([left, one(self)?]));
        }
        Ok(left)
    }
    fn compare(&mut self) -> Result<Node, String> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return Err("Too many brackets inside each other".into());
        }
        let out = self.row(b"<>", |r| r.row(b"+-", |r| r.row(b"*/%", Self::signed)));
        self.deep -= 1;
        out
    }
    fn signed(&mut self) -> Result<Node, String> {
        let mut minus = false;
        while self.sign(b"-").is_some() {
            minus = !minus;
        }
        let low = self.one()?;
        // A power binds more than the sign before it.
        let v = if self.sign(b"^").is_some() { Node::Two(b'^', Box::new([low, self.signed_deeper()?])) } else { low };
        Ok(if minus { Node::Two(b'-', Box::new([Node::Number(0.0), v])) } else { v })
    }
    fn signed_deeper(&mut self) -> Result<Node, String> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return Err("Too many powers of powers".into());
        }
        let out = self.signed();
        self.deep -= 1;
        out
    }
    fn one(&mut self) -> Result<Node, String> {
        let Some(c) = self.next() else { return Err("Something is missing at the end".into()) };
        let from = self.at;
        let while_ = |r: &mut Self, is: fn(u8) -> bool| {
            while r.text.get(r.at).copied().is_some_and(is) {
                r.at += 1;
            }
            String::from_utf8_lossy(&r.text[from..r.at]).into_owned()
        };
        if c == b'(' {
            self.at += 1;
            let v = self.compare()?;
            return self.sign(b")").map(|_| v).ok_or_else(|| "A closing bracket is missing".into());
        }
        if c.is_ascii_digit() || c == b'.' {
            let n = while_(self, |c| c.is_ascii_digit() || c == b'.');
            return n.parse().map(Node::Number).map_err(|_| format!("\"{n}\" is no number"));
        }
        if !c.is_ascii_alphabetic() {
            return Err(format!("\"{}\" does not fit there", String::from_utf8_lossy(&self.text[from..]).chars().next().unwrap_or(' ')));
        }
        let name = while_(self, |c| c.is_ascii_alphanumeric()).to_lowercase();
        match name.as_str() {
            "x" => return Ok(Node::Axis(0)),
            "y" => return Ok(Node::Axis(1)),
            "z" => return Ok(Node::Axis(2)),
            "pi" => return Ok(Node::Number(std::f64::consts::PI)),
            _ => {}
        }
        let Some(which) = CALLS.iter().position(|c| c.0 == name) else { return Err(format!("\"{name}\" is not known here")) };
        if self.sign(b"(").is_none() {
            return Err(format!("{name} needs brackets: {name}(x)"));
        }
        let mut all = vec![self.compare()?];
        while self.sign(b",").is_some() {
            all.push(self.compare()?);
        }
        if self.sign(b")").is_none() {
            return Err("A closing bracket is missing".into());
        }
        let want = CALLS[which].1;
        if all.len() != want {
            return Err(format!("{name} takes {want} value{}, not {}", if want == 1 { "" } else { "s" }, all.len()));
        }
        Ok(Node::Call(which, all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn arithmetic_is_done_in_order() {
        let v = |s: &str| Formula::read(s).unwrap().0.value([2.0, 3.0, 0.5], 1);
        assert_eq!([v("1 + 2 * 3"), v("(1+2)*3"), v("-x^2"), v("2^3^1"), v("10 - 3 - 2")], [7.0, 9.0, -4.0, 8.0, 5.0]);
        assert_eq!([v("fract(-0.25)"), v("mod(-1, 3)"), v("if(x > y, 5, 6)"), v("max(x, y) * z"), v("-1 % 4")], [0.75, 2.0, 6.0, 1.5, 3.0]);
        assert!((v("dist(3, 4) + sin(pi)") - 5.0).abs() < 1e-9);
        for c in CALLS {
            let all = vec!["x"; c.1].join(", ");
            assert!((0.0..=1.0).contains(&Formula::read(&format!("{}({all})", c.0)).unwrap().at([0.3, 2.0, -7.7], 5)), "{}", c.0);
        }
    }
    #[test]
    fn wrong_ones_say_why() {
        for (bad, says) in [("", "Write"), ("1 +", "missing"), ("foo(x)", "not known"), ("sin x", "brackets"), ("sin(x", "closing"), ("min(x)", "2 values"), ("x $ 2", "does not fit"), ("ä", "does not fit"), ("1.2.3", "no number")] {
            let e = Formula::read(bad).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
        assert!(Formula::read(&"(".repeat(300)).is_err() && Formula::read(&"-".repeat(300)).is_err() && Formula::read(&"2^".repeat(150)).is_err() && Formula::read(&"x".repeat(9999)).is_err());
        assert_eq!(Formula::read("1 / 0 - 1 / 0").unwrap().at([0.0; 3], 0), 0.0);
    }
}
