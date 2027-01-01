//! Every weapon, armour piece, accessory and tome with its full stats, and what a set of them adds up
//! to. The sums follow WynnExtras' build calculator (GPL-3.0).
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// `name kind tier level needs health defences hits speed slots majors stats`; made by
/// tools/make_gear.py.
static TABLE: &str = crate::table_gear::DATA;
pub const SKILLS: [&str; 5] = ["Strength", "Dexterity", "Intelligence", "Defence", "Agility"];
pub const ELEMENTS: [&str; 5] = ["Earth", "Thunder", "Water", "Fire", "Air"];
const SPEEDS: [(&str, f64); 7] =
    [("super slow", 0.51), ("very slow", 0.83), ("slow", 1.5), ("normal", 2.05), ("fast", 2.5), ("very fast", 3.1), ("super fast", 4.3)];
pub const HIGHEST: i32 = 121;

pub struct Gear {
    pub name: &'static str,
    pub kind: &'static str,
    pub tier: &'static str,
    pub level: i32,
    cells: [&'static str; 8],
}

fn list<const N: usize>(text: &str) -> [i32; N] {
    let mut out = [0; N];
    for (slot, n) in out.iter_mut().zip(text.split(',')) {
        *slot = n.parse().unwrap_or(0);
    }
    out
}

pub fn all() -> &'static [Gear] {
    static ALL: OnceLock<Vec<Gear>> = OnceLock::new();
    ALL.get_or_init(|| {
        let row = |line: &'static str| {
            let mut cells = line.split('\t');
            let mut next = || cells.next();
            Some(Gear {
                name: next()?,
                kind: next()?,
                tier: next()?,
                level: next()?.parse().ok()?,
                cells: [next()?, next()?, next()?, next()?, next()?, next()?, next()?, next()?],
            })
        };
        TABLE.lines().filter_map(row).collect()
    })
}

impl Gear {
    pub fn slots(&self) -> u8 {
        self.cells[5].parse().unwrap_or(0)
    }
    pub fn needs(&self) -> [i32; 5] {
        list(self.cells[0])
    }
    fn health(&self) -> i32 {
        self.cells[1].parse().unwrap_or(0)
    }
    fn defences(&self) -> [i32; 5] {
        list(self.cells[2])
    }
    /// Neutral first, then the elements.
    fn hits(&self) -> [[f64; 2]; 6] {
        let mut out = [[0.0; 2]; 6];
        for (slot, range) in out.iter_mut().zip(self.cells[3].split(',')) {
            if let Some((low, high)) = range.split_once(':') {
                *slot = [low.parse().unwrap_or(0.0), high.parse().unwrap_or(0.0)];
            }
        }
        out
    }
    fn speed(&self) -> Option<usize> {
        self.cells[4].parse().ok().filter(|speed| *speed < SPEEDS.len())
    }
    pub fn majors(&self) -> &'static str {
        self.cells[6]
    }
    /// Each stat with its worst and best roll.
    pub fn stats(&self) -> impl Iterator<Item = (&'static str, [i32; 2])> + use<> {
        self.cells[7].split(',').filter_map(|stat| {
            let mut parts = stat.rsplitn(3, ':');
            let (best, worst) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
            Some((parts.next()?, [worst, best]))
        })
    }
    pub fn is_weapon(&self) -> bool {
        self.speed().is_some()
    }
    /// Tomes ask for no skill points and count before all other gear.
    pub fn is_tome(&self) -> bool {
        self.kind.ends_with("_tome")
    }
    /// Skill points it gives.
    fn gives(&self) -> [i32; 5] {
        let mut out = [0; 5];
        for (name, [_, best]) in self.stats() {
            if let Some(skill) = SKILLS.iter().position(|skill| *skill == name) {
                out[skill] += best;
            }
        }
        out
    }

    pub fn lines(&self) -> Vec<String> {
        let mut out = vec![format!("{} {}, level {}", self.tier, self.kind.replace('_', " "), self.level)];
        if let Some(speed) = self.speed() {
            out.push(format!("Attack speed: {}", SPEEDS[speed].0));
        }
        for (i, [low, high]) in self.hits().into_iter().enumerate().filter(|(_, hit)| hit[1] > 0.0) {
            out.push(format!("{} hit: {low}-{high}", if i == 0 { "Neutral" } else { ELEMENTS[i - 1] }));
        }
        if self.health() != 0 {
            out.push(format!("Health: {:+}", self.health()));
        }
        let named = |out: &mut Vec<String>, names: [&str; 5], values: [i32; 5], what: &str| {
            out.extend(names.iter().zip(values).filter(|(_, n)| *n != 0).map(|(name, n)| format!("{name}{what}: {n}")));
        };
        named(&mut out, ELEMENTS, self.defences(), " defence");
        named(&mut out, SKILLS, self.needs(), " needed");
        out.extend(self.stats().map(|(name, range)| rolled(name, range)));
        if self.cells[5] != "0" {
            out.push(format!("Powder slots: {}", self.cells[5]));
        }
        out.extend(self.majors().split(',').filter(|major| !major.is_empty()).map(|major| format!("Major: {major}")));
        out
    }
}

/// `Walk Speed: +5% to +12%`
pub fn rolled(name: &str, [low, high]: [i32; 2]) -> String {
    let (name, unit) = name.strip_suffix(" %").map_or((name, ""), |name| (name, "%"));
    if low == high { format!("{name}: {low:+}{unit}") } else { format!("{name}: {low:+}{unit} to {high:+}{unit}") }
}

/// The share a skill's points give, 0.0 to 0.81.
fn share(points: i32) -> f64 {
    const RATIO: f64 = 0.9908;
    RATIO / (1.0 - RATIO) * (1.0 - RATIO.powi(points.clamp(0, 150))) / 100.0
}

pub fn points_at(level: i32) -> i32 {
    ((level - 1) * 2).clamp(0, 200)
}

/// The fewest points to put into each skill so all of `worn` can be put on in some order, the
/// weapon last.
fn least(worn: &[&Gear]) -> [i32; 5] {
    struct Search<'a> {
        items: Vec<(&'a Gear, [i32; 5], [i32; 5])>,
        weapon: [i32; 5],
        best: Option<(i32, [i32; 5])>,
        seen: BTreeMap<u32, Vec<[i32; 5]>>,
    }
    impl Search<'_> {
        /// Raises `spent` until each worn item's needs are met without its own points.
        fn meet(&self, worn: u32, given: [i32; 5], spent: &mut [i32; 5]) {
            for (_, (_, needs, gives)) in self.items.iter().enumerate().filter(|(i, _)| worn & 1 << i != 0) {
                for skill in 0..5 {
                    if needs[skill] > 0 {
                        spent[skill] = spent[skill].max(needs[skill] - (given[skill] - gives[skill]));
                    }
                }
            }
        }
        fn step(&mut self, worn: u32, given: [i32; 5], spent: [i32; 5]) {
            let total: i32 = spent.iter().sum();
            if self.best.is_some_and(|(best, _)| total >= best) {
                return;
            }
            let known = self.seen.entry(worn).or_default();
            if known.iter().any(|old| old.iter().zip(&spent).all(|(a, b)| a <= b)) {
                return;
            }
            known.push(spent);
            if worn + 1 == 1 << self.items.len() {
                let mut spent = spent;
                for skill in 0..5 {
                    if self.weapon[skill] > 0 {
                        spent[skill] = spent[skill].max(self.weapon[skill] - given[skill]);
                    }
                }
                let total = spent.iter().sum();
                if self.best.is_none_or(|(best, _)| total < best) {
                    self.best = Some((total, spent));
                }
                return;
            }
            for i in (0..self.items.len()).filter(|i| worn & 1 << i == 0) {
                let (_, needs, gives) = self.items[i];
                let mut spent = spent;
                for skill in 0..5 {
                    if needs[skill] > 0 {
                        spent[skill] = spent[skill].max(needs[skill] - given[skill]);
                    }
                }
                let given = std::array::from_fn(|skill| given[skill] + gives[skill]);
                self.meet(worn | 1 << i, given, &mut spent);
                self.step(worn | 1 << i, given, spent);
            }
        }
    }
    let mut given = [0; 5];
    for tome in worn.iter().filter(|g| g.is_tome()) {
        given = std::array::from_fn(|skill| given[skill] + tome.gives()[skill]);
    }
    let items = worn.iter().filter(|g| !g.is_weapon() && !g.is_tome()).map(|g| (*g, g.needs(), g.gives())).collect();
    let weapon = worn.iter().find(|g| g.is_weapon()).map_or([0; 5], |g| g.needs());
    let mut search = Search { items, weapon, best: None, seen: BTreeMap::new() };
    search.step(0, given, [0; 5]);
    search.best.map_or([0; 5], |(_, spent)| spent)
}

#[derive(Default)]
pub struct Sums {
    /// Points the player must put in, by skill.
    pub least: [i32; 5],
    /// Points with all gear on.
    pub skills: [i32; 5],
    pub spent: i32,
    pub lines: Vec<String>,
    pub stats: Vec<String>,
    pub trouble: Option<String>,
}

/// What `worn` adds up to with every stat at its best roll and no powders. `put` are the points
/// the player wants in each skill; what the gear needs counts at least.
pub fn sums(worn: &[&Gear], level: i32, put: [i32; 5]) -> Sums {
    let least = least(worn);
    let spent: [i32; 5] = std::array::from_fn(|i| put[i].max(least[i]));
    let mut stats: BTreeMap<&str, i32> = BTreeMap::new();
    let mut skills = spent;
    let mut health = level * 5 + 5;
    let mut defences = [0; 5];
    for gear in worn {
        health += gear.health();
        for (sum, more) in defences.iter_mut().zip(gear.defences()) {
            *sum += more;
        }
        for (sum, more) in skills.iter_mut().zip(gear.gives()) {
            *sum += more;
        }
        for (name, [_, best]) in gear.stats() {
            *stats.entry(name).or_default() += best;
        }
    }
    let get = |name: &str| stats.get(name).copied().unwrap_or(0);
    let health = (health + get("Health")).max(5);
    let weapon = worn.iter().find(|g| g.is_weapon());

    let class = match weapon.map(|w| w.kind) {
        Some("relik") => 0.6,
        Some("bow") => 0.7,
        Some("wand") => 0.8,
        _ => 1.0,
    };
    let (defence, agility) = (share(skills[3]) * 0.867, share(skills[4]) * 0.951);
    let taken = (0.1 * agility + (1.0 - agility) * (1.0 - defence)) * (2.0 - class);
    let regen = f64::from(get("Health Regen"));
    let regen = regen * (1.0 + f64::from(get("Health Regen %")) / 100.0 * regen.signum());
    let whole = |n: f64| crate::feeds::short(n.round());
    let mut lines = vec![
        format!("Health: {}", whole(f64::from(health))),
        format!("Effective health: {}", whole(f64::from(health) / taken.max(0.0001))),
        format!("Health regen: {}", whole(regen)),
    ];
    for (i, name) in ELEMENTS.iter().enumerate() {
        let percent = f64::from(get(&format!("{name} Defence %")) + get("Elemental Defence %")) / 100.0;
        let raw = f64::from(defences[i]);
        if raw != 0.0 {
            lines.push(format!("{name} defence: {:.0}", raw + raw.abs() * percent));
        }
    }
    if let Some((weapon, speed)) = weapon.and_then(|w| Some((w, w.speed()?))) {
        let faster = (speed as i32 + get("Attack Speed")).clamp(0, 6) as usize;
        let crit = share(skills[1]);
        let average = |[normal, critical]: [[f64; 2]; 2]| (normal[0] + normal[1]) / 2.0 * (1.0 - crit) + (critical[0] + critical[1]) / 2.0 * crit;
        let hit = damage(weapon, &get, &skills, None);
        lines.push(format!("Attack speed: {}", SPEEDS[faster].0));
        lines.push(format!("Main attack: {}-{}", whole(hit[0][0]), whole(hit[0][1])));
        lines.push(format!("Critical, {:.0}%: {}-{}", crit * 100.0, whole(hit[1][0]), whole(hit[1][1])));
        lines.push(format!("Main attack a second: {}", whole(average(hit) * SPEEDS[faster].1)));
        if let Some((name, share)) = spell(weapon.kind) {
            lines.push(format!("{name}, average: {}", whole(average(damage(weapon, &get, &skills, Some((share, SPEEDS[speed].1)))))));
        }
    }
    let spent: i32 = spent.iter().sum();
    let trouble = if let Some(gear) = worn.iter().find(|g| g.level > level) {
        Some(format!("{} needs level {}", gear.name, gear.level))
    } else if spent > points_at(level) {
        Some(format!("{} points too many", spent - points_at(level)))
    } else if least.iter().any(|n| *n > 100) {
        Some("Over 100 points in one skill".to_owned())
    } else {
        None
    };
    let stats = stats.into_iter().filter(|(name, n)| *n != 0 && !SKILLS.contains(name)).map(|(name, n)| rolled(name, [n, n])).collect();
    Sums { least, skills, spent, lines, stats, trouble }
}

/// A class's first damaging spell and what part of the weapon's damage it deals, in percent.
fn spell(kind: &str) -> Option<(&'static str, [f64; 6])> {
    Some(match kind {
        "bow" => ("Arrow Bomb", [140.0, 0.0, 0.0, 0.0, 20.0, 0.0]),
        "spear" => ("Bash", [170.0, 30.0, 0.0, 0.0, 0.0, 0.0]),
        "wand" => ("Meteor", [330.0, 70.0, 0.0, 0.0, 0.0, 0.0]),
        "dagger" => ("Spin Attack", [120.0, 0.0, 30.0, 0.0, 0.0, 0.0]),
        _ => return None,
    })
}

/// A hit's range, normal and critical. A spell brings its shares and the weapon's own speed.
fn damage(weapon: &Gear, get: &dyn Fn(&str) -> i32, skills: &[i32; 5], spell: Option<([f64; 6], f64)>) -> [[f64; 2]; 2] {
    let (shares, speed) = spell.unwrap_or(([100.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.0));
    let mode = if spell.is_some() { "Spell" } else { "Main Attack" };
    let base = weapon.hits();
    let whole = [0, 1].map(|end| base.iter().map(|hit| hit[end]).sum::<f64>());
    let hits: [[f64; 2]; 6] = std::array::from_fn(|i| {
        std::array::from_fn(|end| (base[i][end] * shares[0] + if i > 0 { whole[end] * shares[i] } else { 0.0 }) / 100.0 * speed)
    });
    let middle = |hit: &[f64; 2]| (hit[0] + hit[1]) / 2.0;
    let every: f64 = hits.iter().map(middle).sum();
    let elemental: f64 = hits[1..].iter().map(middle).sum();
    let scale = shares.iter().sum::<f64>() / 100.0;
    let both = |start: &str, unit: &str| f64::from(get(&format!("{start}{mode} Damage{unit}")) + get(&format!("{start}Damage{unit}")));
    let mut total = [0.0; 2];
    for (i, hit) in hits.iter().enumerate().filter(|(_, hit)| hit[1] > 0.0) {
        let element = if i == 0 { "Neutral " } else { [" ", "Earth ", "Thunder ", "Water ", "Fire ", "Air "][i] };
        let mut percent = 1.0 + (both("", " %") + both(element, " %")) / 100.0;
        let mut flat = both("", "") * middle(hit) / every + both(element, "");
        if i > 0 {
            percent += share(skills[i - 1]) * [1.0, 1.0, 1.0, 0.867, 0.951][i - 1] + both("Elemental ", " %") / 100.0;
            flat += both("Elemental ", "") * middle(hit) / elemental;
        }
        for (sum, end) in total.iter_mut().zip(hit) {
            *sum += (end * percent + flat * scale).max(0.0);
        }
    }
    let strength = 1.0 + share(skills[0]);
    let critical = strength + 1.0 + f64::from(get("Critical Damage Bonus %")) / 100.0;
    [strength, critical].map(|times| total.map(|end| end * times))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(needs: &'static str, stats: &'static str) -> Gear {
        Gear { name: "x", kind: "ring", tier: "rare", level: 1, cells: [needs, "0", "", "", "", "0", "", stats] }
    }

    #[test]
    fn the_table_is_whole() {
        assert_eq!(all().len(), TABLE.lines().count());
        let warp = all().iter().find(|g| g.name == "Warp" && g.level == 119).unwrap();
        assert_eq!((warp.needs(), warp.is_weapon(), warp.hits()[5]), ([0, 0, 0, 0, 125], true, [130.0, 160.0]));
        assert!(warp.stats().any(|stat| stat == ("Walk Speed %", [54, 234])));
        assert!(all().iter().all(|g| g.stats().count() == g.cells[7].split(',').filter(|s| !s.is_empty()).count()));
    }

    #[test]
    fn gear_helps_to_put_on_the_rest_but_not_itself() {
        let (a, b) = (gear("30,0,0,0,0", "Strength:10:10"), gear("0,0,0,0,0", "Strength:5:5"));
        assert_eq!(least(&[&a, &b]), [25, 0, 0, 0, 0]);
        let minus = gear("0,20,0,0,0", "Strength:-5:-5");
        assert_eq!(least(&[&a, &b, &minus]), [30, 20, 0, 0, 0]);
        let sums = sums(&[&a, &b], 10, [0; 5]);
        assert_eq!((sums.spent, sums.skills[0], sums.trouble.is_some()), (25, 40, true));
    }

    #[test]
    fn skill_shares_match_the_games() {
        assert!((share(100) - 0.65).abs() < 0.01 && (share(150) - 0.808).abs() < 0.005 && share(-5) == 0.0);
    }
}
