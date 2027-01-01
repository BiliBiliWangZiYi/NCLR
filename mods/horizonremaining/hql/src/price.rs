//! What items sell for, and what everything put on one is worth.

use crate::data::{Data, Kind, LINE, Way, plain};
use crate::json::Json;
use crate::stack::{self, entry, field, text, whole};
use mod_api::{Compound, Tag};
use std::collections::HashMap;
use std::sync::LazyLock;

/// Where the prices come from: the lowest "buy it now" of the auctions, the bazaar, and what the
/// shopkeepers give.
pub const SOURCES: [&str; 3] = ["https://hysky.de/api/auctions/lowestbins", "https://hysky.de/api/bazaar", "https://gitapi.hysky.de/npcprice.json"];
/// How long prices are good for, and how long after a failure to ask again, in milliseconds.
pub const FRESH: u64 = 5 * 60 * 1000;
pub const AGAIN: u64 = 60 * 1000;

const COIN: &str = "SKYBLOCK_COIN";
const TIERS: [&str; 7] = ["COMMON", "UNCOMMON", "RARE", "EPIC", "LEGENDARY", "MYTHIC", "DIVINE"];
const STARS: [&str; 5] = ["FIRST_MASTER_STAR", "SECOND_MASTER_STAR", "THIRD_MASTER_STAR", "FOURTH_MASTER_STAR", "FIFTH_MASTER_STAR"];

/// What improving an item takes, from `assets/hql/values.tsv`.
#[derive(Default)]
struct Costs {
    /// The essence each star takes, and the items that go with it.
    stars: HashMap<&'static str, (&'static str, Vec<f64>, Vec<(usize, Needs)>)>,
    /// What unlocks each gemstone slot.
    slots: HashMap<&'static str, Vec<(&'static str, Needs)>>,
    /// The stone of a reforge, and what applying it takes for each rarity.
    reforges: HashMap<&'static str, (&'static str, Vec<f64>)>,
    /// The bazaar's name of an attribute's shard.
    shards: HashMap<&'static str, &'static str>,
}
type Needs = Vec<(&'static str, f64)>;
static COSTS: LazyLock<Costs> = LazyLock::new(|| {
    let needs = |text: &'static str| -> Needs {
        text.split(',').filter_map(|part| part.rsplit_once(':')).filter_map(|(id, n)| Some((id, n.parse().ok()?))).collect()
    };
    let named = move |text: &'static str| text.split('|').filter_map(|p| p.split_once('=')).map(move |(name, list)| (name, needs(list)));
    let numbers = |text: &str| text.split(',').filter_map(|n| n.parse().ok()).collect();
    let mut costs = Costs::default();
    for line in include_str!("../assets/hql/values.tsv").lines() {
        match line.split('\t').collect::<Vec<_>>()[..] {
            ["E", id, essence, each, items] => {
                let items = named(items).filter_map(|(star, needs)| Some((star.parse().ok()?, needs))).collect();
                costs.stars.insert(id, (essence, numbers(each), items));
            }
            ["G", id, slots] => _ = costs.slots.insert(id, named(slots).collect()),
            ["R", name, stone, coins] => _ = costs.reforges.insert(name, (stone, numbers(coins))),
            ["S", name, id] => _ = costs.shards.insert(name, id),
            _ => {}
        }
    }
    costs
});

/// What the bazaar asks for one, and what it gives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bazaar {
    pub buy: f64,
    pub sell: f64,
}
#[derive(Default)]
pub struct Prices {
    bins: HashMap<String, f64>,
    bazaar: HashMap<String, Bazaar>,
    npc: HashMap<String, f64>,
    /// How often they changed.
    pub news: u64,
}
/// What one source answered.
pub enum News {
    Bins(HashMap<String, f64>),
    Bazaar(HashMap<String, Bazaar>),
    Npc(HashMap<String, f64>),
}

/// One thing put on an item, or the item itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// With `§` codes, or a key of the language file.
    pub name: String,
    pub count: f64,
    /// For one; `None` when nobody sells it.
    pub each: Option<f64>,
    pub enchantment: bool,
    /// The item of the table whose icon stands for it.
    pub item: Option<u32>,
}
impl Applied {
    /// Whether it is too small to be listed; the total counts it all the same.
    pub fn minor(&self) -> bool {
        self.enchantment && self.each.is_some_and(|each| each < 100_000.0)
    }
    pub fn total(&self) -> f64 {
        self.each.unwrap_or(0.0) * self.count
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Worth {
    /// The dearest first, those without a price, which are not shown, last.
    pub parts: Vec<Applied>,
    pub total: f64,
}

/// What stands in the list for the name of the item without anything on it, and for the coins paid.
pub const BASE: &str = "hql.value.base";
pub const FEES: &str = "hql.value.fees";

pub fn roman(n: i64) -> String {
    let mut left = n.clamp(0, 39);
    let mut out = String::new();
    for (value, sign) in [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while left >= value {
            out += sign;
            left -= value;
        }
    }
    out
}
fn capitals(id: &str) -> String {
    let word = |w: &str| w.chars().enumerate().map(|(i, c)| if i == 0 { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }).collect::<String>();
    id.split('_').map(word).collect::<Vec<_>>().join(" ")
}

/// Reads the answer of source `which`; `None` when it isn't what it should be.
pub fn read(which: usize, body: &str) -> Option<News> {
    match which {
        0 => read_bins(body).map(News::Bins),
        1 => read_bazaar(body).map(News::Bazaar),
        _ => read_bins(body).map(News::Npc),
    }
}
pub fn read_bins(body: &str) -> Option<HashMap<String, f64>> {
    let Json::Map(all) = Json::parse(body)? else { return None };
    let bins: HashMap<_, _> = all.into_iter().filter_map(|(id, n)| Some((id, n.number().filter(|n| *n > 0.0)?))).collect();
    (!bins.is_empty()).then_some(bins)
}
pub fn read_bazaar(body: &str) -> Option<HashMap<String, Bazaar>> {
    let Json::Map(all) = Json::parse(body)? else { return None };
    let price = |item: &Json, key| item.get(key).and_then(Json::number).unwrap_or(0.0);
    let bazaar: HashMap<_, _> = all
        .into_iter()
        .map(|(id, item)| (id, Bazaar { buy: price(&item, "buyPrice"), sell: price(&item, "sellPrice") }))
        .filter(|(_, b)| b.buy > 0.0 || b.sell > 0.0)
        .collect();
    (!bazaar.is_empty()).then_some(bazaar)
}

/// What the markets call the item the table knows as `id`, the likeliest first.
pub fn market(data: &Data, id: &str) -> Vec<String> {
    let kind = data.find(id).map(|i| data.item(i).kind);
    let level = id.rsplit_once(';');
    match (kind, level) {
        (Some(Kind::Being), _) => Vec::new(),
        (Some(Kind::Pet), Some((pet, tier))) => {
            let tier = tier.parse().ok().and_then(|n: usize| TIERS.get(n)).unwrap_or(&"");
            [100, 1].map(|n| format!("LVL_{n}_{tier}_{pet}")).into()
        }
        (Some(Kind::Book), Some((name, n))) => vec![format!("ENCHANTMENT_{name}_{n}")],
        (_, Some((name, n))) => match name.strip_prefix("ATTRIBUTE_SHARD_") {
            // The older ones keep the names they came with; the others are called as they show.
            Some(shard) => COSTS.shards.get(shard).map(|id| (*id).to_owned()).or_else(|| {
                let name = crate::data::plain(data.item(data.find(id)?).name).to_uppercase();
                let name = name.trim().strip_suffix(" SHARD")?.replace('\'', "");
                let words: Vec<_> = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
                Some(format!("SHARD_{}", if words == ["PACKRAT"] { "PACKRAT_SKULL".into() } else { words.join("_") }))
            }).into_iter().collect(),
            None if name.ends_with("_RUNE") => vec![format!("{name}_{n}")],
            // A potion's price is that of its many kinds together.
            None => Vec::new(),
        },
        _ => match id.rsplit_once('-') {
            Some((name, n)) if n.parse::<u32>().is_ok() => vec![format!("{name}:{n}")],
            _ => vec![id.to_owned()],
        },
    }
}

/// What the markets call this very stack; `level` is a pet's.
pub fn own_market(tag: &Compound, level: u32) -> Option<String> {
    let id = text(tag, "id")?;
    Some(match id.as_str() {
        "PET" => {
            let pet = text(tag, "petInfo")?;
            let level = [200, 100].into_iter().find(|&n| level >= n).unwrap_or(1);
            format!("LVL_{level}_{}_{}", field(&pet, "tier")?, field(&pet, "type")?)
        }
        "ENCHANTED_BOOK" => {
            let all = levels(tag, "enchantments");
            let [(name, n)] = &all[..] else { return None };
            format!("ENCHANTMENT_{}_{n}", name.to_uppercase())
        }
        "RUNE" | "UNIQUE_RUNE" => {
            let (name, n) = levels(tag, "runes").pop()?;
            format!("{}_RUNE_{n}", name.to_uppercase())
        }
        "ATTRIBUTE_SHARD" => {
            let (name, _) = levels(tag, "attributes").pop()?;
            (*COSTS.shards.get(name.to_uppercase().as_str())?).to_owned()
        }
        "POTION" => return None,
        _ => id,
    })
}
/// The levels in a compound such as `enchantments: {sharpness: 5}`.
fn levels(tag: &Compound, key: &str) -> Vec<(String, i64)> {
    let Some(Tag::Compound(map)) = entry(tag, key) else { return Vec::new() };
    map.iter().filter_map(|(name, n)| Some((name.to_string_lossy().to_string(), whole(n)?))).collect()
}
fn number(tag: &Compound, key: &str) -> i64 {
    entry(tag, key).and_then(whole).unwrap_or(0)
}
fn strings(tag: &Compound, key: &str) -> Vec<String> {
    let Some(Tag::List(all)) = entry(tag, key) else { return Vec::new() };
    all.iter().filter_map(|t| if let Tag::String(s) = t { Some(s.to_string_lossy().to_string()) } else { None }).collect()
}
/// The level in a pet's name, "[Lvl 87] Bat".
pub fn pet_level(name: &str) -> u32 {
    let name = plain(name);
    let after = name.split_once("[Lvl ").map_or("", |s| s.1);
    after.split(']').next().and_then(|n| n.parse().ok()).unwrap_or(1)
}
/// The rarity its description ends with, as its place among `TIERS`.
fn tier(lines: &[String]) -> Option<usize> {
    lines.iter().rev().take(4).find_map(|line| {
        let line = plain(line);
        line.split_whitespace().find_map(|word| TIERS.iter().position(|t| *t == word))
    })
}

/// What was found on an item, the same things together.
struct Tally<'a> {
    prices: &'a Prices,
    data: &'a Data,
    parts: Vec<Applied>,
    coins: f64,
}
impl Tally<'_> {
    fn put(&mut self, name: String, count: f64, each: Option<f64>, enchantment: bool, item: Option<u32>) {
        match self.parts.iter_mut().find(|p| p.name == name && p.each == each) {
            Some(part) => part.count += count,
            None => self.parts.push(Applied { name, count, each, enchantment, item }),
        }
    }
    fn item(&mut self, id: &str, count: f64) {
        if count <= 0.0 {
            return;
        }
        if id == COIN {
            self.coins += count;
            return;
        }
        let name = self.data.find(id).map_or_else(|| format!("§f{}", capitals(id)), |i| self.data.item(i).name.trim().to_owned());
        self.put(name, count, self.prices.one(id).or_else(|| self.prices.of(self.data, id)), false, self.data.find(id));
    }
    fn needs(&mut self, needs: &Needs) {
        needs.iter().for_each(|(id, n)| self.item(id, *n));
    }
    fn enchantment(&mut self, id: &str, name: &str, n: i64) {
        // Of those that grow with use, only the first level was ever bought.
        let name = name.to_lowercase();
        let known = |n: i64| self.data.find(&format!("{};{n}", name.to_uppercase()));
        let icon = known(n).or_else(|| known(1));
        let label = |n: i64| {
            let found = known(n);
            let sign = format!(" {}", roman(n));
            let line = found.and_then(|i| self.data.item(i).lore.split(LINE).find(|l| plain(l).trim_end().ends_with(&sign)));
            line.map_or_else(|| format!("§9{}{sign}", capitals(&name)), |l| l.trim().to_owned())
        };
        if GROWN.iter().any(|g| g.0 == name) {
            let each = self.prices.enchantment(&name, 1);
            return self.put(label(n), 1.0, each, true, icon);
        }
        // Efficiency goes past 5 with Silex, but for the one that comes with it.
        let own = if id == "STONK_PICKAXE" { 6 } else { 5 };
        if name == "efficiency" && n > 5 {
            let (first, each) = (label(5), self.prices.enchantment(&name, 5));
            self.put(first, 1.0, each, true, icon);
            return self.item("SIL_EX", (n - own) as f64);
        }
        let each = self.prices.enchantment(&name, n);
        self.put(label(n), 1.0, each, true, icon);
    }
}

impl Prices {
    pub fn learn(&mut self, news: News) {
        self.news += 1;
        match news {
            News::Bins(bins) => self.bins = bins,
            News::Bazaar(bazaar) => self.bazaar = bazaar,
            News::Npc(npc) => self.npc = npc,
        }
    }
    /// What the bazaar asks and gives for id.
    pub fn bazaar(&self, id: &str) -> Option<Bazaar> {
        self.bazaar.get(id).copied()
    }
    pub fn known(&self) -> bool {
        !self.bins.is_empty() || !self.bazaar.is_empty()
    }
    /// One of what the markets call `id`: what the bazaar gives for it, else the lowest offer.
    fn one(&self, id: &str) -> Option<f64> {
        let bazaar = self.bazaar.get(id).map(|b| if b.sell > 0.0 { b.sell } else { b.buy });
        bazaar.or_else(|| self.bins.get(id).copied())
    }
    /// What a shopkeeper gives for one.
    pub fn npc(&self, id: &str) -> Option<f64> {
        self.npc.get(id).copied()
    }
    /// What one brings, from the players or else from a shopkeeper.
    pub fn any(&self, id: &str) -> Option<f64> {
        self.one(id).or_else(|| self.npc(id))
    }
    /// What one of a stack is worth, all that is on it included; 0 when nobody knows. `item` is
    /// what the table has of it.
    pub fn each(&self, data: &Data, tag: Option<&Compound>, lines: &[String], item: Option<u32>) -> f64 {
        let worth = tag.and_then(|tag| self.worth(data, tag, lines)).map(|w| w.total).filter(|n| *n > 0.0);
        let own = || own_market(tag?, lines.first().map_or(1, |name| pet_level(name))).and_then(|id| self.any(&id));
        let table = || market(data, data.item(item?).id).iter().find_map(|id| self.any(id));
        worth.or_else(own).or_else(table).unwrap_or(0.0)
    }
    /// One of what the item table calls `id`.
    fn of(&self, data: &Data, id: &str) -> Option<f64> {
        market(data, id).iter().find_map(|id| self.one(id))
    }
    /// One of what the table calls `id`: bought, or else made.
    pub fn price_of(&self, data: &Data, id: &str) -> Option<f64> {
        self.of(data, id).or_else(|| self.craft(data, data.find(id)?, 1)).or_else(|| self.npc(id))
    }
    fn enchantment(&self, name: &str, n: i64) -> Option<f64> {
        let one = |n: i64| self.one(&format!("ENCHANTMENT_{}_{n}", name.to_uppercase()));
        let own = one(n);
        // Two of a level make the next, always for an ultimate one, up to 5 for the others.
        let (ultimate, first) = (name.starts_with("ultimate_"), one(1));
        let made = first.filter(|_| (2..=5).contains(&n)).map(|p| p * f64::from(1 << (n - 1)));
        match (own, made) {
            (Some(own), Some(made)) if ultimate => Some(own.min(made)),
            (own, made) => own.or(made),
        }
    }
    /// What making it takes, for what nobody sells.
    fn craft(&self, data: &Data, item: u32, deep: u32) -> Option<f64> {
        let ways = data.ways(item, false).iter().map(|&n| &data.recipes[n as usize]);
        let ways = ways.filter(|r| matches!(r.way, Way::Craft | Way::Forge) && r.made.item == Some(item) && r.made.count > 0.0);
        ways.filter_map(|recipe| {
            let mut sum = 0.0;
            for part in recipe.parts.iter().flatten() {
                let each = match part.id {
                    COIN => 1.0,
                    id => self.of(data, id).or_else(|| part.item.filter(|_| deep > 0).and_then(|i| self.craft(data, i, deep - 1)))?,
                };
                sum += each * part.count;
            }
            (sum > 0.0).then_some(sum / recipe.made.count)
        })
        .min_by(f64::total_cmp)
    }

    /// The lines a tooltip gets for `count` of what the markets call one of `ids`.
    pub fn lines(&self, ids: &[String], count: f64, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let line = |key: &str, each: f64| {
            let unit = if count > 1.0 { format!(" §8({} x{})", coins(each), crate::data::long(count)) } else { String::new() };
            format!("§7{}: §6{} Coins{unit}", say(key), coins(each * count))
        };
        let mut out: Vec<String> = ids.iter().find_map(|id| self.npc.get(id)).map(|&each| line("hql.price.npc", each)).into_iter().collect();
        if let Some(b) = ids.iter().find_map(|id| self.bazaar.get(id)) {
            let both = [("hql.price.buy", b.buy), ("hql.price.sell", b.sell)];
            out.extend(both.into_iter().filter(|p| p.1 > 0.0).map(|(key, each)| line(key, each)));
        } else {
            out.extend(ids.iter().find_map(|id| self.bins.get(id)).map(|&each| line("hql.price.bin", each)));
        }
        out
    }
    /// The lines for an item of the list.
    pub fn listed(&self, data: &Data, item: u32, count: f64, say: &dyn Fn(&str) -> String) -> Vec<String> {
        spaced(self.lines(&market(data, data.item(item).id), count.max(1.0), say))
    }
    /// The lines for a stack: `tag` is what the server says of it, `lines` its name and description.
    pub fn stack(&self, data: &Data, tag: Option<&Compound>, lines: &[String], count: f64, say: &dyn Fn(&str) -> String) -> Vec<String> {
        let Some(tag) = tag.filter(|tag| entry(tag, "id").is_some()) else {
            // A menu shows some with a name only.
            let named = data.shown(lines);
            return named.map(|i| self.listed(data, i, count, say)).unwrap_or_default();
        };
        let id = own_market(tag, lines.first().map_or(1, |name| pet_level(name)));
        let mut out = progress(tag, say);
        out.extend(self.lines(&id.into_iter().collect::<Vec<_>>(), count.max(1.0), say));
        if let Some(worth) = self.worth(data, tag, lines) {
            out.push(format!("§7{}: §6{} Coins", say("hql.price.value"), coins(worth.total)));
        }
        spaced(out)
    }

    /// Everything on an item with its price; `None` when there is nothing on it.
    pub fn worth(&self, data: &Data, tag: &Compound, lines: &[String]) -> Option<Worth> {
        if !self.known() {
            return None;
        }
        let id = text(tag, "id")?;
        let mut on = Tally { prices: self, data, parts: Vec::new(), coins: 0.0 };
        // The rune and the shard a stack is are no more on it than the enchantment of a book.
        let itself = ["RUNE", "UNIQUE_RUNE", "ATTRIBUTE_SHARD", "POTION"].contains(&id.as_str());
        let book = id == "ENCHANTED_BOOK";
        if itself {
            return None;
        }
        for (name, n) in levels(tag, "enchantments") {
            on.enchantment(&id, &name, n);
        }
        let potatoes = number(tag, "hot_potato_count");
        on.item("HOT_POTATO_BOOK", potatoes.min(10) as f64);
        on.item("FUMING_POTATO_BOOK", (potatoes - 10) as f64);
        for (key, what) in [
            ("rarity_upgrades", "RECOMBOBULATOR_3000"),
            ("art_of_war_count", "THE_ART_OF_WAR"),
            ("artOfPeaceApplied", "THE_ART_OF_PEACE"),
            ("farming_for_dummies_count", "FARMING_FOR_DUMMIES"),
            ("wood_singularity_count", "WOOD_SINGULARITY"),
            ("jalapeno_count", "JALAPENO_BOOK"),
            ("mana_disintegrator_count", "MANA_DISINTEGRATOR"),
            ("tuned_transmission", "TRANSMISSION_TUNER"),
            ("ethermerge", "ETHERWARP_CONDUIT"),
            ("ethermerge", "ETHERWARP_MERGER"),
            ("polarvoid", "POLARVOID_BOOK"),
            ("bookworm_books", "BOOKWORM_BOOK"),
            ("wet_book_count", "WET_BOOK"),
            ("levelable_overclocks", "OVERCLOCKER_3000"),
            ("divan_powder_coating", "DIVAN_POWDER_COATING"),
            ("sack_pss", "POCKET_SACK_IN_A_SACK"),
        ] {
            on.item(what, number(tag, key) as f64);
        }
        // It counts the kills made since, however few.
        if entry(tag, "stats_book").is_some() {
            on.item("BOOK_OF_STATS", 1.0);
        }
        for scroll in strings(tag, "ability_scroll") {
            on.item(&scroll, 1.0);
        }
        for booster in strings(tag, "boosters") {
            on.item(&format!("{}_BOOSTER", booster.to_uppercase()), 1.0);
        }
        for key in ["power_ability_scroll", "drill_part_engine", "drill_part_fuel_tank", "drill_part_upgrade_module", "dye_item", "skin"] {
            if let Some(part) = text(tag, key) {
                on.item(&part.to_uppercase(), 1.0);
            }
        }
        if let Some(enrichment) = text(tag, "talisman_enrichment") {
            on.item(&format!("TALISMAN_ENRICHMENT_{}", enrichment.to_uppercase()), 1.0);
        }
        for key in ["hook", "line", "sinker"] {
            if let Some(Tag::Compound(part)) = entry(tag, key)
                && let Some(part) = text(part, "part")
            {
                on.item(&part.to_uppercase(), 1.0);
            }
        }
        for (rune, n) in levels(tag, "runes") {
            on.item(&format!("{};{n}", if rune.ends_with("_RUNE") { rune.to_uppercase() } else { format!("{}_RUNE", rune.to_uppercase()) }), 1.0);
        }
        if let Some(pet) = text(tag, "petInfo") {
            if let Some(held) = field(&pet, "heldItem") {
                on.item(held, 1.0);
            }
            if let Some(skin) = field(&pet, "skin") {
                on.item(&format!("PET_SKIN_{skin}"), 1.0);
            }
        }
        self.reforge(&mut on, tag, lines);
        self.stars(&mut on, tag, &id);
        self.gems(&mut on, tag, &id);

        let coins = std::mem::take(&mut on.coins);
        if coins > 0.0 {
            on.put(FEES.into(), 1.0, Some(coins), false, data.find(COIN));
        }
        let mut parts = on.parts;
        if book && parts.len() < 2 || parts.is_empty() {
            return None;
        }
        if !book {
            let level = lines.first().map_or(1, |name| pet_level(name));
            let table = stack::ids(tag).iter().find_map(|id| data.find(id));
            let each = own_market(tag, level).and_then(|id| self.one(&id));
            let each = each.or_else(|| table.and_then(|item| self.craft(data, item, 3)));
            parts.push(Applied { name: BASE.into(), count: 1.0, each, enchantment: false, item: table });
        }
        // The dearest first, the unknown last; as they came among equals.
        parts.sort_by(|a, b| b.each.is_some().cmp(&a.each.is_some()).then(b.total().total_cmp(&a.total())));
        let total = parts.iter().map(Applied::total).sum();
        Some(Worth { parts, total })
    }
    fn reforge(&self, on: &mut Tally<'_>, tag: &Compound, lines: &[String]) {
        // The reforges of the blacksmith need no stone.
        let Some((stone, fees)) = text(tag, "modifier").and_then(|name| COSTS.reforges.get(name.to_lowercase().as_str())) else { return };
        on.item(stone, 1.0);
        on.coins += tier(lines).and_then(|n| fees.get(n)).copied().unwrap_or(0.0);
    }
    fn stars(&self, on: &mut Tally<'_>, tag: &Compound, id: &str) {
        let stars = number(tag, "upgrade_level").max(number(tag, "dungeon_item_level")).max(0) as usize;
        let costs = COSTS.stars.get(id).or_else(|| COSTS.stars.get(id.strip_prefix("STARRED_")?));
        let Some((essence, each, items)) = costs else { return };
        on.item(&format!("ESSENCE_{essence}"), each.iter().take(stars).sum());
        items.iter().filter(|(star, _)| *star <= stars).for_each(|(_, needs)| on.needs(needs));
        if each.len() == 5 {
            STARS.iter().take(stars.saturating_sub(5)).for_each(|star| on.item(star, 1.0));
        }
    }
    fn gems(&self, on: &mut Tally<'_>, tag: &Compound, id: &str) {
        let Some(Tag::Compound(gems)) = entry(tag, "gems") else { return };
        let mut open = strings(gems, "unlocked_slots");
        for (slot, gem) in gems.iter() {
            let slot = slot.to_string_lossy().to_string();
            let quality = match gem {
                Tag::String(s) => Some(s.to_string_lossy().to_string()),
                Tag::Compound(gem) => text(gem, "quality"),
                _ => None,
            };
            let Some(quality) = quality.filter(|_| !slot.ends_with("_gem")) else { continue };
            // A slot for several kinds says which one it holds beside it.
            let kind = text(gems, &format!("{slot}_gem")).or_else(|| Some(slot.rsplit_once('_')?.0.to_owned()));
            if let Some(kind) = kind {
                on.item(&format!("{quality}_{kind}_GEM"), 1.0);
            }
            if !open.contains(&slot) {
                open.push(slot);
            }
        }
        let costs = COSTS.slots.get(id).or_else(|| COSTS.slots.get(id.strip_prefix("STARRED_")?));
        for (slot, needs) in costs.into_iter().flatten() {
            if open.iter().any(|o| o == slot) {
                on.needs(needs);
            }
        }
    }
}

/// What a third to tenth level takes, combat experience for two of them.
const COMBAT: [u32; 9] = [50_000, 100_000, 250_000, 500_000, 1_000_000, 1_500_000, 2_000_000, 2_500_000, 3_000_000];
const HARVEST: [u32; 9] = [1_000, 5_000, 25_000, 100_000, 250_000, 1_000_000, 2_500_000, 10_000_000, 25_000_000];
/// The enchantments that grow with use: where the item counts it, what the levels from the second
/// on take in all, and what is counted. From the game's wiki, December 2026.
const GROWN: [(&str, &str, [u32; 9], &str); 7] = [
    ("absorb", "absorb_logs_chopped", HARVEST, "hql.grown.logs"),
    ("champion", "champion_combat_xp", COMBAT, "hql.grown.combat"),
    ("compact", "compact_blocks", [100, 500, 1_500, 5_000, 15_000, 50_000, 150_000, 500_000, 1_000_000], "hql.grown.blocks"),
    ("cultivating", "farmed_cultivating", HARVEST, "hql.grown.crops"),
    ("expertise", "expertise_kills", [50, 100, 250, 500, 1_000, 2_500, 5_500, 10_000, 15_000], "hql.grown.creatures"),
    ("hecatomb", "hecatomb_s_runs", [2, 5, 10, 20, 30, 40, 60, 80, 100], "hql.grown.runs"),
    ("toxophilite", "toxophilite_combat_xp", COMBAT, "hql.grown.combat"),
];
/// How far each of them on an item is: "Absorb VIII: 9,272,839/10,000,000 logs".
fn progress(tag: &Compound, say: &dyn Fn(&str) -> String) -> Vec<String> {
    // A book counts nothing.
    if text(tag, "id").as_deref() == Some("ENCHANTED_BOOK") {
        return Vec::new();
    }
    let on = levels(tag, "enchantments");
    let line = |(name, key, steps, what): &(&str, &str, [u32; 9], &str)| {
        let n = on.iter().find(|e| e.0.eq_ignore_ascii_case(name))?.1.max(1);
        let done = match entry(tag, key) {
            Some(Tag::Double(n)) => f64::from_bits(*n),
            Some(Tag::Float(n)) => f64::from(f32::from_bits(*n)),
            Some(n) => whole(n)? as f64,
            None => 0.0,
        };
        let (label, done, what) = (format!("§7{} {}", capitals(name), roman(n)), coins(done.floor()), say(what));
        Some(match steps.get(n as usize - 1) {
            Some(&next) => format!("{label}: §c{done}§7/§c{} §7{what}", coins(f64::from(next))),
            None => format!("{label}: §a{done} §7{what} §6({})", say("hql.grown.max")),
        })
    };
    GROWN.iter().filter_map(line).collect()
}

/// Sets the prices, if any, apart from the rarity above them.
pub fn spaced(mut lines: Vec<String>) -> Vec<String> {
    if !lines.is_empty() {
        lines.insert(0, String::new());
    }
    lines
}

/// The price of one line of the detail, to the million; to the thousand below that.
pub fn rounded(n: f64) -> String {
    match n {
        n if n >= 999_500.0 => format!("{:.0}M", (n / 1e6).round()),
        n if n >= 1e3 => format!("{:.0}K", (n / 1e3).round()),
        n => coins(n),
    }
}

/// An amount in the detail of a value: "130M" when two decimals are enough to say it exactly,
/// else all of it, "170,477,741".
pub fn figure(n: f64) -> String {
    let n = if n >= 100.0 { n.round() } else { n };
    let unit = [(1e9, "B"), (1e6, "M"), (1e3, "K")].into_iter().find(|u| n >= u.0);
    if let Some((unit, sign)) = unit
        && n % (unit / 100.0) == 0.0
    {
        return format!("{}{sign}", n / unit).replace('.', ",");
    }
    coins(n)
}

/// An amount of coins: to the coin, but for the cheapest.
pub fn coins(n: f64) -> String {
    crate::data::long(if n >= 100.0 { n.round() } else { (n * 10.0).round() / 10.0 })
}
