//! What a pickaxe does to a block: the cracks shown as fast as the server breaks it, the spot of
//! Precision Mining and the streak of Flowstate.

type Block = [i32; 3];

/// How hard the blocks of the mines are, by a part of their name; the first that fits.
const STRENGTHS: [(&str, f64); 33] = [
    ("red_stained_glass", 2300.0),
    ("light_blue_stained_glass", 3000.0),
    ("orange_stained_glass", 3000.0),
    ("lime_stained_glass", 3000.0),
    ("purple_stained_glass", 3000.0),
    ("white_stained_glass", 3000.0),
    ("yellow_stained_glass", 3800.0),
    ("pink_stained_glass", 4800.0),
    ("black_stained_glass", 5200.0),
    ("brown_stained_glass", 5200.0),
    ("green_stained_glass", 5200.0),
    ("blue_stained_glass", 5200.0),
    ("gray_wool", 500.0),
    ("cyan_terracotta", 500.0),
    ("prismarine", 800.0),
    ("light_blue_wool", 1500.0),
    ("polished_diorite", 2000.0),
    ("packed_ice", 6000.0),
    ("obsidian", 500.0),
    ("sponge", 500.0),
    ("coal_block", 600.0),
    ("iron_block", 600.0),
    ("gold_block", 600.0),
    ("lapis_block", 600.0),
    ("redstone_block", 600.0),
    ("emerald_block", 600.0),
    ("diamond_block", 600.0),
    ("quartz_block", 600.0),
    ("brown_terracotta", 5600.0),
    ("red_sandstone", 5600.0),
    ("clay", 5600.0),
    ("end_stone", 30.0),
    ("_ore", 30.0),
];
/// The name of a block, without what it is like: "minecraft:red_stained_glass_pane[east=true]".
pub fn name(state: &str) -> &str {
    let state = state.split('[').next().unwrap_or(state);
    state.strip_prefix("minecraft:").unwrap_or(state)
}
pub fn strength(name: &str) -> Option<f64> {
    STRENGTHS.iter().find(|s| name.contains(s.0)).map(|s| s.1)
}
/// How many milliseconds a block of this strength takes at this Mining Speed.
pub fn takes(strength: f64, speed: f64) -> f64 {
    let ticks = if speed > strength * 60.0 { 1.0 } else { (strength * 30.0 / speed).round().max(4.0) };
    ticks * 50.0
}
/// "Mining Speed: ⸕1,234"
pub fn speed(line: &str) -> Option<f64> {
    let rest = line.trim().strip_prefix("Mining Speed:")?;
    rest.chars().filter(char::is_ascii_digit).collect::<String>().parse().ok().filter(|n| *n > 0.0)
}

/// The block being mined.
#[derive(Default)]
pub struct Dig {
    now: Option<(Block, String, u64)>,
    stage: i32,
    /// How long the last ones of each kind took.
    took: Vec<(String, f64)>,
    /// The last one broken, and when.
    broke: Option<(Block, u64)>,
}
impl Dig {
    pub fn clear(&mut self) {
        (self.now, self.stage) = (None, -1);
    }
    pub fn at(&self) -> Option<Block> {
        self.now.as_ref().map(|n| n.0)
    }
    /// The player holds the button on the block `target`, or on none: what cracks to show, where,
    /// the ones to take away first.
    pub fn step(&mut self, target: Option<(Block, &str)>, speed: Option<f64>, now: u64) -> Vec<(Block, i32)> {
        let mut out = Vec::new();
        if self.now.as_ref().map(|n| (n.0, n.1.as_str())) != target {
            if let Some((at, ..)) = self.now.take() {
                out.push((at, -1));
            }
            self.stage = -1;
            self.now = target.map(|(at, name)| (at, name.to_owned(), now));
        }
        let Some((at, name, from)) = &self.now else { return out };
        // What it took last tells more than the speed: abilities and buffs count in it.
        let seen = self.took.iter().find(|t| t.0 == *name).map(|t| t.1);
        let Some(whole) = seen.or_else(|| Some(takes(strength(name)?, speed?))) else { return out };
        let stage = ((now.saturating_sub(*from)) as f64 / whole * 10.0) as i32 - 1;
        let stage = stage.clamp(-1, 9);
        if stage != self.stage {
            self.stage = stage;
            out.push((*at, stage));
        }
        out
    }
    /// The block at `at` is another now: true when the player broke it.
    pub fn changed(&mut self, at: Block, now: u64) -> bool {
        if self.broke.is_some_and(|b| b.0 == at && now.saturating_sub(b.1) < 400) {
            return false;
        }
        let Some((_, name, from)) = self.now.as_ref().filter(|n| n.0 == at) else { return false };
        let took = now.saturating_sub(*from) as f64;
        if (50.0..20_000.0).contains(&took) {
            match self.took.iter_mut().find(|t| t.0 == *name) {
                Some(last) => last.1 = last.1 * 0.5 + took * 0.5,
                None => self.took.push((name.clone(), took)),
            }
        }
        self.broke = Some((at, now));
        true
    }
    /// Another tool, another speed.
    pub fn forget(&mut self) {
        self.took.clear();
    }
}

/// Flowstate: a streak of blocks, each soon after the last.
#[derive(Default)]
pub struct Flow {
    streak: i64,
    last: u64,
}
const LASTS: u64 = 10_000;
impl Flow {
    pub fn broke(&mut self, now: u64) {
        self.streak = if now.saturating_sub(self.last) < LASTS { self.streak + 1 } else { 1 };
        self.last = now;
    }
    /// Its block, for an enchantment of `level`.
    pub fn lines(&self, level: i64, now: u64) -> Vec<String> {
        let past = now.saturating_sub(self.last);
        if level == 0 || self.streak == 0 || past >= LASTS {
            return Vec::new();
        }
        let left = format!("{:.1}", (LASTS - past) as f64 / 1000.0).replace('.', ",");
        let full = if self.streak >= 200 { "§a" } else { "§b" };
        vec![format!("§9§lFlowstate §7({left}s)"), format!("§7Streak: {full}{} §7| §6+{} Mining Speed", self.streak, self.streak.min(200) * level)]
    }
}