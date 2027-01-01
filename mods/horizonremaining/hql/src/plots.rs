//! The Garden: its plots, what its player list tells, its pests, their sprays, baits and vinyls.

use crate::data::plain;
use crate::farm;

/// The plots by row (z) and column (x), each 96 blocks wide around the middle of the world; 0 is the barn.
const ROWS: [[usize; 5]; 5] = [[21, 13, 9, 14, 22], [15, 5, 1, 6, 16], [10, 2, 0, 3, 11], [17, 7, 4, 8, 18], [23, 19, 12, 20, 24]];
pub const WIDE: f64 = 96.0;
pub const PLOTS: usize = 25;
fn place(id: usize) -> (usize, usize) {
    (0..5).flat_map(|r| (0..5).map(move |c| (r, c))).find(|(r, c)| ROWS[*r][*c] == id).unwrap_or((2, 2))
}
/// The plot at x, z.
pub fn plot([x, z]: [f64; 2]) -> Option<usize> {
    let n = |v: f64| ((v + 2.5 * WIDE) / WIDE).floor();
    let (c, r) = (n(x), n(z));
    ((0.0..5.0).contains(&c) && (0.0..5.0).contains(&r)).then(|| ROWS[r as usize][c as usize])
}
/// The corner of a plot with the least x and z.
pub fn corner(id: usize) -> [f64; 2] {
    let (r, c) = place(id);
    [c as f64 * WIDE - 2.5 * WIDE, r as f64 * WIDE - 2.5 * WIDE]
}
pub fn centre(id: usize) -> [f64; 2] {
    corner(id).map(|n| n + WIDE / 2.0)
}
/// Where a plot is in the menu "Configure Plots", and the plot of a slot.
pub fn slot(id: usize) -> usize {
    let (r, c) = place(id);
    r * 9 + 2 + c
}
pub fn of_slot(n: usize) -> Option<usize> {
    (n < 45 && (2..7).contains(&(n % 9))).then(|| ROWS[n / 9][n % 9 - 2])
}
/// What the player calls each plot: its number until the menu told otherwise.
#[derive(Clone, Debug)]
pub struct Names(Vec<String>);
impl Default for Names {
    fn default() -> Self {
        Self((0..PLOTS).map(|n| if n == 0 { "The Barn".to_owned() } else { n.to_string() }).collect())
    }
}
impl Names {
    pub fn name(&self, id: usize) -> &str {
        self.0.get(id).map_or("", String::as_str)
    }
    /// The plot a text names: "Plot - 4", "4", "The Barn".
    pub fn id(&self, text: &str) -> Option<usize> {
        let text = text.trim();
        let text = text.strip_prefix("Plot - ").unwrap_or(text).trim();
        if text.is_empty() {
            return None;
        }
        self.0.iter().position(|n| n == text).or_else(|| {
            let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().ok().filter(|n| *n < PLOTS && *n > 0 && digits.len() + 1 >= text.chars().count())
        }).or_else(|| text.contains("Barn").then_some(0))
    }
    /// Learns the name on slot `n` of the menu; whether it is another.
    pub fn learn(&mut self, n: usize, title: &str) -> bool {
        let (Some(id), Some(name)) = (of_slot(n), title.trim().strip_prefix("Plot - ")) else { return false };
        let new = id > 0 && !name.trim().is_empty() && self.0[id] != name.trim();
        if new {
            name.trim().clone_into(&mut self.0[id]);
        }
        new
    }
    pub fn text(&self) -> String {
        self.0.join("\n")
    }
    pub fn read(text: &str) -> Self {
        let mut own = Self::default();
        for (old, new) in own.0.iter_mut().zip(text.lines()).skip(1).filter(|n| !n.1.is_empty()) {
            new.clone_into(old);
        }
        own
    }
}

/// A pest: its name, the item that draws it as a spray and as a bait, the vinyl that does, and its crop.
pub struct Pest {
    pub name: &'static str,
    pub bait: &'static str,
    pub vinyl: &'static str,
    pub crop: Option<usize>,
}
const fn pest(name: &'static str, bait: &'static str, vinyl: &'static str, crop: Option<usize>) -> Pest {
    Pest { name, bait, vinyl, crop }
}
pub const PESTS: [Pest; 17] = [
    pest("Beetle", "Dung", "Not Just a Pest", Some(3)),
    pest("Cricket", "Honey Jar", "Cricket Choir", Some(1)),
    pest("Earthworm", "Compost", "Earthworm Ensemble", Some(5)),
    pest("Field Mouse", "", "", None),
    pest("Fly", "Dung", "Pretty Fly", Some(0)),
    pest("Locust", "Plant Matter", "Cicada Symphony", Some(2)),
    pest("Lunar Moth", "Moondew", "", None),
    pest("Mite", "Tasty Cheese", "DynaMITES", Some(8)),
    pest("Mosquito", "Compost", "Buzzin' Beats", Some(7)),
    pest("Moth", "Honey Jar", "Wings of Harmony", Some(6)),
    pest("Rat", "Tasty Cheese", "Rodent Revolution", Some(4)),
    pest("Slug", "Plant Matter", "Slow and Groovy", Some(9)),
    pest("Praying Mantis", "Jelly", "Pray For Me", Some(12)),
    pest("Firefly", "Jelly", "Firefly in the Hole", Some(11)),
    pest("Dragonfly", "Jelly", "Imagine Dragonflies", Some(10)),
    // As the messages may call them.
    pest("Mouse", "", "", None),
    pest("Mantis", "Jelly", "Pray For Me", Some(12)),
];
/// Those there are, without the second names.
pub fn pests() -> impl Iterator<Item = &'static Pest> {
    PESTS.iter().take(15)
}
pub fn drawn(bait: &str) -> Vec<&'static Pest> {
    pests().filter(|p| !p.bait.is_empty() && p.bait == bait).collect()
}
pub fn sung(vinyl: &str) -> Option<&'static Pest> {
    pests().find(|p| !p.vinyl.is_empty() && vinyl.trim().eq_ignore_ascii_case(p.vinyl))
}
pub fn eats(crop: usize) -> Option<&'static Pest> {
    pests().find(|p| p.crop == Some(crop))
}
/// More of the tooltip of a bait, a spray's matter or a vinyl.
pub fn bait_tip(name: &str, word: &str) -> Vec<String> {
    let name = plain(name);
    let name = name.trim();
    let all = drawn(name);
    let found: Vec<_> = if all.is_empty() { sung(name).into_iter().collect() } else { all };
    if found.is_empty() {
        return Vec::new();
    }
    let who: Vec<_> = found.iter().map(|p| format!("\u{a7}f{}{}", p.name, p.crop.map(|c| format!(" \u{a7}8({})", farm::CROPS[c].name)).unwrap_or_default())).collect();
    vec![format!("\u{a7}e{word}\u{a7}7: {}", who.join("\u{a7}7, "))]
}

/// "1h 40m 20s", "15m14s" in seconds.
pub fn seconds(text: &str) -> Option<u64> {
    let (mut all, mut n, mut some) = (0, None, false);
    for c in text.chars() {
        if let Some(d) = c.to_digit(10) {
            n = Some(n.unwrap_or(0) * 10 + u64::from(d));
            continue;
        }
        let unit = match c {
            'd' => 86_400,
            'h' => 3600,
            'm' => 60,
            's' => 1,
            ' ' if n.is_none() => continue,
            _ => return some.then_some(all),
        };
        all += n.take()? * unit;
        some = true;
    }
    some.then_some(all)
}
/// "34.7k", "1,234", "1.2M".
pub fn number(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', "").to_lowercase();
    let (n, by) = match text.chars().last()? {
        'k' => (&text[..text.len() - 1], 1e3),
        'm' => (&text[..text.len() - 1], 1e6),
        'b' => (&text[..text.len() - 1], 1e9),
        _ => (&text[..], 1.0),
    };
    n.trim().parse::<f64>().ok().map(|n| n * by)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wait {
    Ready,
    /// There are as many as there may be.
    Full,
    In(u64),
}
/// What the player list says of the Garden.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tab {
    pub level: String,
    /// Crop by crop: the milestone, and how far the next is.
    pub crops: Vec<(usize, u32, Option<f64>)>,
    /// The fortune of the crop in hand, and that of all.
    pub own: Option<(usize, f64)>,
    pub fortune: f64,
    pub alive: Option<u32>,
    pub plots: Vec<String>,
    pub cooldown: Option<Wait>,
    /// The Pesthunter's bonus: what it is, and for how long; `None` inside when there is none.
    pub bonus: Option<Option<(String, u64)>>,
    /// The bonus pest chance, and whether it counts now.
    pub chance: Option<(u32, bool)>,
    pub spray: Option<Option<(String, u64)>>,
    pub traps: Option<String>,
    pub full: Vec<String>,
    pub bare: Vec<String>,
    pub guests: Option<Vec<String>>,
    pub next: Option<Wait>,
    /// The composter: its matter, its fuel, the seconds left to one, what is made.
    pub matter: Option<f64>,
    pub fuel: Option<f64>,
    pub composts: Option<u64>,
    pub stored: Option<String>,
    /// Jacob's contest: whether one goes on, the seconds left or to wait, its crops, the boosted one.
    pub contest: Option<(bool, u64)>,
    pub grows: Vec<usize>,
    pub boosted: Option<usize>,
    pub stage: Option<u64>,
}
fn list(text: &str) -> Vec<String> {
    text.split(',').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty() && p != "None").collect()
}
fn wait(text: &str) -> Option<Wait> {
    match text {
        _ if text.starts_with("READY") => Some(Wait::Ready),
        _ if text.starts_with("MAX") || text.contains("Full") => Some(Wait::Full),
        _ => seconds(text).map(Wait::In),
    }
}
impl Tab {
    /// Reads its lines, with their colours.
    pub fn read(lines: &[String]) -> Self {
        let mut t = Self::default();
        let (mut people, mut jacob) = (false, false);
        for raw in lines {
            let whole = plain(raw);
            let line = whole.trim();
            if line.is_empty() {
                (people, jacob) = (false, false);
                continue;
            }
            if let Some((what, value)) = line.split_once(':') {
                let (was, contest) = (people, jacob);
                let value = value.trim();
                (people, jacob) = (false, false);
                match what.trim() {
                    "Garden Level" => value.clone_into(&mut t.level),
                    "Alive" => t.alive = value.parse().ok(),
                    "Plots" => t.plots = list(value),
                    "Cooldown" => t.cooldown = wait(value),
                    "Bonus" => t.bonus = Some(value.split_once(' ').and_then(|(what, left)| Some((what.to_owned(), seconds(left)?)))),
                    "Bonus Pest Chance" => {
                        let digits: String = value.chars().filter(char::is_ascii_digit).collect();
                        let lit = !raw.rsplit(':').next().is_some_and(|v| v.contains("\u{a7}8") || v.contains("\u{a7}m"));
                        t.chance = digits.parse().ok().map(|n| (n, lit));
                    }
                    "Spray" => t.spray = Some(value.split_once(" (").and_then(|(what, left)| Some((what.to_owned(), seconds(left)?)))),
                    "Pest Traps" => t.traps = Some(value.to_owned()),
                    "Full Traps" => t.full = list(value),
                    "No Bait" => t.bare = list(value),
                    "Visitors" => {
                        t.guests = Some(Vec::new());
                        people = true;
                    }
                    "Next Visitor" => t.next = wait(value),
                    "Organic Matter" => t.matter = number(value),
                    "Fuel" => t.fuel = number(value),
                    "Time Left" if t.fuel.is_some() || t.matter.is_some() => t.composts = seconds(value),
                    "Stored Compost" => t.stored = Some(value.to_owned()),
                    "Jacob's Contest" => {
                        jacob = true;
                        t.contest = seconds(value).map(|s| (value.contains("left"), s));
                    }
                    "Starts In" if contest => {
                        jacob = true;
                        t.contest = seconds(value).map(|s| (false, s));
                    }
                    "Next Stage" => t.stage = seconds(value),
                    name if name.ends_with(" Fortune") => {
                        let digits: String = value.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect();
                        let Ok(n) = digits.parse::<f64>() else { continue };
                        match name.trim_end_matches(" Fortune") {
                            "Farming" => t.fortune = n,
                            crop => t.own = farm::named(crop).map(|c| (c, n)).or(t.own),
                        }
                    }
                    _ => match farm::milestone(line) {
                        Some(m) => t.crops.push(m),
                        None => people = was,
                    },
                }
                continue;
            }
            if jacob {
                let boosted = line.starts_with('\u{2618}');
                let name = line.trim_start_matches(|c: char| !c.is_ascii_alphabetic());
                let name = name.split(|c: char| c.is_ascii_digit()).next().unwrap_or(name);
                if let Some(crop) = farm::named(name) {
                    t.grows.push(crop);
                    if boosted {
                        t.boosted = Some(crop);
                    }
                }
            } else if people && let Some(guests) = &mut t.guests {
                // An empty Garden says so.
                if !line.starts_with('<') && !whole.starts_with(char::is_alphanumeric) {
                    guests.push(line.trim_end_matches("NEW!").trim().to_owned());
                }
            }
        }
        t
    }
}

/// What a message says of the pests.
#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    /// So many came, in these plots.
    Came(u32, Vec<String>),
    None,
    /// An item for a pest killed.
    Loot { item: String, n: i64, pest: String },
    Rare(String, i64),
    Sprayed(String, String),
    Washed,
}
pub fn said(line: &str) -> Option<Said> {
    let line = plain(line);
    let line = line.trim();
    if line.contains(" Pest") && line.split('!').next().is_some_and(|w| w.len() > 2 && w.bytes().all(|b| b.is_ascii_uppercase())) {
        if let Some((_, plots)) = line.split_once("spawned in Plots ") {
            let plots: Vec<_> = plots.trim_end_matches('!').replace(" and ", ", ").split(',').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect();
            return Some(Said::Came(plots.len() as u32, plots));
        }
        let (before, plot) = line.split_once(" has appeared in ").or_else(|| line.split_once(" have spawned in ")).or_else(|| line.split_once(" has spawned in "))?;
        let n = before.split_whitespace().find_map(|w| w.parse().ok()).unwrap_or(1);
        return Some(Said::Came(n, vec![plot.trim_end_matches('!').trim_start_matches("Plot - ").to_owned()]));
    }
    if line.starts_with("There are not any Pests on your Garden") {
        return Some(Said::None);
    }
    if let Some(rest) = line.strip_prefix("You received ") {
        let (what, pest) = rest.trim_end_matches('!').split_once(" for killing a").map(|(w, p)| (w, p.trim_start_matches('n').trim()))?;
        let (n, item) = what.split_once("x ").and_then(|(n, i)| Some((n.replace(',', "").parse().ok()?, i))).unwrap_or((1, what));
        return PESTS.iter().any(|p| p.name == pest).then(|| Said::Loot { item: item.to_owned(), n, pest: pest.to_owned() });
    }
    if let Some(rest) = line.strip_prefix("SPRAYONATOR! You sprayed ") {
        let (plot, what) = rest.trim_end_matches('!').split_once(" with ")?;
        let what = what.trim_start_matches(|c: char| c.is_ascii_digit() || c == 'x' || c == ' ');
        return Some(Said::Sprayed(plot.trim_start_matches("Plot - ").to_owned(), what.to_owned()));
    }
    if line.starts_with("SPLASH! Your Garden was cleared of all active Sprayonator") {
        return Some(Said::Washed);
    }
    let rare = ["RARE DROP! ", "PET DROP! ", "VERY RARE DROP! ", "CRAZY RARE DROP! "].into_iter().find_map(|w| line.strip_prefix(w).map(|r| (w, r)));
    let (word, rest) = rare?;
    let name = rest.split(" (").next()?.trim();
    let (name, n) = name.rsplit_once(" x").and_then(|(name, n)| Some((name, n.parse().ok()?))).unwrap_or((name, 1));
    let what = haul_name(name);
    let own = PESTS.iter().any(|p| p.name == what) && word.starts_with("PET") || DROPS.contains(&what.as_str());
    own.then_some(Said::Rare(what, n))
}
fn haul_name(name: &str) -> String {
    crate::haul::bare(name)
}
/// The rare drops of the pests that no other creature has.
const DROPS: [&str; 24] = [
    "Mutant Nether Wart", "Polished Pumpkin", "Enchanted Cookie", "Compacted Wild Rose", "Compacted Sunflower", "Compacted Moonflower", "Enchanted Hay Bale", "Enchanted Golden Carrot", "Enchanted Baked Potato",
    "Enchanted Melon Block", "Box of Seeds", "Tightly-Tied Hay Bale", "Enchanted Sugar Cane", "Enchanted Cactus", "Enchanted Red Mushroom Block", "Enchanted Brown Mushroom Block", "Atmospheric Filter",
    "Squeaky Toy", "Chirping Stereo", "Wriggling Larva", "Beady Eyes", "Clipped Wings", "Bookworm's Favorite Book", "Squeaky Mousemat",
];

/// How long a sprayonator's lasts, in milliseconds.
pub fn sprays(id: &str) -> Option<u64> {
    let minutes = match id {
        "SPRAYONATOR" => 30,
        "JUICY_SPRAYONATOR" => 45,
        "SALTY_SPRAYONATOR" => 60,
        _ => return None,
    };
    Some(minutes * 60_000)
}
/// The way from the player's plot to the nearest of `plots`.
pub fn nearest(at: [f64; 2], plots: &[usize]) -> Option<usize> {
    let far = |id: usize| {
        let c = centre(id);
        (c[0] - at[0]).hypot(c[1] - at[1])
    };
    plots.iter().copied().min_by(|a, b| far(*a).total_cmp(&far(*b)))
}

/// What the menu "Configure Plots" says of a plot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub locked: bool,
    pub dirty: bool,
    pub green: bool,
    pub pasting: bool,
    pub pests: u32,
}
pub fn state(lines: &[String]) -> State {
    let lines: Vec<_> = lines.iter().map(|l| plain(l)).collect();
    let has = |what: &str| lines.iter().any(|l| l.contains(what));
    let pests = lines.iter().find_map(|l| l.split_once("This plot has ").filter(|r| r.1.contains("Pest")).and_then(|r| r.1.split_whitespace().next()?.parse().ok()));
    State {
        locked: lines.iter().any(|l| l.trim().starts_with("Cost")),
        dirty: has("Cleanup:") && !has("Cleanup: 100%"),
        green: has("Greenhouse"),
        pasting: has("Pasting in progress"),
        pests: pests.unwrap_or(0),
    }
}
impl State {
    /// The colour of its frame, and none for a plot like any other.
    pub fn rgb(self) -> Option<u32> {
        Some(if self.pests > 0 { 0xFF_5555 } else if self.pasting { 0xFF_FF55 } else if self.locked { 0x55_5555 } else if self.dirty { 0xAA_5500 } else if self.green { 0x55_FF55 } else { return None })
    }
}
/// The items a plot costs: the lines under "Cost".
pub fn costs(lines: &[String]) -> Vec<(String, i64)> {
    let lines = lines.iter().map(|l| plain(l));
    let after = lines.skip_while(|l| !l.trim().starts_with("Cost")).map(|l| l.trim().trim_start_matches("Cost:").trim().to_owned());
    after.skip_while(String::is_empty).take_while(|l| !l.is_empty() && !l.starts_with("Click")).filter_map(|l| {
        let (name, n) = l.rsplit_once(" x").and_then(|(name, n)| Some((name.to_owned(), n.replace(',', "").parse().ok()?))).unwrap_or((l.clone(), 1));
        Some((haul_name(&name), n)).filter(|c| !c.0.is_empty())
    }).collect()
}
