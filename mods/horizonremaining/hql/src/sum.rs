//! The calculator in the search box: `1,5M * 3 + 20k`.

struct Scan<'a> {
    left: &'a [char],
    /// Whether anything was added, taken away, multiplied or divided.
    worked: bool,
}

impl Scan<'_> {
    fn next(&mut self, wanted: &[char]) -> Option<char> {
        while let [' ', rest @ ..] = self.left {
            self.left = rest;
        }
        let [c, rest @ ..] = self.left else { return None };
        wanted.contains(c).then(|| {
            self.left = rest;
            *c
        })
    }

    fn sum(&mut self) -> Option<f64> {
        let mut n = self.product()?;
        while let Some(sign) = self.next(&['+', '-']) {
            let by = self.product()?;
            n = if sign == '+' { n + by } else { n - by };
            self.worked = true;
        }
        Some(n)
    }
    fn product(&mut self) -> Option<f64> {
        let mut n = self.value()?;
        while let Some(sign) = self.next(&['*', '/', 'x', '×', '÷']) {
            let by = self.value()?;
            n = if matches!(sign, '/' | '÷') { n / by } else { n * by };
            self.worked = true;
        }
        Some(n)
    }
    fn value(&mut self) -> Option<f64> {
        if self.next(&['-']).is_some() {
            return Some(-self.value()?);
        }
        let n = if self.next(&['(']).is_some() {
            let n = self.sum()?;
            self.next(&[')'])?;
            n
        } else {
            self.number()?
        };
        Some(match self.next(&['k', 'm', 'b']) {
            Some('k') => n * 1e3,
            Some('m') => n * 1e6,
            Some(_) => n * 1e9,
            None => n,
        })
    }
    /// Digits with a comma or a point before the decimals; `1 500 000` and `1,500,000` are one number.
    fn number(&mut self) -> Option<f64> {
        let mut text = String::new();
        let grouped = grouped(self.left);
        for c in self.left[..grouped].iter().filter(|c| c.is_ascii_digit()) {
            text.push(*c);
        }
        self.left = &self.left[grouped..];
        loop {
            match self.left {
                [c @ '0'..='9', rest @ ..] => {
                    text.push(*c);
                    self.left = rest;
                }
                [',' | '.', rest @ ..] if !text.contains('.') => {
                    text.push('.');
                    self.left = rest;
                }
                [' ', rest @ ..] if !text.is_empty() && !text.contains('.') && group(rest) => self.left = rest,
                _ => break,
            }
        }
        text.parse().ok()
    }
}

/// How long the number at the start is when commas, or points, part its thousands: `1,500,000`,
/// `1,500` and `1.500.000`; but `1.500` is one and a half, as is `1,500m` in millions.
fn grouped(chars: &[char]) -> usize {
    let first = chars.iter().take_while(|c| c.is_ascii_digit()).count();
    let Some(&sign @ (',' | '.')) = chars.get(first) else { return 0 };
    if !(1..=3).contains(&first) {
        return 0;
    }
    let (mut end, mut groups) = (first, 0);
    while chars.get(end) == Some(&sign) && group(&chars[end + 1..]) {
        end += 4;
        groups += 1;
    }
    let whole = match chars.get(end) {
        Some(next @ (',' | '.')) => *next != sign && groups > 0,
        next => groups > 1 || groups == 1 && sign == ',' && chars[0] != '0' && !matches!(next, Some('k' | 'm' | 'b')),
    };
    if whole { end } else { 0 }
}
/// Whether exactly three digits come next.
fn group(chars: &[char]) -> bool {
    chars.iter().take_while(|c| c.is_ascii_digit()).count() == 3
}

/// What `text` comes to when it is a calculation: "4,520,000".
pub fn answer(text: &str) -> Option<String> {
    let low = text.to_lowercase();
    let chars: Vec<char> = low.trim().trim_end_matches(['=', ' ']).chars().collect();
    let mut reader = Scan { left: &chars, worked: false };
    let n = reader.sum()?;
    if !reader.worked || !reader.left.is_empty() || !n.is_finite() {
        return None;
    }
    Some(show(n))
}

fn show(n: f64) -> String {
    // Small results keep more of their decimals.
    let digits = if n.abs() < 1.0 { 6 } else { 3 };
    let text = format!("{:.digits$}", n.abs());
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let decimals = decimals.trim_end_matches('0');
    let mut out = String::new();
    if n < 0.0 && (whole != "0" || !decimals.is_empty()) {
        out.push('-');
    }
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if !decimals.is_empty() {
        out.push('.');
        out += decimals;
    }
    out
}