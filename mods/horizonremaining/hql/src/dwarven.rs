//! The Dwarven Mines, the Glacite Tunnels and the Golemforge: what the commissions ask and where,
//! what Fetchur and the Puzzler want, which king sits on the throne, the cult's next night, the
//! Dark Monolith, the Golemforge's lamps and the Frozen Corpses.

use crate::calendar::{self, countdown};
use crate::data::plain;

type Block = [i32; 3];
type Point = [f64; 3];

/// A commission: its name, how far it is, and whether it is done.
#[derive(Clone, Debug, PartialEq)]
pub struct Commission {
    pub name: String,
    pub part: String,
    pub done: bool,
}
/// Those of the player list.
pub fn commissions(lines: &[&str]) -> Vec<Commission> {
    let one = |line: &&str| {
        let line = plain(line);
        let (name, part) = line.trim().rsplit_once(": ")?;
        let done = part.trim() == "DONE";
        (done || part.trim().ends_with('%')).then(|| Commission { name: name.trim().to_owned(), part: part.trim().to_owned(), done })
    };
    lines.iter().filter_map(one).collect()
}
pub fn commission_lines(all: &[Commission], title: &str, done: &str) -> Vec<String> {
    if all.is_empty() {
        return Vec::new();
    }
    let line = |c: &Commission| {
        if c.done {
            return format!("§a§l✔ §a{} §l{done}", c.name);
        }
        let part: f64 = c.part.trim_end_matches('%').parse().unwrap_or(0.0);
        let colour = if part >= 66.0 { 'e' } else if part >= 33.0 { '6' } else { 'c' };
        format!("§f{}§7: §{colour}{}", c.name, c.part.replace('.', ","))
    };
    std::iter::once(format!("§9§l{title}")).chain(all.iter().map(line)).collect()
}

/// The places commissions name.
pub const PLACES: [(&str, Block); 6] = [
    ("Lava Springs", [60, 197, -15]),
    ("Cliffside Veins", [40, 128, 40]),
    ("Rampart's Quarry", [-100, 150, -20]),
    ("Upper Mines", [-130, 174, -50]),
    ("Royal Mines", [130, 154, 30]),
    ("Glacite Walker", [0, 128, 150]),
];
pub const EMISSARIES: [Block; 7] = [[58, 198, -8], [42, 134, 22], [-72, 153, -10], [-132, 174, -50], [171, 150, 31], [-37, 200, -131], [89, 198, -92]];
pub const CAMP: Block = [-7, 126, 229];
/// The gemstones of the Glacite Tunnels and where they grow.
pub const VEINS: [(&str, &[Block]); 4] = [
    ("Aquamarine", &[[20, 136, 370], [-14, 132, 386], [6, 137, 411], [50, 117, 302]]),
    ("Onyx", &[[4, 127, 307], [-3, 139, 434], [77, 118, 411], [-68, 130, 404]]),
    ("Peridot", &[[66, 144, 284], [94, 154, 284], [-62, 147, 303], [-77, 119, 283], [87, 122, 394], [-73, 122, 456]]),
    ("Citrine", &[[-86, 143, 261], [74, 150, 327], [63, 137, 343], [38, 119, 386], [55, 150, 400], [-45, 127, 415], [-60, 144, 424], [-54, 132, 410]]),
];
/// Whether the player is in the Glacite Tunnels.
pub fn tunnels(feet: Point) -> bool {
    feet[2] > 215.0
}
/// Where the commission `name` can be done, if that is known.
pub fn spots(name: &str) -> Vec<(&'static str, Block)> {
    let vein = VEINS.iter().find(|v| name.starts_with(v.0) && name.ends_with("Collector"));
    match vein {
        Some((gem, all)) => all.iter().map(|at| (*gem, *at)).collect(),
        None => PLACES.iter().filter(|p| name.contains(p.0)).copied().collect(),
    }
}
/// The places `/hql way` knows, the nearest of a kind to who is at `feet`.
pub fn named(name: &str, feet: Point) -> Option<(String, Block)> {
    let asked = name.trim().to_lowercase();
    if asked.is_empty() {
        return None;
    }
    let near = |all: &[Block]| all.iter().copied().min_by(|a, b| far(*a, feet).total_cmp(&far(*b, feet)));
    if ["camp", "base", "basecamp"].contains(&asked.as_str()) {
        return Some(("Base Camp".into(), CAMP));
    }
    if "emissary".starts_with(&asked) {
        return Some(("Emissary".into(), near(&EMISSARIES)?));
    }
    if let Some((gem, all)) = VEINS.iter().find(|v| v.0.to_lowercase().starts_with(&asked)) {
        return Some(((*gem).to_owned(), near(all)?));
    }
    PLACES.iter().find(|p| p.0.to_lowercase().split_whitespace().any(|w| w.starts_with(&asked))).map(|p| (p.0.to_owned(), p.1))
}
pub fn far(at: Block, from: Point) -> f64 {
    let d: Point = std::array::from_fn(|n| f64::from(at[n]) + 0.5 - from[n]);
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

/// What a commission has the player hit: a part of the names, a part of the blocks' names, and the colour.
pub struct Targets {
    pub mobs: &'static [&'static str],
    pub blocks: &'static [&'static str],
    pub rgb: u32,
}
const fn mobs(mobs: &'static [&'static str]) -> Targets {
    Targets { mobs, blocks: &[], rgb: 0xFF_5555 }
}
const fn blocks(blocks: &'static [&'static str], rgb: u32) -> Targets {
    Targets { mobs: &[], blocks, rgb }
}
pub fn targets(name: &str) -> Option<Targets> {
    const GEMS: [(&str, &[&str], u32); 11] = [
        ("Ruby", &["red_stained_glass"], 0xFF_5555),
        ("Amber", &["orange_stained_glass"], 0xFF_AA00),
        ("Sapphire", &["light_blue_stained_glass"], 0x55_FFFF),
        ("Jade", &["lime_stained_glass"], 0x55_FF55),
        ("Amethyst", &["purple_stained_glass"], 0xC0_40F0),
        ("Topaz", &["yellow_stained_glass"], 0xFF_FF55),
        ("Onyx", &["black_stained_glass"], 0x80_80A0),
        ("Aquamarine", &["blue_stained_glass"], 0x55_55FF),
        ("Citrine", &["brown_stained_glass"], 0xC0_7830),
        ("Peridot", &["green_stained_glass"], 0x30_B030),
        ("Glacite", &["packed_ice"], 0x9A_D8FF),
    ];
    if name.ends_with("Collector") && !name.contains("Powder") {
        if name.starts_with("Umber") {
            return Some(blocks(&["terracotta", "red_sandstone"], 0xD0_7030));
        }
        if name.starts_with("Tungsten") {
            return Some(blocks(&["clay", "cobblestone"], 0xC0_C0C8));
        }
        return GEMS.iter().find(|g| name.starts_with(g.0)).map(|g| blocks(g.1, g.2));
    }
    if name.contains("Titanium") {
        return Some(blocks(&["polished_diorite"], 0xFF_FFFF));
    }
    if name.contains("Mithril") && !name.contains("Powder") {
        return Some(blocks(&["prismarine", "light_blue_wool"], 0x55_FFCC));
    }
    Some(match name {
        n if n.contains("Glacite Walker") => mobs(&["Glacite Walker"]),
        n if n.contains("Goblin") => mobs(&["Goblin", "Weakling", "Fireslinger", "Knifethrower", "Murderlover", "Creeperlobber", "Pitfighter"]),
        n if n.contains("Star Sentry") => mobs(&["Star Sentry", "Crystal Sentry"]),
        n if n.contains("Treasure Hoarder") => mobs(&["Treasure Hoarder", "Treasuer Hunter"]),
        n if n.contains("Mines Slayer") => mobs(&["Goblin", "Glacite Walker", "Ghost"]),
        n if n.contains("Automaton") => mobs(&["Automaton"]),
        n if n.contains("Sludge") => mobs(&["Sludge"]),
        n if n.contains("Team Treasurite") => mobs(&["Team Treasurite", "Grunt"]),
        n if n.contains("Yog") => mobs(&["Yog"]),
        n if n.contains("Thyst") => mobs(&["Thyst"]),
        n if n.contains("Corleone") => mobs(&["Boss Corleone"]),
        n if n.contains("Maniac") => mobs(&["Maniac"]),
        _ => return None,
    })
}

/// What Fetchur asks for, by a part of his riddle.
const FETCHUR: [(&str, &str); 12] = [
    ("yellow and see through", "20x Yellow Stained Glass"),
    ("circular and sometimes moves", "1x Compass"),
    ("expensive minerals", "20x Mithril"),
    ("useful during celebrations", "1x Firework Rocket"),
    ("hot and gives energy", "1x Cheap Coffee / Decent Coffee / Black Coffee"),
    ("tall and can be opened", "1x Wooden Door / Iron Door"),
    ("brown and fluffy", "3x Rabbit's Foot"),
    ("explosive but more than usual", "1x Superboom TNT"),
    ("wearable and grows", "1x Pumpkin"),
    ("shiny and makes sparks", "1x Flint and Steel"),
    ("some dudes trade stuff for it", "50x Emerald"),
    ("red and soft", "50x Red Wool"),
];
pub fn fetchur(line: &str) -> Option<&'static str> {
    let said = line.trim().strip_prefix("[NPC] Fetchur: ")?;
    FETCHUR.iter().find(|f| said.contains(f.0)).map(|f| f.1)
}
/// The block to mine, from the Puzzler's arrows.
pub fn puzzler(line: &str) -> Option<Block> {
    let said = line.trim().strip_prefix("[NPC] Puzzler: ")?.trim();
    let mut at = [181, 195, 135];
    for c in said.chars() {
        match c {
            '▲' => at[2] += 1,
            '▼' => at[2] -= 1,
            '◀' => at[0] += 1,
            '▶' => at[0] -= 1,
            _ => return None,
        }
    }
    (said.chars().count() == 10).then_some(at)
}

const KINGS: [&str; 7] = ["Brammor", "Emkam", "Redros", "Erren", "Thormyr", "Emmor", "Grandan"];
pub const THRONE: Block = [129, 196, 194];
/// Which kings were spoken to, and which day the first of them sits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kings {
    met: [bool; 7],
    /// What to add to a day to have its king, once one was seen.
    shift: Option<u64>,
}
impl Kings {
    pub fn read(text: &str) -> Self {
        let mut parts = text.split_whitespace();
        let met = parts.next().unwrap_or_default();
        Self { met: std::array::from_fn(|n| met.as_bytes().get(n) == Some(&b'1')), shift: parts.next().and_then(|n| n.parse().ok()) }
    }
    pub fn text(&self) -> String {
        let met: String = self.met.iter().map(|m| if *m { '1' } else { '0' }).collect();
        met + &self.shift.map(|s| format!(" {s}")).unwrap_or_default()
    }
    /// Hears the chat; true when that changed something.
    pub fn hear(&mut self, line: &str, unix: u64) -> bool {
        let before = self.clone();
        if line.trim() == "You have received a King Talisman!" {
            self.met = [true; 7];
        } else if let Some(name) = line.trim().strip_prefix("[NPC] King ").and_then(|l| Some(l.split_once(':')?.0)) && let Some(n) = KINGS.iter().position(|k| *k == name) {
            self.met[n] = true;
            self.shift = Some((n as u64 + 7 - calendar::day(unix) % 7) % 7);
        }
        *self != before
    }
    pub fn done(&self) -> bool {
        self.met.iter().all(|m| *m)
    }
    /// The one who sits now.
    fn now(&self, unix: u64) -> usize {
        match self.shift {
            Some(shift) => ((calendar::day(unix) + shift) % 7) as usize,
            // By the day of the month, until one was spoken to.
            None => ((calendar::day(unix) % 31 + 6) % 7) as usize,
        }
    }
    pub fn lines(&self, unix: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let now = self.now(unix);
        let sure = if self.shift.is_some() { "" } else { " §8(?)" };
        let mark = |n: usize| if self.met[n] { "§a✔" } else { "§c✖" };
        let left = calendar::DAY - calendar::clock(unix);
        let mut out = vec![format!("§6§lKing Talisman §7({}/7)", self.met.iter().filter(|m| **m).count())];
        out.push(format!("§e{}§7: {} §f{}{sure}", say("hql.king.now"), mark(now), KINGS[now]));
        if let Some(next) = (1..7).find(|n| !self.met[(now + n) % 7]) {
            let wait = left + (next as u64 - 1) * calendar::DAY;
            out.push(format!("§e{}§7: §f{} §7({})", say("hql.king.next"), KINGS[(now + next) % 7], countdown(wait, &say("hql.day"))));
        }
        out
    }
}
/// The night of the cult: how long until it comes, or how long it lasts.
pub fn cult(unix: u64, say: &dyn Fn(&str) -> String) -> Vec<String> {
    let (day, clock) = (calendar::day(unix) % 31 + 1, calendar::clock(unix));
    let left = if [7, 14, 21, 28].contains(&day) && clock < 300 {
        format!("§a{} §7({})", say("hql.cult.now"), countdown(300 - clock, &say("hql.day")))
    } else {
        format!("§f{}", countdown(calendar::EVENTS[2].left(unix), &say("hql.day")))
    };
    vec![format!("§d§lFallen Star Cult§7: {left}")]
}

/// Where the Dark Monolith comes, to a block or so.
pub const MONOLITHS: [Block; 14] = [
    [-15, 236, -92], [49, 202, -162], [56, 214, -25], [128, 187, 58], [150, 196, 190], [61, 204, 182], [91, 187, 131],
    [77, 160, 162], [-10, 162, 109], [1, 183, 25], [1, 170, 0], [-94, 201, -30], [-91, 221, -53], [-64, 206, -63],
];

/// By the lamps of the Golemforge's Gertrude.
pub const LAMPS: Block = [-1, 68, -293];
/// A lamp: where it is, whether it is lit, and whether it is to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub at: Block,
    pub lit: bool,
    pub goal: bool,
}
/// The day of SkyBlock written in the lamps in ones and zeros, read as a page by who is at `eye`.
pub fn lamps(near: &[(Block, bool)], unix: u64, eye: Point) -> Vec<Lamp> {
    // Four rows of five in one wall: other lamps near aren't of it.
    const WALL: usize = 20;
    let flat = |n: usize| near.iter().map(move |l| near.iter().filter(|o| o.0[n] == l.0[n]).copied().collect::<Vec<_>>()).find(|w| w.len() == WALL);
    let all = if near.len() == WALL { Some(near.to_vec()) } else { flat(2).or_else(|| flat(0)) };
    let Some(all) = all else { return Vec::new() };
    let spread = |n: usize| all.iter().map(|l| l.0[n]).max().unwrap_or(0) - all.iter().map(|l| l.0[n]).min().unwrap_or(0);
    // The wall is flat: one looks along the side where it is thinnest.
    let (deep, wide) = if spread(0) <= spread(2) { (0, 2) } else { (2, 0) };
    let Some(first) = all.first() else { return Vec::new() };
    let after = eye[deep] > f64::from(first.0[deep]);
    // From the east one sees the north on the right; from the south, the east.
    let rising = if deep == 0 { !after } else { after };
    let mut order = all.clone();
    order.sort_by_key(|(at, _)| (-at[1], if rising { at[wide] } else { -at[wide] }));
    let (day, count) = (calendar::day(unix), order.len());
    let bit = |n: usize| { let up = count - 1 - n; up < 64 && day >> up & 1 == 1 };
    order.into_iter().enumerate().map(|(n, (at, lit))| Lamp { at, lit, goal: bit(n) }).collect()
}

/// How cold the player is, from the scoreboard: "Cold: -12❄".
pub fn cold(row: &str) -> Option<i32> {
    let rest = row.trim().strip_prefix("Cold:")?.trim().trim_start_matches('-');
    rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
}
/// How hot: "Heat: 12♨"; nothing when it does no harm.
pub fn heat(row: &str) -> Option<i32> {
    row.trim().strip_prefix("Heat:")?.trim().chars().take_while(char::is_ascii_digit).collect::<String>().parse().ok()
}
/// The kind of a mineshaft, by its sign on the scoreboard.
const SHAFTS: [(&str, &str); 17] = [
    ("TOPA", "§eTopaz"), ("SAPP", "§bSapphire"), ("AMET", "§5Amethyst"), ("AMBE", "§6Amber"), ("JADE", "§aJade"), ("TITA", "§fTitanium"), ("UMBE", "§6Umber"),
    ("TUNG", "§7Tungsten"), ("FAIR", "§dVanguard"), ("RUBY", "§cRuby"), ("ONYX", "§8Onyx"), ("AQUA", "§9Aquamarine"), ("CITR", "§6Citrine"), ("PERI", "§2Peridot"),
    ("JASP", "§dJasper"), ("OPAL", "§fOpal"), ("LITT", "§bLittlefoot"),
];
pub fn shaft(rows: &[String]) -> Option<String> {
    rows.iter().flat_map(|r| r.split_whitespace()).find_map(|word| {
        let (kind, end) = word.split_once('_')?;
        let known = SHAFTS.iter().find(|s| s.0 == kind)?;
        Some(format!("{}{}", known.1, if end.starts_with('C') { " §d(Crystal)" } else { "" }))
    })
}
/// The ladder out of a mineshaft, for who came in at `door` and looked to `yaw`.
pub fn ladder(door: Block, yaw: f32) -> Block {
    let to = match (yaw.rem_euclid(360.0) / 90.0).round() as i32 % 4 {
        0 => [0, 1],
        1 => [-1, 0],
        2 => [0, -1],
        _ => [1, 0],
    };
    [door[0] + to[0] * 7 - to[1] * 2, door[1] - 15, door[2] + to[1] * 7 + to[0] * 2]
}

/// The powder chests' and the ores' share of what the bar of a drill says: "Fuel: 2,998/3,000".
pub fn fuel(lines: &[String]) -> Option<(f64, f64)> {
    let line = lines.iter().map(|l| plain(l)).find(|l| l.trim_start().starts_with("Fuel: "))?;
    let (left, most) = line.trim().strip_prefix("Fuel: ")?.split_once('/')?;
    let number = |text: &str| {
        let text = text.trim().replace(',', "").to_lowercase();
        let (n, by) = text.strip_suffix('k').map_or((text.as_str(), 1.0), |n| (n, 1000.0));
        n.parse::<f64>().ok().map(|n| n * by)
    };
    Some((number(left)?, number(most)?)).filter(|f| f.1 > 0.0)
}