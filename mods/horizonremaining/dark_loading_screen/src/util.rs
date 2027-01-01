// Dark Loading Screen for Horizon: a port of A5b84's Dark Loading Screen (LGPL-3.0-or-later).
// Translated from `io/github/a5b84/darkloadingscreen/Util.java` (v1.6.20).

pub fn pad_start(s: &str, min_length: usize, padding: char) -> String {
    let len = s.chars().count();
    if len < min_length {
        let mut result = String::with_capacity(min_length);
        let padding_length = min_length - len;

        while result.chars().count() < padding_length {
            result.push(padding);
        }

        result.push_str(s);
        result
    } else {
        s.to_owned()
    }
}
