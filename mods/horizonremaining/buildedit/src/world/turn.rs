//! Quarter turns and mirrors, and what they do to block states and entities.
use super::nbt::{Compound, Tag};
use super::states::States;
use super::P;
use std::collections::HashMap;

/// Where each axis goes: `(axis, reversed)` for x, y, z.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Turn(pub [(usize, bool); 3]);

const NAMES: [[&str; 2]; 3] = [["west", "east"], ["down", "up"], ["north", "south"]];
fn direction(name: &str) -> Option<P> {
    let (axis, side) = (0..3).find_map(|a| NAMES[a].iter().position(|n| *n == name).map(|s| (a, s)))?;
    let mut d = [0; 3];
    d[axis] = side as i32 * 2 - 1;
    Some(d)
}
fn name(d: P) -> &'static str {
    let axis = (0..3).find(|&i| d[i] != 0).unwrap_or(1);
    NAMES[axis][usize::from(d[axis] > 0)]
}
fn opposite(d: P) -> P {
    d.map(|v| -v)
}

impl Turn {
    pub const NONE: Turn = Turn([(0, false), (1, false), (2, false)]);
    /// Reverses one axis.
    pub fn flip(axis: usize) -> Self {
        let mut t = Self::NONE;
        t.0[axis].1 = true;
        t
    }
    /// A quarter turn round an axis; round y clockwise seen from above (north to east), as the
    /// game's structures turn.
    pub fn quarter(axis: usize) -> Self {
        Self(match axis {
            0 => [(0, false), (2, false), (1, true)],
            1 => [(2, false), (1, false), (0, true)],
            _ => [(1, false), (0, true), (2, false)],
        })
    }
    /// So many quarter turns.
    pub fn quarters(axis: usize, n: i32) -> Self {
        (0..n.rem_euclid(4)).fold(Self::NONE, |t, _| t.then(Self::quarter(axis)))
    }
    /// The nearest quarter turn to a rotation (columns: where x, y and z go).
    pub fn nearest(m: glam::DMat3) -> Self {
        let mut out = Self::NONE;
        let mut used = [false; 3];
        let mut left = vec![0, 1, 2];
        // The clearest axis first, so no two land on the same one.
        while !left.is_empty() {
            let best = left.iter().flat_map(|&i| (0..3).filter(|&k| !used[k]).map(move |k| (i, k))).max_by(|a, b| m.col(a.0)[a.1].abs().total_cmp(&m.col(b.0)[b.1].abs()));
            let Some((i, k)) = best else { break };
            out.0[i] = (k, m.col(i)[k] < 0.0);
            used[k] = true;
            left.retain(|&v| v != i);
        }
        out
    }
    pub fn then(self, next: Turn) -> Self {
        Turn(self.0.map(|(axis, back)| (next.0[axis].0, next.0[axis].1 != back)))
    }
    pub fn back(self) -> Self {
        let mut out = Self::NONE;
        for (i, &(axis, reversed)) in self.0.iter().enumerate() {
            out.0[axis] = (i, reversed);
        }
        out
    }
    pub fn direction(self, d: P) -> P {
        let mut out = [0; 3];
        for (i, &(axis, reversed)) in self.0.iter().enumerate() {
            out[axis] = if reversed { -d[i] } else { d[i] };
        }
        out
    }
    pub fn vector(self, d: [f64; 3]) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (i, &(axis, reversed)) in self.0.iter().enumerate() {
            out[axis] = if reversed { -d[i] } else { d[i] };
        }
        out
    }
    /// The size of a turned box.
    pub fn size(self, size: [i32; 3]) -> [i32; 3] {
        self.direction(size).map(i32::abs)
    }
    /// A block of a box of `size` counted from 0, in the turned box counted from 0.
    pub fn block(self, p: P, size: [i32; 3]) -> P {
        let mut out = [0; 3];
        for (i, &(axis, reversed)) in self.0.iter().enumerate() {
            out[axis] = if reversed { size[i] - 1 - p[i] } else { p[i] };
        }
        out
    }
    /// The same for a point.
    pub fn point(self, p: [f64; 3], size: [i32; 3]) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (i, &(axis, reversed)) in self.0.iter().enumerate() {
            out[axis] = if reversed { f64::from(size[i]) - p[i] } else { p[i] };
        }
        out
    }
    /// Left and right change places, seen from above.
    pub fn mirrors(self) -> bool {
        if self.0[1].0 != 1 {
            return false;
        }
        let ((x, a), (_, b)) = (self.0[0], self.0[2]);
        // x to x and z to z, or the two exchanged: a turn exchanges them with one sign.
        (a != b) == (x == 0)
    }
    /// The state as it stands after the turn. What a block cannot do (stairs on their side)
    /// stays as it is.
    pub fn state(self, states: &States, from: u32) -> u32 {
        let Some(s) = states.states.get(from as usize) else { return from };
        if self == Self::NONE || s.properties.is_empty() {
            return from;
        }
        let get = |k: &str| s.properties.iter().find(|p| &*p.0 == k).map(|p| &*p.1);
        let block = states.of(from).map_or("", |b| b.id.as_str());
        let level = self.0[1].0 == 1;
        let over = level && self.0[1].1;
        let mirrors = self.mirrors();
        let mut out: Vec<(&str, String)> = Vec::new();
        for (k, v) in &s.properties {
            let (k, v) = (&**k, &**v);
            let new = match k {
                "facing" => match (direction(v), get("half"), get("face")) {
                    // Handled together below.
                    (_, _, Some(_)) => continue,
                    (Some(_), Some("top" | "bottom"), _) => continue,
                    (Some(d), ..) => name(self.direction(d)).into(),
                    _ => continue,
                },
                "axis" => {
                    let axis = ["x", "y", "z"].iter().position(|a| *a == v).unwrap_or(1);
                    ["x", "y", "z"][self.0[axis].0].into()
                }
                "rotation" => {
                    if !level {
                        continue;
                    }
                    let n = v.parse::<i32>().unwrap_or(0);
                    // 0 looks south and it goes on clockwise.
                    let a = f64::from(n) * std::f64::consts::PI / 8.0;
                    let d = self.vector([-a.sin(), 0.0, a.cos()]);
                    ((-d[0]).atan2(d[2]) * 8.0 / std::f64::consts::PI).round().rem_euclid(16.0).to_string()
                }
                "half" if over && get("facing").is_none_or(|_| ["upper", "lower"].contains(&v)) => match v {
                    "upper" => "lower".into(),
                    "lower" => "upper".into(),
                    "top" => "bottom".into(),
                    _ => "top".into(),
                },
                "type" if over && ["top", "bottom"].contains(&v) => if v == "top" { "bottom" } else { "top" }.into(),
                "type" | "hinge" if mirrors && ["left", "right"].contains(&v) => if v == "left" { "right" } else { "left" }.into(),
                "vertical_direction" if over => if v == "up" { "down" } else { "up" }.into(),
                "hanging" if over => if v == "true" { "false" } else { "true" }.into(),
                "attachment" if over && ["floor", "ceiling"].contains(&v) => if v == "floor" { "ceiling" } else { "floor" }.into(),
                "shape" if v.ends_with("_left") || v.ends_with("_right") => {
                    if !mirrors {
                        continue;
                    }
                    if v.ends_with("left") { v.replace("left", "right") } else { v.replace("right", "left") }
                }
                // Rails.
                "shape" => match v.strip_prefix("ascending_") {
                    Some(d) => match direction(d).filter(|_| level) {
                        Some(d) => format!("ascending_{}", name(self.direction(d))),
                        None => continue,
                    },
                    None => {
                        let Some((a, b)) = v.split_once('_') else { continue };
                        let (Some(a), Some(b)) = (direction(a), direction(b)) else { continue };
                        let (a, b) = (name(self.direction(a)), name(self.direction(b)));
                        if states.with(from, "shape", &format!("{a}_{b}")).is_some() { format!("{a}_{b}") } else { format!("{b}_{a}") }
                    }
                },
                "orientation" => {
                    let Some((a, b)) = v.split_once('_') else { continue };
                    let (Some(a), Some(b)) = (direction(a), direction(b)) else { continue };
                    format!("{}_{}", name(self.direction(a)), name(self.direction(b)))
                }
                // Fences, vines, walls, redstone: each side takes what the side turned onto it had.
                _ if direction(k).is_some() => {
                    let from = direction(k).map_or(k, |d| name(self.back().direction(d)));
                    get(from).unwrap_or(v).to_owned()
                }
                _ => continue,
            };
            out.push((k, new));
        }
        // Stairs and trapdoors: the high side and the half are two directions of one shape.
        if let (Some(f), Some(h @ ("top" | "bottom"))) = (get("facing").and_then(direction), get("half")) {
            let up = if h == "top" { [0, 1, 0] } else { [0, -1, 0] };
            let (mut f, mut up) = (self.direction(f), self.direction(up));
            if f[1] != 0 {
                // A trapdoor's hinge side is not its other half's.
                if block.ends_with("stairs") { std::mem::swap(&mut f, &mut up) } else { (f, up) = (opposite(up), f) }
            }
            if up[1] == 0 {
                up = if h == "top" { [0, 1, 0] } else { [0, -1, 0] };
            }
            out.push(("facing", name(f).into()));
            out.push(("half", if up[1] > 0 { "top" } else { "bottom" }.into()));
        }
        // Buttons, levers: what they hang on, then where they point.
        if let (Some(f), Some(face)) = (get("facing").and_then(direction), get("face")) {
            let on = match face {
                "floor" => [0, -1, 0],
                "ceiling" => [0, 1, 0],
                _ => opposite(f),
            };
            let (on, f) = (self.direction(on), self.direction(f));
            let (face, f) = match on[1] {
                0 => ("wall", opposite(on)),
                y => (if y < 0 { "floor" } else { "ceiling" }, if f[1] == 0 { f } else { [0, 0, -1] }),
            };
            out.push(("face", face.into()));
            out.push(("facing", name(f).into()));
        }
        // All at once: one after the other could pass through a state the block has not.
        let same = |s: u32| {
            states.states[s as usize].properties.iter().zip(&s_of(states, from).properties).all(|(n, o)| match out.iter().rev().find(|e| e.0 == &*n.0) {
                Some(e) => e.1 == *n.1,
                None => n == o,
            })
        };
        if let Some(to) = states.of(from).and_then(|b| b.states.iter().copied().find(|&s| same(s))) {
            return to;
        }
        // One value the block lacks must not cost the others.
        out.iter().fold(from, |s, (k, v)| states.with(s, k, v).unwrap_or(s))
    }
    /// The entity's own turn: where it looks, hangs and how a display is turned. Its place is
    /// the caller's.
    pub fn entity(self, nbt: &mut Compound) {
        let id = nbt.text("id").unwrap_or_default().trim_start_matches("minecraft:").to_owned();
        for key in ["Facing", "facing"] {
            let Some(n) = nbt.number(key) else { continue };
            // Paintings count from the south, frames as the game's directions do.
            let flat = id == "painting";
            let d = if flat { [[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]][n as usize & 3] } else { [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]][(n as usize).min(5)] };
            let to = self.direction(d);
            let list: &[P] = if flat { &[[0, 0, 1], [-1, 0, 0], [0, 0, -1], [1, 0, 0]] } else { &[[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]] };
            if let Some(i) = list.iter().position(|v| *v == to) {
                nbt.put(key, Tag::Byte(i as i8));
            }
        }
        let display = id.ends_with("_display");
        if let Some(r) = nbt.numbers("Rotation").filter(|r| r.len() == 2) {
            let (yaw, pitch) = (r[0].to_radians(), r[1].to_radians());
            let looks = self.vector([-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]);
            if !display {
                let yaw = if looks[0].hypot(looks[2]) < 1e-6 { r[0] } else { (-looks[0]).atan2(looks[2]).to_degrees() };
                let pitch = (-looks[1]).clamp(-1.0, 1.0).asin().to_degrees();
                nbt.put("Rotation", Tag::List(vec![Tag::Float(yaw as f32), Tag::Float(pitch as f32)]));
            }
        }
        if display {
            self.display(nbt);
        }
    }
    /// Turns a display about its own place, whatever its form: the matrix takes the turn, so the
    /// yaw and pitch stay.
    fn display(self, nbt: &mut Compound) {
        use glam::{DMat3, DMat4, DQuat, DVec3};
        let numbers = |c: &Compound, k: &str| c.numbers(k);
        let own = match nbt.get("transformation") {
            Some(Tag::Compound(c)) => {
                let v = |k: &str, or: f64| numbers(c, k).filter(|v| v.len() == 3).map_or(DVec3::splat(or), |v| DVec3::new(v[0], v[1], v[2]));
                let q = |k: &str| {
                    if let Some(v) = numbers(c, k).filter(|v| v.len() == 4) {
                        return DQuat::from_xyzw(v[0], v[1], v[2], v[3]).normalize();
                    }
                    let Some(a) = c.compound(k) else { return DQuat::IDENTITY };
                    let axis = numbers(a, "axis").filter(|v| v.len() == 3).map_or(DVec3::Y, |v| DVec3::new(v[0], v[1], v[2]).normalize_or(DVec3::Y));
                    DQuat::from_axis_angle(axis, a.number("angle").unwrap_or(0.0))
                };
                DMat4::from_translation(v("translation", 0.0)) * DMat4::from_quat(q("left_rotation")) * DMat4::from_scale(v("scale", 1.0)) * DMat4::from_quat(q("right_rotation"))
            }
            _ => match nbt.numbers("transformation").filter(|v| v.len() == 16) {
                Some(v) => DMat4::from_cols_array(&std::array::from_fn(|i| v[i])).transpose(),
                None => DMat4::IDENTITY,
            },
        };
        let r = nbt.numbers("Rotation").filter(|r| r.len() == 2).unwrap_or(vec![0.0, 0.0]);
        // The game turns by -yaw round y, then by pitch round x, before the transformation.
        let looks = DMat3::from_rotation_y(-r[0].to_radians()) * DMat3::from_rotation_x(r[1].to_radians());
        let turn = DMat3::from_cols_array_2d(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|a| self.vector(a)));
        let m = DMat4::from_mat3(looks.transpose() * turn * looks) * own;
        let rows = m.transpose().to_cols_array();
        nbt.put("transformation", Tag::List(rows.iter().map(|v| Tag::Float(*v as f32)).collect()));
    }
}
fn s_of(states: &States, s: u32) -> &super::states::State {
    &states.states[s as usize]
}

/// A turn that remembers the states it has worked out.
pub struct Turner<'a> {
    pub turn: Turn,
    states: &'a States,
    known: HashMap<u32, u32>,
}
impl<'a> Turner<'a> {
    pub fn new(turn: Turn, states: &'a States) -> Self {
        Self { turn, states, known: HashMap::new() }
    }
    pub fn state(&mut self, s: u32) -> u32 {
        *self.known.entry(s).or_insert_with(|| self.turn.state(self.states, s))
    }
}

#[cfg(test)]
mod tests {
    use super::super::states::{Block, State, is};
    use super::*;
    /// A block with every combination of the given properties.
    fn block(id: &str, properties: &[(&str, &[&str])]) -> States {
        let mut all = vec![vec![]];
        for (k, values) in properties {
            all = all.iter().flat_map(|p: &Vec<_>| values.iter().map(move |v| [p.clone(), vec![((*k).into(), (*v).into())]].concat())).collect();
        }
        let states = all.into_iter().map(|properties| State { block: 0, properties, is: is::SOLID }).collect();
        States::new(states, vec![Block { id: format!("minecraft:{id}"), name: id.into(), default: 0, states: vec![], item: true }])
    }
    fn turned(s: &States, t: Turn, from: &str) -> String {
        let id = s.blocks[0].id.clone();
        let text = s.text(t.state(s, s.parse(&format!("{id}[{from}]")).unwrap()));
        text[id.len() + 1..text.len() - 1].to_owned()
    }
    const SIDES: &[&str] = &["north", "south", "west", "east"];
    #[test]
    fn states_turn_as_the_games_structures_do() {
        let y = Turn::quarter(1);
        let stairs = block("oak_stairs", &[("facing", SIDES), ("half", &["top", "bottom"]), ("shape", &["straight", "inner_left", "inner_right"])]);
        assert_eq!(turned(&stairs, y, "facing=north,half=top,shape=inner_left"), "facing=east,half=top,shape=inner_left");
        assert_eq!(turned(&stairs, Turn::flip(0), "facing=north,half=top,shape=inner_left"), "facing=north,half=top,shape=inner_right");
        assert_eq!(turned(&stairs, Turn::flip(1), "facing=north,half=top,shape=inner_left"), "facing=north,half=bottom,shape=inner_left");
        // Tilted, the full side and the full half change places.
        let tilted = turned(&stairs, Turn::quarter(0), "facing=north,half=bottom,shape=straight");
        assert!(["facing=south,half=bottom,shape=straight", "facing=north,half=top,shape=straight", "facing=north,half=bottom,shape=straight"].contains(&tilted.as_str()));
        let fence = block("oak_fence", &[("east", &["false", "true"]), ("north", &["false", "true"]), ("south", &["false", "true"]), ("west", &["false", "true"])]);
        assert_eq!(turned(&fence, y, "east=false,north=true,south=false,west=false"), "east=true,north=false,south=false,west=false");
        let rail = block("rail", &[("shape", &["north_south", "east_west", "ascending_east", "ascending_north", "ascending_south", "south_east", "south_west", "north_west", "north_east"])]);
        assert_eq!(turned(&rail, y, "shape=north_south"), "shape=east_west");
        assert_eq!(turned(&rail, y, "shape=ascending_north"), "shape=ascending_east");
        assert_eq!(turned(&rail, y, "shape=south_east"), "shape=south_west");
        let sign = block("oak_sign", &[("rotation", &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15"])]);
        assert_eq!(turned(&sign, y, "rotation=1"), "rotation=5");
        assert_eq!(turned(&sign, Turn::flip(0), "rotation=1"), "rotation=15");
        assert_eq!(turned(&sign, Turn::flip(2), "rotation=1"), "rotation=7");
        let lever = block("lever", &[("face", &["floor", "wall", "ceiling"]), ("facing", SIDES)]);
        assert_eq!(turned(&lever, Turn::flip(1), "face=floor,facing=east"), "face=ceiling,facing=east");
        let door = block("oak_door", &[("facing", SIDES), ("half", &["upper", "lower"]), ("hinge", &["left", "right"])]);
        assert_eq!(turned(&door, Turn::flip(2), "facing=north,half=upper,hinge=left"), "facing=south,half=upper,hinge=right");
        assert_eq!(turned(&door, Turn::flip(1), "facing=north,half=upper,hinge=left"), "facing=north,half=lower,hinge=left");
    }
    #[test]
    fn turns_add_up_and_come_back() {
        for axis in 0..3 {
            let q = Turn::quarter(axis);
            assert_eq!(Turn::quarters(axis, 4), Turn::NONE);
            assert_eq!(q.then(q.back()), Turn::NONE);
            assert!(!Turn::quarter(1).mirrors() && Turn::flip(0).mirrors() && Turn::flip(2).mirrors() && !Turn::flip(1).mirrors());
            let size = [3, 5, 7];
            let p = q.block([2, 0, 6], size);
            assert!((0..3).all(|i| (0..q.size(size)[i]).contains(&p[i])));
            assert_eq!(q.back().block(p, q.size(size)), [2, 0, 6]);
        }
        assert_eq!(Turn::nearest(glam::DMat3::from_rotation_y(-1.5)), Turn::quarter(1));
        assert_eq!(Turn::quarter(1).direction([0, 0, -1]), [1, 0, 0]);
    }
}
