//! Coordinates stay block-local. A tray below y=0 and a fence over y=1
//! must reach the adjacent cell. Never clamp them to a rendering cube.
use super::{Boxes, State, Value};
pub(super) fn full() -> Boxes {
    vec![[0., 0., 0., 1., 1., 1.]]
}

pub(super) fn valid(b: &[f64; 6]) -> bool {
    b.iter().all(|v| v.is_finite() && (-1.0..=2.0).contains(v))
        && (0..3).all(|i| b[i] + 1.0e-7 < b[i + 3])
}

pub(super) fn bounded(boxes: &Boxes) -> bool {
    if boxes.len() > 48 || !boxes.iter().all(valid) {
        return false;
    }
    // Shape joins materialize a discrete grid. Limit its volume as well
    // as the number of source boxes.
    (0..3)
        .map(|i| {
            let mut edges = vec![0., 1.];
            for b in boxes {
                edges.extend([b[i], b[i + 3]]);
            }
            edges.sort_by(f64::total_cmp);
            edges.dedup();
            edges.len() - 1
        })
        .product::<usize>()
        <= 4096
}
fn intersection(a: [f64; 6], b: [f64; 6]) -> Option<[f64; 6]> {
    let mut part = a;
    for i in 0..3 {
        part[i] = a[i].max(b[i]);
        part[i + 3] = a[i + 3].min(b[i + 3]);
    }
    valid(&part).then_some(part)
}

fn subtract(a: &Boxes, b: &Boxes) -> Option<Boxes> {
    let mut result = a.clone();
    for cut in b {
        let mut pieces = vec![];
        for mut part in result {
            if let Some(overlap) = intersection(part, *cut) {
                for i in 0..3 {
                    let mut low = part;
                    low[i + 3] = overlap[i];
                    if valid(&low) {
                        pieces.push(low);
                    }
                    let mut high = part;
                    high[i] = overlap[i + 3];
                    if valid(&high) {
                        pieces.push(high);
                    }
                    part[i] = overlap[i];
                    part[i + 3] = overlap[i + 3];
                }
            } else {
                pieces.push(part);
            }
            if pieces.len() > 48 {
                return None;
            }
        }
        result = pieces;
    }
    Some(result)
}
pub(super) fn combine(a: &Boxes, b: &Boxes, op: &str) -> Option<Boxes> {
    let result = match op {
        "field_1366" => [a.as_slice(), b.as_slice()].concat(),
        "field_16886" => subtract(a, b)?,
        "field_16893" => subtract(b, a)?,
        "field_16892" => [subtract(a, b)?, subtract(b, a)?].concat(),
        "field_16896" => {
            let mut pieces = vec![];
            for x in a {
                for y in b {
                    if let Some(z) = intersection(*x, *y) {
                        pieces.push(z);
                    }
                    if pieces.len() > 48 {
                        return None;
                    }
                }
            }
            pieces
        }
        _ => return None,
    };
    bounded(&result).then_some(result)
}

pub(super) fn cuboid(args: &[Value], units: f64) -> Option<Value> {
    if args.len() != 6 {
        return None;
    }
    let mut b = [0.; 6];
    for (d, v) in b.iter_mut().zip(args) {
        *d = v.number()? / units;
    }
    valid(&b).then(|| Value::shape(vec![b]))
}

fn rotate(mut b: [f64; 6], turns: usize) -> [f64; 6] {
    for _ in 0..turns {
        b = [1. - b[5], b[1], b[0], 1. - b[2], b[4], b[3]];
    }
    b
}

// Vanilla method semantics only, including inherited implementations. An
// unimplemented override must not silently fall through to Block's cube.
pub(super) fn vanilla(class: &str, name: &str, s: &State) -> Option<Boxes> {
    if name != "method_9530" {
        return None;
    }
    let facing = || {
        ["north", "east", "south", "west"]
            .iter()
            .position(|v| s.get("facing").is_some_and(|x| x == *v))
    };
    match class {
        "net/minecraft/class_2482" => match s.get("type")?.as_str() {
            "double" => Some(full()),
            "bottom" => Some(vec![[0., 0., 0., 1., 0.5, 1.]]),
            "top" => Some(vec![[0., 0.5, 0., 1., 1., 1.]]),
            _ => None,
        },
        "net/minecraft/class_2510" => {
            let turns = facing()?;
            let mut boxes = vec![[0., 0., 0., 1., 0.5, 1.]];
            let mut step = [0., 0.5, 0., 1., 1., 0.5];
            match s.get("shape")?.as_str() {
                "straight" => (),
                "inner_left" => boxes.push([0., 0.5, 0.5, 0.5, 1., 1.]),
                "inner_right" => boxes.push([0.5, 0.5, 0.5, 1., 1., 1.]),
                "outer_left" => step[3] = 0.5,
                "outer_right" => step[0] = 0.5,
                _ => return None,
            }
            boxes.push(step);
            let top = match s.get("half")?.as_str() {
                "top" => true,
                "bottom" => false,
                _ => return None,
            };
            for b in &mut boxes {
                if top {
                    (b[1], b[4]) = (1. - b[4], 1. - b[1]);
                }
                *b = rotate(*b, turns);
            }
            Some(boxes)
        }
        "net/minecraft/class_2533" => {
            let thin = 3. / 16.;
            Some(vec![
                match (s.get("open")?.as_str(), s.get("half")?.as_str()) {
                    ("true", _) => rotate([0., 0., 1. - thin, 1., 1., 1.], facing()?),
                    ("false", "top") => [0., 1. - thin, 0., 1., 1., 1.],
                    ("false", "bottom") => [0., 0., 0., 1., thin, 1.],
                    _ => return None,
                },
            ])
        }
        _ => None,
    }
}
