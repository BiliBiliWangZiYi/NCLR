//! The picture a tool draws for itself: lines on a field of 24 x 24, written as in SVG paths.
//! The light ones show what is there, the amber ones what the tool changes.

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<[f32; 2]>,
    pub amber: bool,
    /// Ends where it began; amber ones are filled.
    pub closed: bool,
}
/// More would not be seen and only cost time.
const POINTS: usize = 400;

/// `M L H V Q C Z`, small letters count from the last point.
pub fn lines(path: &str, amber: bool) -> Result<Vec<Line>, String> {
    let mut out: Vec<Line> = Vec::new();
    let (mut rest, mut command, mut at) = (path.trim_start(), ' ', [0f32; 2]);
    let mut count = 0;
    while !rest.is_empty() {
        if let Some(c) = rest.chars().next().filter(char::is_ascii_alphabetic) {
            (command, rest) = (c, rest[1..].trim_start());
            if c.eq_ignore_ascii_case(&'z') {
                let l = out.last_mut().ok_or("the icon should begin with M")?;
                l.closed = true;
                at = l.points[0];
                continue;
            }
        }
        let from = if command.is_ascii_lowercase() { at } else { [0.0; 2] };
        let need = match command.to_ascii_uppercase() {
            'M' | 'L' => 2,
            'H' | 'V' => 1,
            'Q' => 4,
            'C' => 6,
            c => return Err(format!("the icon knows M, L, H, V, Q, C and Z, not {c:?}")),
        };
        let mut n = [0f32; 6];
        for (i, n) in n.iter_mut().enumerate().take(need) {
            let long = rest.char_indices().find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || *c == '-' && *i == 0)).map_or(rest.len(), |c| c.0);
            let v: f32 = rest[..long].parse().map_err(|_| format!("the icon needs {need} numbers after {command}"))?;
            let axis = if command.eq_ignore_ascii_case(&'v') { 1 } else { i % 2 };
            *n = (from[axis] + v).clamp(-24.0, 48.0);
            rest = rest[long..].trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        }
        let ends: Vec<[f32; 2]> = match command.to_ascii_uppercase() {
            'M' => {
                out.push(Line { points: vec![[n[0], n[1]]], amber, closed: false });
                // Further pairs are lines, as in SVG.
                command = if command == 'm' { 'l' } else { 'L' };
                at = [n[0], n[1]];
                continue;
            }
            'L' => vec![[n[0], n[1]]],
            'H' => vec![[n[0], at[1]]],
            'V' => vec![[at[0], n[0]]],
            'Q' => curve(&[at, [n[0], n[1]], [n[2], n[3]]]),
            _ => curve(&[at, [n[0], n[1]], [n[2], n[3]], [n[4], n[5]]]),
        };
        at = ends[ends.len() - 1];
        count += ends.len();
        if count > POINTS {
            return Err("the icon has too many points".into());
        }
        let l = out.last_mut().ok_or("the icon should begin with M")?;
        if l.closed {
            // Goes on from where the closed one began.
            let p = l.points[0];
            out.push(Line { points: vec![p], amber, closed: false });
        }
        if let Some(l) = out.last_mut() {
            l.points.extend(ends);
        }
    }
    Ok(out)
}
fn curve(p: &[[f32; 2]]) -> Vec<[f32; 2]> {
    (1..=10)
        .map(|i| {
            let t = i as f32 / 10.0;
            let mut p = p.to_vec();
            while p.len() > 1 {
                p = p.windows(2).map(|w| std::array::from_fn(|a| w[0][a] + (w[1][a] - w[0][a]) * t)).collect();
            }
            p[0]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_become_lines() {
        let l = lines("M4 20V8h-2.5L6,3-1 2z M1 1Q2 2 3 1", true).unwrap();
        assert_eq!(l[0], Line { points: vec![[4.0, 20.0], [4.0, 8.0], [1.5, 8.0], [6.0, 3.0], [-1.0, 2.0]], amber: true, closed: true });
        assert_eq!((l[1].points.len(), l[1].points[10], l[1].closed), (11, [3.0, 1.0], false));
        for bad in ["L1 1", "M1", "M1 1 A3", "Mx", "Z", "M1 1é", &"M1 1L2 2".repeat(500)] {
            assert!(lines(bad, false).is_err(), "{bad}");
        }
        assert!(lines("", false).unwrap().is_empty());
    }
}
