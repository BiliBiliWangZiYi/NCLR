//! A program's arguments, with CC's errors for the wrong ones.

use mainframe::computers::addon::Value;

pub struct Args<'a>(pub &'a [Value]);

fn type_name(value: Option<&Value>) -> &'static str {
    match value {
        None | Some(Value::Nil) => "nil",
        Some(Value::Bool(_)) => "boolean",
        Some(Value::Number(_)) => "number",
        Some(Value::String(_)) => "string",
        Some(Value::Table(_)) => "table",
        Some(Value::Shared(v)) => type_name(Some(v)),
    }
}

fn wrong(n: usize, want: &str, got: Option<&Value>) -> String {
    format!("bad argument #{} (expected {want}, got {})", n + 1, type_name(got))
}

/// Each function takes the argument's place, from 0.
impl<'a> Args<'a> {
    pub fn given(&self, n: usize) -> Option<&'a Value> {
        self.0.get(n).filter(|v| !matches!(v, Value::Nil))
    }

    pub fn bytes(&self, n: usize) -> Result<&'a [u8], String> {
        self.given(n).and_then(Value::as_bytes).ok_or_else(|| wrong(n, "string", self.0.get(n)))
    }

    pub fn text(&self, n: usize) -> Result<String, String> {
        self.bytes(n).map(|b| String::from_utf8_lossy(b).into_owned())
    }

    pub fn number(&self, n: usize) -> Result<f64, String> {
        self.given(n).and_then(Value::as_number).filter(|v| v.is_finite()).ok_or_else(|| wrong(n, "number", self.0.get(n)))
    }

    /// A whole number, what's after its point cut off.
    pub fn whole(&self, n: usize) -> Result<i32, String> {
        self.number(n).map(|v| v as i32)
    }

    pub fn boolean(&self, n: usize) -> Result<bool, String> {
        match self.given(n) {
            Some(Value::Bool(b)) => Ok(*b),
            _ => Err(wrong(n, "boolean", self.0.get(n))),
        }
    }

    /// `read` of an argument that may be left out.
    pub fn maybe<T>(&self, n: usize, read: impl Fn(&Self, usize) -> Result<T, String>) -> Result<Option<T>, String> {
        self.given(n).map(|_| read(self, n)).transpose()
    }

    pub fn table(&self, n: usize) -> Result<&'a Value, String> {
        self.given(n).filter(|v| matches!(v, Value::Table(_))).ok_or_else(|| wrong(n, "table", self.0.get(n)))
    }

    /// A table with `x`, `y` and `z`.
    pub fn place(&self, n: usize) -> Result<[f64; 3], String> {
        let value = self.table(n)?;
        let part = |key| value.field(key).and_then(Value::as_number).filter(|v| v.is_finite()).ok_or_else(|| format!("bad argument #{} (no number {key})", n + 1));
        Ok([part("x")?, part("y")?, part("z")?])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrong_argument_says_which_and_why() {
        let given = [Value::from(1.9), Value::Nil];
        let args = Args(&given);
        assert_eq!(args.whole(0), Ok(1));
        assert_eq!(args.text(0).unwrap_err(), "bad argument #1 (expected string, got number)");
        assert_eq!(args.text(1).unwrap_err(), "bad argument #2 (expected string, got nil)");
        assert_eq!(args.maybe(1, Args::text), Ok(None));
        assert!(args.maybe(0, Args::text).is_err(), "given but wrong isn't left out");
        assert_eq!(args.maybe(7, Args::number), Ok(None));
    }

    #[test]
    fn a_place_needs_its_three_numbers() {
        let at = |z: Value| Value::Table(vec![(Value::str("x"), 1.into()), (Value::str("y"), 2.into()), (Value::str("z"), z)]);
        assert_eq!(Args(&[at(3.into())]).place(0), Ok([1.0, 2.0, 3.0]));
        assert!(Args(&[at(Value::Nil)]).place(0).unwrap_err().contains('z'));
    }
}
