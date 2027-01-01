//! `math/ExpressionParser.java`: the flight formulas.
use std::collections::HashMap;

pub type Vars = HashMap<&'static str, f64>;
pub type Expression = Box<dyn Fn(&Vars) -> f64 + Send + Sync>;

/// `Parser` + `ExpressionParser.build`. The message is what the Java exception says.
pub fn parse(source: &str) -> Result<Expression, String> {
    let mut p = Parser { s: source.chars().collect(), pos: -1, ch: '\0' };
    p.next();
    let x = p.expression()?;
    if (p.pos as usize) < p.s.len() {
        return Err(format!("Unexpected character '{}' at position {}", p.ch, p.pos));
    }
    Ok(x)
}

struct Parser {
    s: Vec<char>,
    pos: isize,
    ch: char,
}

impl Parser {
    fn next(&mut self) {
        self.pos += 1;
        self.ch = self.s.get(self.pos as usize).copied().unwrap_or('\0');
    }
    /// `weat`: skips white space, then eats `c`.
    fn weat(&mut self, c: char) -> bool {
        while self.ch.is_whitespace() {
            self.next();
        }
        if self.ch == c {
            self.next();
            return true;
        }
        false
    }
    fn is_variable_char(&self) -> bool {
        self.ch.is_ascii_alphabetic() || matches!(self.ch, '-' | '_' | ':')
    }
    fn text(&self, from: isize, to: isize) -> String {
        self.s[from as usize..(to as usize).min(self.s.len())].iter().collect()
    }

    fn expression(&mut self) -> Result<Expression, String> {
        let mut x = self.term()?;
        loop {
            if self.weat('+') {
                let (a, b) = (x, self.term()?);
                x = Box::new(move |v| a(v) + b(v));
            } else if self.weat('-') {
                let (a, b) = (x, self.term()?);
                x = Box::new(move |v| a(v) - b(v));
            } else {
                return Ok(x);
            }
        }
    }

    fn term(&mut self) -> Result<Expression, String> {
        let mut x = self.factor()?;
        loop {
            if self.weat('*') {
                let (a, b) = (x, self.factor()?);
                x = Box::new(move |v| a(v) * b(v));
            } else if self.weat('/') {
                let (a, b) = (x, self.factor()?);
                x = Box::new(move |v| a(v) / b(v));
            } else {
                return Ok(x);
            }
        }
    }

    fn factor(&mut self) -> Result<Expression, String> {
        if self.weat('+') {
            return self.factor();
        }
        if self.weat('-') {
            let a = self.factor()?;
            return Ok(Box::new(move |v| -a(v)));
        }
        let start = self.pos;
        let mut x: Expression = if self.weat('(') {
            let inner = self.expression()?;
            if !self.weat(')') {
                return Err(format!("Missing ')' at position {}", self.pos));
            }
            inner
        } else if self.ch.is_ascii_digit() || self.ch == '.' {
            while self.ch.is_ascii_digit() || self.ch == '.' {
                self.next();
            }
            let text = self.text(start, self.pos);
            let a: f64 = text.parse().map_err(|_| {
                if text.matches('.').count() > 1 {
                    "multiple points".to_string()
                } else {
                    format!("For input string: \"{text}\"")
                }
            })?;
            Box::new(move |_| a)
        } else if self.is_variable_char() {
            while self.is_variable_char() {
                self.next();
            }
            let name = self.text(start, self.pos);
            if self.weat('(') {
                let mut args = Vec::new();
                loop {
                    args.push(self.expression()?);
                    if !self.weat(',') {
                        break;
                    }
                }
                if !self.weat(')') {
                    return Err(format!("Missing ')' after argument to '{name}'"));
                }
                self.function(&name, args)?
            } else {
                let a = match name.as_str() {
                    "PI" => std::f64::consts::PI,
                    "E" => std::f64::consts::E,
                    "TO_RAD" => std::f64::consts::PI / 180.0,
                    "TO_DEG" => 180.0 / std::f64::consts::PI,
                    _ => {
                        return Err(format!(
                            "Unknown constant '{name}' at position {}",
                            self.pos - name.len() as isize
                        ));
                    }
                };
                Box::new(move |_| a)
            }
        } else if self.weat('$') {
            while self.is_variable_char() {
                self.next();
            }
            let variable = self.text(start + 1, self.pos);
            Box::new(move |v| v.get(variable.as_str()).copied().unwrap_or(0.0))
        } else {
            let ch = if self.ch == '\0' { "\0".to_string() } else { self.ch.to_string() };
            return Err(format!("Unexpected '{ch}' at position {}", self.pos));
        };
        if self.weat('^') {
            let (a, b) = (x, self.factor()?);
            x = Box::new(move |v| a(v).powf(b(v)));
        }
        Ok(x)
    }

    fn function(&self, name: &str, mut args: Vec<Expression>) -> Result<Expression, String> {
        let count = args.len();
        let position = self.pos - name.len() as isize;
        let unknown = |n: String| Err(format!("Unknown function '{name}' for {n} at position {position}"));
        match count {
            1 => {
                let a = args.remove(0);
                let f: fn(f64) -> f64 = match name {
                    "sqrt" => f64::sqrt,
                    "sin" => f64::sin,
                    "cos" => f64::cos,
                    "tan" => f64::tan,
                    "asin" => f64::asin,
                    "acos" => f64::acos,
                    "atan" => f64::atan,
                    "abs" => f64::abs,
                    "ceil" => f64::ceil,
                    "floor" => f64::floor,
                    "log" => f64::ln,
                    // `Math.round`: half up, to a long.
                    "round" => |x: f64| (x + 0.5).floor() as i64 as f64,
                    "randint" => |x: f64| random_below(x as i32),
                    _ => return unknown("1 arg".into()),
                };
                Ok(Box::new(move |v| f(a(v))))
            }
            2 => {
                let (a, b) = (args.remove(0), args.remove(0));
                match name {
                    // `Math.min` / `max` keep NaN.
                    "min" => Ok(Box::new(move |v| {
                        let (x, y) = (a(v), b(v));
                        if x.is_nan() || y.is_nan() { f64::NAN } else { x.min(y) }
                    })),
                    "max" => Ok(Box::new(move |v| {
                        let (x, y) = (a(v), b(v));
                        if x.is_nan() || y.is_nan() { f64::NAN } else { x.max(y) }
                    })),
                    "randint" => Ok(Box::new(move |v| {
                        let x = a(v);
                        x + random_below((b(v) - x) as i32)
                    })),
                    _ => unknown("2 args".into()),
                }
            }
            n => unknown(format!("{n} args")),
        }
    }
}

fn random_below(bound: i32) -> f64 {
    use std::hash::{BuildHasher, Hasher};
    if bound <= 0 {
        return 0.0;
    }
    let bits = std::collections::hash_map::RandomState::new().build_hasher().finish();
    (bits % bound as u64) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn eval(s: &str, vars: &[(&'static str, f64)]) -> f64 {
        parse(s).unwrap()(&vars.iter().copied().collect())
    }

    #[test]
    fn grammar() {
        assert_eq!(eval("1 + 2 * 3 ^ 2", &[]), 19.0);
        assert_eq!(eval("-2^2", &[]), -4.0);
        assert_eq!(eval("max(1, round(2.5)) - $missing", &[]), 3.0);
        // `-` belongs to a variable name, so `$roll-1` reads the name "roll-".
        assert_eq!(parse("$roll-1").err().unwrap(), "Unexpected character '1' at position 6");
        assert_eq!(eval("$roll - 1 ", &[("roll", 5.0)]), 4.0);
        assert_eq!(eval("(-1 + cos($roll * TO_RAD)) * 10", &[("roll", 0.0)]), 0.0);
    }

    #[test]
    fn errors_say_what_java_says() {
        let err = |s: &str| parse(s).err().unwrap();
        assert_eq!(err("2 )"), "Unexpected character ')' at position 2");
        assert_eq!(err("foo(1)"), "Unknown function 'foo' for 1 arg at position 3");
        assert_eq!(err("(1"), "Missing ')' at position 2");
        assert_eq!(err("x"), "Unknown constant 'x' at position 0");
    }
}
