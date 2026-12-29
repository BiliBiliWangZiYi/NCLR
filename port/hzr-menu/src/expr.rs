// FancyMenu nests unescaped placeholder objects in calc expressions. Accept only
// the arithmetic grammar below. Limit both nesting and input length on iOS.
pub fn value(raw: &str, w: f32, h: f32) -> Option<f32> {
    if raw.len() > 2048 || raw == "-2147483648" {
        return None;
    }
    if let Ok(v) = raw.parse::<f32>() {
        return valid(v);
    }
    let mut s = raw
        .replace(r#"{"placeholder":"guiwidth"}"#, "w")
        .replace(r#"{"placeholder":"guiheight"}"#, "h")
        .replace("%guiwidth%", "w")
        .replace("%guiheight%", "h");
    if s.starts_with('{') {
        if !s.starts_with(r#"{"placeholder":"calc","#) {
            return None;
        }
        s = s
            .split_once(r#""expression":""#)?
            .1
            .rsplit_once('"')?
            .0
            .split(r#"",""#)
            .next()?
            .to_string();
    }
    let mut p = Parser { s: &s, w, h };
    let result = p.expr(0, 0)?;
    p.s.trim().is_empty().then_some(result)
}
fn valid(x: f32) -> Option<f32> {
    (x.is_finite() && x.abs() <= 1e7).then_some(x)
}
struct Parser<'a> {
    s: &'a str,
    w: f32,
    h: f32,
}
impl Parser<'_> {
    fn take(&mut self, symbol: &str) -> bool {
        self.s = self.s.trim_start();
        if let Some(t) = self.s.strip_prefix(symbol) {
            self.s = t;
            true
        } else {
            false
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Option<f32> {
        if depth >= 20 {
            return None;
        }
        let next = depth + 1;
        let mut x = if self.take("-") {
            -self.expr(3, next)?
        } else if self.take("w") {
            self.w
        } else if self.take("h") {
            self.h
        } else if self.take("(") {
            let a = self.expr(0, next)?;
            if !self.take(")") {
                return None;
            }
            a
        } else if let Some(op) = ["floor", "ceil", "round", "abs", "min", "max"]
            .iter()
            .find(|f| self.take(f))
        {
            if !self.take("(") {
                return None;
            }
            let a = self.expr(0, next)?;
            let v = match *op {
                "floor" => a.floor(),
                "ceil" => a.ceil(),
                "round" => a.round(),
                "abs" => a.abs(),
                f => {
                    if !self.take(",") {
                        return None;
                    }
                    let b = self.expr(0, next)?;
                    if f == "min" { a.min(b) } else { a.max(b) }
                }
            };
            if !self.take(")") {
                return None;
            }
            v
        } else {
            let n = self
                .s
                .bytes()
                .take_while(|b| b.is_ascii_digit() || *b == b'.')
                .count();
            let v = valid(self.s[..n].parse().ok()?)?;
            self.s = &self.s[n..];
            v
        };
        loop {
            self.s = self.s.trim_start();
            let Some(op) = self.s.bytes().next() else {
                break;
            };
            let rank = match op {
                b'+' | b'-' => 1,
                b'*' | b'/' => 2,
                _ => break,
            };
            if rank < min {
                break;
            }
            self.s = &self.s[1..];
            let y = self.expr(rank + 1, next)?;
            x = valid(match op {
                b'+' => x + y,
                b'-' => x - y,
                b'*' => x * y,
                _ => x / y,
            })?;
        }
        Some(x)
    }
}
#[test]
fn arithmetic() {
    assert_eq!(
        value(
            r#"{"placeholder":"calc","values":{"expression":"{"placeholder":"guiwidth"} * 1.075","decimal":"false"}}"#,
            640.,
            360.
        ),
        Some(688.)
    );
    assert_eq!(
        value("floor(h/4)-abs(72-floor(h/4))", 640., 360.),
        Some(72.)
    );
    for bad in [
        "1/0",
        "NaN",
        "run(2)",
        "w + 1;",
        "-2147483648",
        &"-".repeat(300),
    ] {
        assert_eq!(value(bad, 1., 1.), None)
    }
}
