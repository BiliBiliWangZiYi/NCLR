//! Things in the world around the player: the weather of each region (the idea of Dynamic Weather
//! for Wynncraft), boxes at gathering nodes, the player's own name and paths they recorded.
use crate::feeds::clean;
use mod_api::{WorldDepth, WorldQuad};

/// Where it often rains or storms: west, north, east, south, and how strong rain and thunder get.
const WET: [([i32; 4], [f32; 2]); 8] = [
    ([-2300, -5700, -1500, -5050], [0.9, 0.2]), // Olux swamp
    ([-1250, -1500, -400, -450], [1.0, 0.5]),   // Troms jungle
    ([-1050, -5450, -720, -5080], [0.7, 0.3]),  // Kander
    ([-2260, -1520, -2030, -1300], [0.8, 0.0]), // Frog bog
    ([800, -1160, 1260, -870], [0.6, 0.6]),     // Toxic wastes and Void Valley
    ([-200, -1100, 340, -640], [0.6, 0.0]),     // Nesaak, where it falls as snow
    ([-1900, -3250, -1200, -2500], [0.5, 0.1]), // Corkus
    ([900, -4930, 1200, -4700], [0.5, 0.0]),    // Swamp island
];
/// Seconds from one shower to the next.
const TURN: f64 = 600.0;

/// Rain and thunder at a place, 0 to 1. A shower comes and goes, and fades at a region's edge.
pub fn weather([x, z]: [f64; 2], seconds: f64) -> [f32; 2] {
    const EDGE: f64 = 60.0;
    let mut out = [0.0_f32; 2];
    for (i, ([west, north, east, south], strength)) in WET.iter().enumerate() {
        let inside = (x - f64::from(*west)).min(f64::from(*east) - x).min(z - f64::from(*north)).min(f64::from(*south) - z);
        let near = (inside / EDGE).clamp(0.0, 1.0);
        let wave = ((seconds / TURN + i as f64 * 0.37) * std::f64::consts::TAU).sin();
        let shower = (wave * 1.5 + 0.5).clamp(0.0, 1.0);
        for (out, most) in out.iter_mut().zip(strength) {
            *out = out.max((near * shower) as f32 * most);
        }
    }
    out
}

/// The profession a node's label asks for, and how far under the label the block lies.
pub fn node(label: &str) -> Option<(&'static str, i32)> {
    const KINDS: [(&str, &str, i32); 4] = [("Woodcutting Lv", "Axe", 0), ("Mining Lv", "Pickaxe", 1), ("Fishing Lv", "Rod", 1), ("Farming Lv", "Scythe", 2)];
    let line = clean(&label.replace('\n', " "));
    let (.., tool, down) = KINDS.iter().find(|(words, ..)| line.contains(words) && line.contains("Min:"))?;
    Some((tool, *down))
}

/// Whether the held tool, by its clean name, is for nodes of `tool`.
pub fn is_tool(name: &str, tool: &str) -> bool {
    name.rsplit_once(" T").is_some_and(|(kind, tier)| tier.parse::<u32>().is_ok() && kind.rsplit(' ').next() == Some(tool))
}

/// The edges of a block, seen from any side.
pub fn cube([x, y, z]: [i32; 3], colour: u32) -> Vec<WorldQuad> {
    let low = [x, y, z].map(f64::from);
    let mut out = Vec::new();
    for axis in 0..3 {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        for (da, db) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
            let mut from = low;
            // A little outside the block, or its own faces would cover the line.
            from[a] += da * 1.01 - 0.005;
            from[b] += db * 1.01 - 0.005;
            let mut to = from;
            to[axis] += 1.0;
            out.extend(line(from, to, 0.03, colour));
        }
    }
    out
}

/// Two crossed strips from one point to another.
pub fn line(from: [f64; 3], to: [f64; 3], wide: f64, colour: u32) -> Vec<WorldQuad> {
    let along: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let most = (0..3).max_by(|a, b| along[*a].abs().total_cmp(&along[*b].abs())).unwrap_or(0);
    let mut out = Vec::with_capacity(4);
    for side in (0..3).filter(|side| *side != most) {
        let moved = |at: [f64; 3], by: f64| std::array::from_fn(|i| at[i] + if i == side { by } else { 0.0 });
        let front = [moved(from, -wide / 2.0), moved(to, -wide / 2.0), moved(to, wide / 2.0), moved(from, wide / 2.0)];
        let back = [front[3], front[2], front[1], front[0]];
        out.extend([front, back].map(|corners| WorldQuad::new(corners, colour, WorldDepth::Tested)));
    }
    out
}

/// A way the player walked, to be shown again.
#[derive(Default)]
pub struct Paths {
    /// Name and points, in tenths of a block.
    saved: Vec<(String, Vec<[i32; 3]>)>,
    recording: Option<Vec<[i32; 3]>>,
    shown: Option<usize>,
    pub changed: bool,
}

impl Paths {
    /// Farther than this is a teleport.
    const JUMP: f64 = 30.0;
    const MOST: usize = 20_000;

    pub fn load(&mut self, text: &str) {
        let point = |part: &str| {
            let mut numbers = part.split(',').map(|n| n.parse::<i32>().ok());
            Some([numbers.next()??, numbers.next()??, numbers.next()??])
        };
        let path = |line: &str| line.split_once('\t').map(|(name, points)| (name.to_owned(), points.split(' ').filter_map(point).collect()));
        self.saved = text.lines().filter_map(path).collect();
    }

    pub fn save(&self) -> String {
        let point = |[x, y, z]: &[i32; 3]| format!("{x},{y},{z}");
        self.saved.iter().map(|(name, points)| format!("{name}\t{}\n", points.iter().map(point).collect::<Vec<_>>().join(" "))).collect()
    }

    pub fn walked(&mut self, at: [f64; 3]) {
        const STEP: f64 = 1.5;
        let Some(points) = &mut self.recording else { return };
        let last = points.last().map(|last| last.map(|n| f64::from(n) / 10.0));
        if points.len() < Self::MOST && last.is_none_or(|last| crate::world::apart(last, at) >= STEP * STEP) {
            points.push(at.map(|n| (n * 10.0).round() as i32));
        }
    }

    /// Answers `/wynntils path ...`.
    pub fn order(&mut self, order: &str) -> String {
        let (verb, name) = order.trim().split_once(' ').unwrap_or((order.trim(), ""));
        let name: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
        let place = self.saved.iter().position(|(old, _)| old.eq_ignore_ascii_case(&name));
        match (verb, place) {
            ("record", _) => {
                self.recording = Some(Vec::new());
                "Recording your path: /wynntils path save <name> when done".to_owned()
            }
            ("save", _) if !name.is_empty() => {
                let Some(points) = self.recording.take_if(|points| points.len() > 1) else { return "Nothing is recorded yet: /wynntils path record".to_owned() };
                let answer = format!("Path \"{name}\" saved with {} points", points.len());
                self.saved.retain(|(old, _)| !old.eq_ignore_ascii_case(&name));
                self.saved.push((name, points));
                (self.shown, self.changed) = (Some(self.saved.len() - 1), true);
                answer
            }
            ("show", Some(place)) => {
                self.shown = Some(place);
                format!("Showing \"{}\"", self.saved[place].0)
            }
            ("hide", _) => {
                (self.shown, self.recording) = (None, None);
                "No path is shown or recorded".to_owned()
            }
            ("delete", Some(place)) => {
                let (name, _) = self.saved.remove(place);
                (self.shown, self.changed) = (None, true);
                format!("Path \"{name}\" deleted")
            }
            ("show" | "delete", None) if !name.is_empty() => format!("No path is called \"{name}\""),
            _ => {
                let names: Vec<&str> = self.saved.iter().map(|(name, _)| name.as_str()).collect();
                let names = if names.is_empty() { "none".to_owned() } else { names.join(", ") };
                format!("/wynntils path record, save <name>, show <name>, hide, delete <name>. Saved: {names}")
            }
        }
    }

    /// The part of the shown path near the player.
    pub fn quads(&self, eye: [f64; 3]) -> Vec<WorldQuad> {
        const REACH: f64 = 64.0;
        let points = self.recording.as_ref().or_else(|| Some(&self.saved.get(self.shown?)?.1));
        let colour = if self.recording.is_some() { 0xC0FF_6060 } else { 0xC040_D0FF };
        let place = |point: &[i32; 3]| point.map(|n| f64::from(n) / 10.0 + 0.0);
        let near = |points: &[[i32; 3]]| {
            let [mut from, mut to] = [place(&points[0]), place(&points[1])];
            let shown = crate::world::apart(from, eye) < REACH * REACH && crate::world::apart(from, to) < Self::JUMP * Self::JUMP;
            (from[1], to[1]) = (from[1] + 0.15, to[1] + 0.15);
            shown.then(|| line(from, to, 0.12, colour))
        };
        points.into_iter().flat_map(|points| points.windows(2).filter_map(near)).flatten().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_rains_only_in_wet_regions_and_not_always() {
        let most = |at: [f64; 2]| (0..60).map(|i| weather(at, f64::from(i) * 10.0)[0]).fold(0.0, f32::max);
        let least = (0..60).map(|i| weather([-900.0, -900.0], f64::from(i) * 10.0)[0]).fold(1.0, f32::min);
        assert_eq!(most([-900.0, -900.0]), 1.0);
        assert_eq!((most([1300.0, -1900.0]), least), (0.0, 0.0));
        assert!(most([-1240.0, -900.0]) < 0.3, "fades at the edge");
    }

    #[test]
    fn nodes_and_tools_match() {
        assert_eq!(node("§fOak\n§a✔ §fⒸ §7Woodcutting Lv. Min: §f1\n§8Left-Click"), Some(("Axe", 0)));
        assert_eq!(node("§6Copper\n§c✖ §fⒷ §7Mining Lv. Min: §f1\n"), Some(("Pickaxe", 1)));
        assert_eq!(node("Detlas"), None);
        assert!(is_tool("Gert Pickaxe T12", "Pickaxe") && !is_tool("Gert Pickaxe T12", "Axe") && !is_tool("Battle Axe", "Axe"));
    }

    #[test]
    fn a_path_is_recorded_saved_and_shown() {
        let mut paths = Paths::default();
        assert!(paths.order("save a").starts_with("Nothing"));
        paths.order("record");
        for x in 0..10 {
            paths.walked([f64::from(x), 64.0, 0.0]);
        }
        paths.walked([500.0, 64.0, 0.0]);
        assert_eq!(paths.order("save My Run"), "Path \"My Run\" saved with 6 points");
        assert!(paths.changed);
        let mut again = Paths::default();
        again.load(&paths.save());
        assert_eq!(again.saved, paths.saved);
        assert!(again.quads([0.0; 3]).is_empty());
        again.order("show my run");
        // Four stretches; the teleport is none.
        assert_eq!(again.quads([0.0, 64.0, 0.0]).len(), 4 * 4);
        assert_eq!(again.quads([50.0, 64.0, 0.0]).len(), 4 * 4, "seen from afar");
        assert!(again.quads([90.0, 64.0, 0.0]).is_empty());
        again.order("delete my run");
        assert_eq!(again.save(), "");
    }
}
