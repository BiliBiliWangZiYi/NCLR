// Dreams Menu for Horizon (unofficial port). Original mod by MrDmCreeepeR. All Rights Reserved. See LICENSE.
//! Where a skin's eyes, brows and mouth are, as the original keeps it in `config/dreamsmenu/faces`.
use super::color::{from_hex, hex};
use crate::{config::{entries, pieces, string}, skins::{self, Kind}};
use std::path::PathBuf;

/// A skin's face is this many pixels wide and high.
pub const SIZE: i32 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, [x, y]: [i32; 2]) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }

    /// Its pixels, row by row.
    pub fn cells(self) -> impl Iterator<Item = [i32; 2]> {
        (self.y..self.y + self.h).flat_map(move |y| (self.x..self.x + self.w).map(move |x| [x, y]))
    }

    /// As it is on a face `k` times as big, and not beyond this one's edges.
    fn scaled(self, k: f32) -> Self {
        let round = |v: i32| (v as f32 * k + 0.5).floor() as i32;
        let (x, y) = (round(self.x).clamp(0, SIZE - 1), round(self.y).clamp(0, SIZE - 1));
        Self { x, y, w: round(self.w).clamp(1, SIZE - x), h: round(self.h).clamp(1, SIZE - y) }
    }
}

/// The parts, and their names in the original's files and texts.
pub const LEFT_EYE: usize = 0;
pub const RIGHT_EYE: usize = 1;
pub const LEFT_BROW: usize = 2;
pub const RIGHT_BROW: usize = 3;
pub const MOUTH: usize = 4;
pub const NAMES: [&str; 5] = ["left_eye", "right_eye", "left_brow", "right_brow", "mouth"];

pub const BROW: usize = 0;
pub const WHITE: usize = 1;
pub const PUPIL: usize = 2;
const COLOR_NAMES: [&str; 3] = ["brow_color", "eye_white_color", "pupil_color"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brows {
    /// Where the rig says.
    Zone,
    /// Looked for above the eyes, and drawn if there are none.
    Auto,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hat {
    /// What it covers of the eyes, brows and mouth moves with them.
    Merge,
    Hide,
    Keep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    Vertical,
    Horizontal,
    Both,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Rig {
    pub zones: [Rect; 5],
    /// The pixels of a brow that isn't a plain rectangle.
    pub masks: [Option<Vec<[i32; 2]>>; 2],
    pub brows: Brows,
    pub hat: Hat,
    pub opens: Opens,
    /// Colours to use in place of the skin's own: `BROW`, `WHITE` and `PUPIL`.
    pub colors: [Option<[u8; 3]>; 3],
}

impl Default for Rig {
    fn default() -> Self {
        Self {
            zones: [Rect::new(1, 4, 2, 1), Rect::new(5, 4, 2, 1), Rect::new(1, 3, 2, 1), Rect::new(5, 3, 2, 1), Rect::new(3, 6, 2, 1)],
            masks: [None, None],
            brows: Brows::Auto,
            hat: Hat::Merge,
            opens: Opens::Both,
            colors: [None; 3],
        }
    }
}

impl Rig {
    pub fn covers(&self, part: usize, at: [i32; 2]) -> bool {
        self.zones[part].contains(at) && self.mask(part).is_none_or(|m| m.contains(&at))
    }

    pub fn mask(&self, part: usize) -> Option<&Vec<[i32; 2]>> {
        self.masks.get(part.checked_sub(LEFT_BROW)?)?.as_ref()
    }

    /// A part's pixels, row by row.
    pub fn cells(&self, part: usize) -> Vec<[i32; 2]> {
        self.zones[part].cells().filter(|&at| self.covers(part, at)).collect()
    }

    /// This rig with a part on other pixels; only a brow can be anything but a rectangle.
    pub fn with_cells(&self, part: usize, cells: Vec<[i32; 2]>) -> Self {
        let mut out = self.clone();
        let span = |axis: usize| Some((cells.iter().map(|c| c[axis]).min()?, cells.iter().map(|c| c[axis]).max()?));
        let (Some((left, right)), Some((top, bottom))) = (span(0), span(1)) else { return out };
        let zone = Rect::new(left, top, right - left + 1, bottom - top + 1);
        out.zones[part] = zone;
        if is_brow(part) {
            let on: Vec<_> = zone.cells().filter(|at| cells.contains(at)).collect();
            out.masks[part - LEFT_BROW] = (on.len() as i32 != zone.w * zone.h).then_some(on);
        }
        out
    }

    /// Whether a part that moves is there. Brows count only where the rig itself says they are.
    pub fn any_covers(&self, at: [i32; 2]) -> bool {
        (0..NAMES.len()).any(|p| (!is_brow(p) || self.brows == Brows::Zone) && self.covers(p, at))
    }

    /// As the original writes it.
    fn text(&self) -> String {
        let brows = match self.brows {
            Brows::Zone => "zone",
            Brows::Auto => "auto",
            Brows::None => "none",
        };
        let opens = match self.opens {
            Opens::Vertical => "vertical",
            Opens::Horizontal => "horizontal",
            Opens::Both => "both",
        };
        let hat = match self.hat {
            Hat::Merge => "merge",
            Hat::Hide => "hide",
            Hat::Keep => "keep",
        };
        let mut lines = vec![format!("\"size\": {SIZE}")];
        lines.extend([("brows", brows), ("mouth_open", opens), ("hat_face", hat)].map(|(key, word)| format!("\"{key}\": \"{word}\"")));
        let colors = COLOR_NAMES.iter().zip(self.colors);
        lines.extend(colors.filter_map(|(key, color)| Some(format!("\"{key}\": \"{}\"", hex(color?)))));
        for (part, name) in NAMES.into_iter().enumerate() {
            let zone @ Rect { x, y, w, h } = self.zones[part];
            lines.push(format!("\"{name}\": [{x}, {y}, {w}, {h}]"));
            if self.mask(part).is_some() {
                let row = |y: i32| -> String { (zone.x..zone.x + w).map(|x| if self.covers(part, [x, y]) { '#' } else { '.' }).collect() };
                let rows: Vec<_> = (y..y + h).map(|y| format!("\"{}\"", row(y))).collect();
                lines.push(format!("\"{name}_pixels\": [{}]", rows.join(", ")));
            }
        }
        format!("{{\n  {}\n}}\n", lines.join(",\n  "))
    }

    fn parse(text: &str) -> Option<Self> {
        let fields = entries(text.trim_start_matches('\u{feff}'))?;
        let value = |key: &str| fields.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str());
        let word = |key: &str| value(key).map(|v| string(v).to_lowercase()).unwrap_or_default();
        let size: i32 = value("size").and_then(|v| v.parse().ok()).filter(|s| (1..=1024).contains(s)).unwrap_or(SIZE);
        let k = SIZE as f32 / size as f32;
        let mut rig = Self {
            brows: match word("brows").as_str() {
                "zone" => Brows::Zone,
                "none" => Brows::None,
                _ => Brows::Auto,
            },
            hat: match word("hat_face").as_str() {
                "hide" => Hat::Hide,
                "keep" => Hat::Keep,
                _ => Hat::Merge,
            },
            opens: match word("mouth_open").as_str() {
                "vertical" => Opens::Vertical,
                "horizontal" => Opens::Horizontal,
                _ => Opens::Both,
            },
            colors: COLOR_NAMES.map(|name| from_hex(&word(name))),
            ..Self::default()
        };
        for (part, name) in NAMES.into_iter().enumerate() {
            let numbers = value(name).and_then(|v| pieces(v, ['[', ']'])).unwrap_or_default();
            let numbers: Vec<i32> = numbers.iter().filter_map(|n| n.parse().ok()).filter(|n| (0..=1024).contains(n)).collect();
            let [x, y, w, h] = numbers[..] else { continue };
            let there = Rect::new(x, y, w.max(1), h.max(1));
            rig.zones[part] = there.scaled(k);
            if let Some(rows) = value(&format!("{name}_pixels")).filter(|_| is_brow(part)).and_then(|v| pieces(v, ['[', ']'])) {
                let rows: Vec<String> = rows.into_iter().map(string).collect();
                rig.masks[part - LEFT_BROW] = mask(&rows, there, rig.zones[part], k);
            }
        }
        Some(rig)
    }
}

/// The pixels of `here` drawn as `#` in `rows`, which show `there` on a face `1 / k` times as big.
fn mask(rows: &[String], there: Rect, here: Rect, k: f32) -> Option<Vec<[i32; 2]>> {
    if rows.len() as i32 != there.h || rows.iter().any(|r| r.len() as i32 != there.w) {
        return None;
    }
    let from = |v: i32, start: i32, size: i32| (((v as f32 + 0.5) / k).floor() as i32 - start).clamp(0, size - 1) as usize;
    let is_on = |[x, y]: &[i32; 2]| rows[from(*y, there.y, there.h)].as_bytes()[from(*x, there.x, there.w)] == b'#';
    let on: Vec<_> = here.cells().filter(is_on).collect();
    (!on.is_empty() && on.len() as i32 != here.w * here.h).then_some(on)
}

pub fn is_brow(part: usize) -> bool {
    matches!(part, LEFT_BROW | RIGHT_BROW)
}

/// The name the original keeps the worn skin's rig under.
pub fn key(own_name: &str) -> String {
    let choice = skins::current();
    let name = match choice.kind {
        Kind::File if skins::looks().is_some() => format!("file_{}", choice.value.chars().take(16).collect::<String>()),
        Kind::Player if skins::looks().is_some() => format!("player_{}", choice.value),
        _ => format!("own_{own_name}"),
    };
    let plain = |c: char| if c.is_ascii_alphanumeric() || "_-".contains(c) { c.to_ascii_lowercase() } else { '_' };
    name.chars().map(plain).take(64).collect()
}

fn file(key: &str) -> Option<PathBuf> {
    skins::folder().map(|folder| folder.join("faces").join(format!("{key}.json")))
}

/// The rig kept under a name.
pub fn load(key: &str) -> Rig {
    let file = file(key);
    let Some(text) = file.as_ref().and_then(|f| std::fs::read_to_string(f).ok()) else { return Rig::default() };
    Rig::parse(&text).unwrap_or_else(|| {
        eprintln!("dreamsmenu: the face in {file:?} can't be read");
        Rig::default()
    })
}

/// Keeps a rig; whether that worked.
pub fn save(key: &str, rig: &Rig) -> bool {
    let Some(file) = file(key) else { return false };
    let folder = file.parent().map_or(Ok(()), std::fs::create_dir_all);
    let result = folder.and_then(|()| std::fs::write(&file, rig.text()));
    if let Err(e) = &result {
        eprintln!("dreamsmenu: the face can't be saved to {file:?}: {e}");
    }
    result.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_original_files() {
        let text = "{\n  \"size\": 8,\n  \"brows\": \"zone\",\n  \"mouth_open\": \"vertical\",\n  \"hat_face\": \"keep\",\n  \"pupil_color\": \"#102030\",\n  \"left_eye\": [\n    0,\n    3,\n    2,\n    2\n  ],\n  \"left_brow\": [1, 2, 2, 2],\n  \"left_brow_pixels\": [\"##\", \".#\"]\n}";
        let rig = Rig::parse(text).unwrap();
        assert_eq!((rig.brows, rig.opens, rig.hat), (Brows::Zone, Opens::Vertical, Hat::Keep));
        assert_eq!(rig.colors[PUPIL], Some([0x10, 0x20, 0x30]));
        assert_eq!(rig.zones[LEFT_EYE], Rect::new(0, 3, 2, 2));
        assert_eq!(rig.zones[MOUTH], Rig::default().zones[MOUTH]);
        assert!(rig.covers(LEFT_BROW, [1, 2]) && !rig.covers(LEFT_BROW, [1, 3]) && rig.covers(LEFT_BROW, [2, 3]));
    }

    #[test]
    fn reads_what_it_writes() {
        let plain = Rig::default();
        assert_eq!(Rig::parse(&plain.text()), Some(plain.clone()));
        let brows = plain.with_cells(LEFT_BROW, vec![[0, 2], [1, 2], [2, 3]]);
        let rig = Rig { brows: Brows::Zone, hat: Hat::Hide, opens: Opens::Horizontal, colors: [Some([1, 2, 250]), None, Some([0; 3])], ..brows };
        assert_eq!(rig.zones[LEFT_BROW], Rect::new(0, 2, 3, 2));
        assert_eq!(Rig::parse(&rig.text()), Some(rig));
    }

    #[test]
    fn shrinks_a_bigger_face_and_keeps_zones_on_it() {
        let rig = Rig::parse("{\"size\": 16, \"left_eye\": [2, 8, 4, 2], \"mouth\": [14, 14, 9, 9]}").unwrap();
        assert_eq!(rig.zones[LEFT_EYE], Rect::new(1, 4, 2, 1));
        assert_eq!(rig.zones[MOUTH], Rect::new(7, 7, 1, 1));
        assert_eq!(Rig::parse("nonsense"), None);
    }
}
