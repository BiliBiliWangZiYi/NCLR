//! Attribute shards: in the Attribute Menu, those that are the cheapest to bring to their most and
//! how many are missing; in the Hunting Box, what those kept there are worth.

use crate::data::{LINE, brief, long, plain};
use crate::essence::unroman;
use crate::json::Json;
use crate::paint::{self, Painter, Rect, inside, overlaps};
use crate::price::{Prices, market};
use crate::ui::{Action, World};
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

/// How many shards each level takes, by rarity: common first. From the NotEnoughUpdates item repository.
const LEVELS: [[u32; 10]; 5] = [
    [1, 3, 5, 6, 7, 8, 10, 14, 18, 24],
    [1, 2, 3, 4, 5, 6, 7, 8, 12, 16],
    [1, 2, 3, 3, 4, 4, 5, 6, 8, 12],
    [1, 1, 2, 2, 3, 3, 4, 4, 5, 7],
    [1, 1, 1, 2, 2, 2, 3, 3, 4, 5],
];
const TIERS: [&str; 5] = ["COMMON", "UNCOMMON", "RARE", "EPIC", "LEGENDARY"];
/// How often the open menu is read, in milliseconds.
const LOOK: u64 = 250;

pub struct Shard {
    /// What it gives: "Accessory Size".
    pub attribute: String,
    /// "Hideonring Shard", and with the `§` of its rarity.
    pub name: &'static str,
    coloured: &'static str,
    /// What the table of items calls it, and what a profile calls its attribute.
    pub item: &'static str,
    pub id: String,
    lore: &'static str,
    pub tier: usize,
    /// What the bazaar calls it.
    pub market: String,
}
impl Shard {
    /// Its attribute and what that does at its first level, as the shard itself says it.
    pub fn about(&self) -> impl Iterator<Item = &'static str> {
        self.lore.split(LINE).take_while(|line| !plain(line).trim().is_empty() && !line.contains("You can Syphon"))
    }
    /// "RARE FOREST SHARD (ID R34)", with its colours.
    pub fn kind(&self) -> &'static str {
        self.lore.rsplit(LINE).next().unwrap_or("")
    }
    /// Whether `asked`, in small letters, is all in its names, what it does or its rarity.
    pub fn is(&self, asked: &str) -> bool {
        let about: Vec<_> = self.about().map(plain).collect();
        let all = format!("{} {} {}", self.name, about.join(" "), plain(self.kind())).to_lowercase();
        asked.split_whitespace().all(|word| all.contains(word))
    }
    /// The level so many shards give, how many went into the next one and how many that takes: 0
    /// at the most.
    pub fn level(&self, syphoned: u32) -> (usize, u32, u32) {
        let mut left = syphoned;
        for (level, &need) in LEVELS[self.tier].iter().enumerate() {
            if left < need {
                return (level, left, need);
            }
            left -= need;
        }
        (LEVELS[self.tier].len(), 0, 0)
    }
    /// How many bring it to its most.
    pub fn most(&self) -> u32 {
        LEVELS[self.tier].iter().sum()
    }
    pub fn short(&self) -> &'static str {
        self.coloured.strip_suffix(" Shard").unwrap_or(self.coloured)
    }
}
pub static ALL: LazyLock<Vec<Shard>> = LazyLock::new(|| {
    let data = &*crate::DATA;
    data.items.iter().filter(|i| i.id.starts_with("ATTRIBUTE_SHARD_")).filter_map(|item| {
        let mut lines = item.lore.split(LINE);
        let first = plain(lines.next()?);
        let last = plain(lines.next_back()?);
        Some(Shard {
            attribute: first.trim().rsplit_once(' ').map_or(first.trim(), |f| f.0).to_owned(),
            // Its colour is the only code in it.
            name: item.name.rsplit_once('§').map_or(item.name, |n| n.1.trim_start_matches(|c: char| c.is_ascii_hexdigit() && !c.is_uppercase())).trim(),
            coloured: item.name,
            item: item.id,
            lore: item.lore,
            id: item.id.trim_start_matches("ATTRIBUTE_SHARD_").split(';').next()?.to_lowercase(),
            tier: last.split_whitespace().find_map(|w| TIERS.iter().position(|t| *t == w))?,
            market: market(data, item.id).into_iter().next()?,
        })
    }).collect()
});
/// Which shard a name stands for: its own or its attribute's, with or without a level.
static NAMES: LazyLock<HashMap<String, usize>> = LazyLock::new(|| {
    let mut names = HashMap::new();
    for (n, shard) in ALL.iter().enumerate() {
        names.insert(shard.attribute.to_lowercase(), n);
    }
    for (n, shard) in ALL.iter().enumerate() {
        names.entry(shard.name.trim_end_matches(" Shard").to_lowercase()).or_insert(n);
    }
    names
});
/// The shard `text` names, and the level after it.
fn named(text: &str) -> Option<(usize, usize)> {
    let text = plain(text);
    let text = text.trim();
    let text = text.strip_suffix(" Shard").unwrap_or(text);
    let find = |name: &str| NAMES.get(name.trim().to_lowercase().as_str()).copied();
    let cut = || text.rsplit_once(' ').and_then(|(name, sign)| Some((find(name)?, unroman(sign)?)));
    find(text).map(|n| (n, 0)).or_else(cut)
}
fn number(text: &str) -> Option<u32> {
    text.trim().replace(',', "").parse().ok()
}
/// What an attribute of the menu still takes to be at its most.
pub fn missing(lines: &[String]) -> Option<(usize, u32)> {
    let (name, lore) = lines.split_first()?;
    let (n, level) = named(name)?;
    let costs = &LEVELS[ALL[n].tier];
    let next = lore.iter().find_map(|line| {
        let line = plain(line);
        let count = line.trim().strip_prefix("Syphon ")?.split_whitespace().next()?.to_owned();
        number(&count)
    });
    match next {
        // The next level may be begun already.
        Some(next) => Some((n, next + costs.iter().skip(level + 1).sum::<u32>())),
        None => (level >= costs.len()).then_some((n, 0)),
    }
}
/// How many of a shard the Hunting Box says it holds.
pub fn held(lines: &[String]) -> Option<(usize, u32)> {
    let owned = lines.iter().find_map(|line| {
        let line = plain(line);
        let count = line.trim().strip_prefix("Owned:")?.split_whitespace().next()?.to_owned();
        number(&count)
    })?;
    let (n, _) = lines.iter().take(6).find_map(|line| named(line))?;
    Some((n, owned))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Open {
    Attributes,
    Box,
}
/// The menu titled `title`, its page and how many there are.
pub fn titled(title: &str) -> Option<(Open, u32, u32)> {
    let title = title.trim();
    let (open, rest) = if let Some(rest) = title.strip_suffix("Attribute Menu") { (Open::Attributes, rest) } else { (Open::Box, title.strip_suffix("Hunting Box")?) };
    let page = rest.trim().trim_start_matches('(').trim_end_matches(')').split_once('/').and_then(|(a, b)| Some((number(a)?, number(b)?)));
    let (page, of) = page.unwrap_or((1, 1));
    (rest.trim().is_empty() || page <= of).then_some((open, page, of))
}

/// A line of the panel: what shows, what a click buys and what the pointer tells.
struct Row {
    left: String,
    right: String,
    shard: usize,
    tip: Vec<String>,
}

#[derive(Default)]
pub struct Shards {
    file: String,
    changed: bool,
    pub open: Option<Open>,
    looked: u64,
    /// How many each attribute seen still takes.
    missing: BTreeMap<usize, u32>,
    /// What each page of the box holds, those since the game started; what was kept before; and how
    /// many pages there are.
    pages: BTreeMap<u32, Vec<(usize, u32)>>,
    before: BTreeMap<usize, u32>,
    of: u32,
    scroll: usize,
    view: Rect,
}
impl Shards {
    /// Goes by the profile whose file is `file`.
    pub fn at(&mut self, world: &dyn World, file: String) {
        if file == self.file {
            return;
        }
        self.save(world);
        *self = Self { file, open: self.open, ..Self::default() };
        let kept = world.load(&self.file).and_then(|text| Json::parse(&text));
        let read = |key: &str| -> BTreeMap<usize, u32> {
            let Some(Json::Map(all)) = kept.as_ref().and_then(|k| k.get(key)) else { return BTreeMap::new() };
            all.iter().filter_map(|(id, count)| {
                Some((ALL.iter().position(|s| s.market == *id)?, count.number().filter(|n| (0.0..1e9).contains(n))? as u32))
            }).collect()
        };
        (self.missing, self.before) = (read("missing"), read("box"));
    }
    pub fn save(&mut self, world: &dyn World) {
        if !std::mem::take(&mut self.changed) || self.file.is_empty() {
            return;
        }
        let list = |all: &BTreeMap<usize, u32>| all.iter().map(|(n, count)| format!("\"{}\":{count}", ALL[*n].market)).collect::<Vec<_>>().join(",");
        world.keep(&self.file, &format!("{{\"missing\":{{{}}},\"box\":{{{}}}}}", list(&self.missing), list(&self.held())));
    }
    pub fn looks(&mut self, now: u64) -> bool {
        let due = now.saturating_sub(self.looked) >= LOOK;
        if due {
            self.looked = now;
        }
        due
    }
    /// The items of the open menu, name and description of each.
    pub fn learn(&mut self, (open, page, of): (Open, u32, u32), items: &[Vec<String>]) {
        if self.open != Some(open) {
            self.scroll = 0;
        }
        self.open = Some(open);
        match open {
            Open::Attributes => {
                for (n, count) in items.iter().filter_map(|lines| missing(lines)) {
                    self.changed |= self.missing.insert(n, count) != Some(count);
                }
            }
            Open::Box => {
                let all: Vec<_> = items.iter().filter_map(|lines| held(lines)).collect();
                if self.pages.get(&page) != Some(&all) {
                    self.pages.insert(page, all);
                    self.changed = true;
                }
                self.of = of;
            }
        }
    }
    /// How many an attribute seen still takes.
    pub fn left(&self, shard: usize) -> Option<u32> {
        self.missing.get(&shard).copied()
    }
    /// How many of each shard are in the box.
    fn held(&self) -> BTreeMap<usize, u32> {
        let whole = self.of > 0 && (1..=self.of).all(|n| self.pages.contains_key(&n));
        let mut all = if whole { BTreeMap::new() } else { self.before.clone() };
        for (page, held) in &self.pages {
            if *page <= self.of {
                all.extend(held.iter().copied());
            }
        }
        all
    }
    pub fn wheel(&mut self, mouse: [f32; 2], up: f32) -> bool {
        let over = self.open.is_some() && inside(self.view, mouse);
        if over {
            self.scroll = if up > 0.0 { self.scroll.saturating_sub(3) } else { self.scroll + 3 };
        }
        over
    }

    fn rows(&self, open: Open, prices: &Prices, say: &dyn Fn(&str) -> String) -> (Vec<String>, Vec<Row>) {
        let held = self.held();
        let money = |n: f64| if n > 0.0 { brief(n) } else { "?".into() };
        let price = |n: usize| prices.bazaar(&ALL[n].market).unwrap_or(crate::price::Bazaar { buy: 0.0, sell: 0.0 });
        let tip = |n: usize, more: Vec<String>| {
            let (shard, price) = (&ALL[n], price(n));
            let mut lines = vec![shard.coloured.to_owned(), format!("§6{}", shard.attribute), String::new()];
            lines.push(format!("§7{} : §6{} Coins", say("hql.shards.buy"), long(price.buy.round())));
            lines.push(format!("§7{} : §6{} Coins", say("hql.shards.sell"), long(price.sell.round())));
            lines.extend(more);
            lines.extend([String::new(), format!("§e{}", say("hql.shards.click"))]);
            lines
        };
        match open {
            Open::Attributes => {
                let mut all: Vec<_> = self.missing.iter().filter(|m| *m.1 > 0).map(|(&n, &missing)| {
                    let own = held.get(&n).copied().unwrap_or(0);
                    let need = missing.saturating_sub(own);
                    (n, missing, own, need, f64::from(need) * price(n).buy)
                }).collect();
                // Those nobody sells come last.
                all.sort_by(|a, b| (a.3 > 0 && a.4 <= 0.0, a.4).partial_cmp(&(b.3 > 0 && b.4 <= 0.0, b.4)).unwrap_or(std::cmp::Ordering::Equal));
                let done = self.missing.len() - all.len();
                let head = vec![
                    format!("§7{} : §a{done}§7/{}", say("hql.shards.maxed"), ALL.len()),
                    format!("§7{} : §f{}", say("hql.shards.missing"), long(all.iter().map(|a| f64::from(a.3)).sum())),
                    format!("§7{} : §6{} Coins", say("hql.shards.total"), money(all.iter().map(|a| a.4).sum())),
                ];
                let rows = all.into_iter().map(|(n, missing, own, need, cost)| Row {
                    left: format!("{} §7x{need}", ALL[n].short()),
                    right: if need == 0 { format!("§a{}", say("hql.shards.ready")) } else { format!("§6{}", money(cost)) },
                    shard: n,
                    tip: tip(n, vec![format!("§7{} : §f{missing}", say("hql.shards.to_max")), format!("§7{} : §f{own}", say("hql.shards.in_box"))]),
                }).collect();
                (head, rows)
            }
            Open::Box => {
                let mut all: Vec<_> = held.into_iter().filter(|h| h.1 > 0).map(|(n, count)| (n, count, price(n))).collect();
                all.sort_by(|a, b| (f64::from(b.1) * b.2.sell).total_cmp(&(f64::from(a.1) * a.2.sell)));
                let sum = |each: &dyn Fn(crate::price::Bazaar) -> f64| all.iter().map(|a| f64::from(a.1) * each(a.2)).sum::<f64>();
                let head = vec![
                    format!("§7{} : §f{}", say("hql.shards.count"), long(all.iter().map(|a| f64::from(a.1)).sum())),
                    format!("§7{} : §6{} Coins", say("hql.shards.sell"), money(sum(&|p| p.sell))),
                    format!("§7{} : §6{} Coins", say("hql.shards.buy"), money(sum(&|p| p.buy))),
                ];
                let rows = all.iter().map(|&(n, count, price)| Row {
                    left: format!("{} §7x{count}", ALL[n].short()),
                    right: format!("§6{}", money(f64::from(count) * price.sell)),
                    shard: n,
                    tip: {
                        let missing = self.missing.get(&n).map(|m| format!("§7{} : §f{m}", say("hql.shards.to_max")));
                        tip(n, std::iter::once(format!("§7{} : §f{count}", say("hql.shards.in_box"))).chain(missing).collect())
                    },
                }).collect();
                (head, rows)
            }
        }
    }
    /// The panel left of the menu at `menu`, clear of `taken`.
    pub fn draw(&mut self, p: &mut Painter<'_, Action>, world: &dyn World, menu: Rect, taken: &[Rect], prices: &Prices, cookie: bool) {
        let Some(open) = self.open else { return };
        let high = p.draw.size()[1];
        let wide = (menu[0] - 8.0).min(190.0).floor();
        if wide < 90.0 {
            return;
        }
        let mut left = (menu[0] - 4.0 - wide).floor();
        // The buttons of the player's own beside the menu.
        if taken.iter().any(|t| overlaps(*t, [left, 4.0, wide, high - 8.0]) && t[0] + t[2] / 2.0 > left + wide / 2.0) && left >= 22.0 {
            left -= 20.0;
        }
        let (head, rows) = self.rows(open, prices, &|key| world.say(key));
        let title = world.say(if open == Open::Attributes { "hql.shards.attributes" } else { "hql.shards.box" });
        let mut note = Vec::new();
        if open == Open::Attributes && self.missing.len() < ALL.len() {
            note = p.wrap(&world.say("hql.shards.seen").replace("{}", &format!("{}/{}", self.missing.len(), ALL.len())), wide - 10.0);
        } else if open == Open::Box && (self.pages.len() as u32) < self.of {
            note = p.wrap(&world.say("hql.shards.pages").replace("{}", &format!("{}/{}", self.pages.len(), self.of)), wide - 10.0);
        }
        let top = 20.0 + (head.len() + note.len()) as f32 * 10.0;
        let fit = (((high - 8.0 - top - 5.0) / 10.0).floor().max(1.0) as usize).min(rows.len());
        self.scroll = self.scroll.min(rows.len() - fit);
        let tall = top + fit as f32 * 10.0 + 4.0;
        let y = (menu[1] + (menu[3] - tall) / 2.0).clamp(4.0, (high - 4.0 - tall).max(4.0)).floor();
        self.view = [left, y, wide, tall];
        p.framed(self.view, paint::EDGE, paint::WINDOW);
        p.zone(self.view, Action::Window);
        p.text(&title, left + 5.0, y + 5.0, paint::ORANGE);
        for (n, line) in head.iter().enumerate() {
            p.rich(line, left + 5.0, y + 16.0 + n as f32 * 10.0, wide - 8.0);
        }
        for (n, line) in note.iter().enumerate() {
            p.text(line, left + 5.0, y + 16.0 + (head.len() + n) as f32 * 10.0, paint::FAINT);
        }
        p.fill([left + 5.0, y + top - 3.0, wide - 10.0, 1.0], paint::EDGE);
        let mut over = None;
        for (n, row) in rows.iter().skip(self.scroll).take(fit).enumerate() {
            let line = [left + 2.0, y + top + n as f32 * 10.0, wide - 4.0, 10.0];
            if p.hover(line) {
                p.fill(line, paint::RAISED);
                over = Some(row);
            }
            if cookie {
                p.zone(line, Action::Bazaar(ALL[row.shard].name));
            }
            let price = p.width(&plain(&row.right));
            p.rich(&row.left, line[0] + 3.0, line[1] + 1.0, wide - 14.0 - price);
            p.rich(&row.right, line[0] + line[2] - 3.0 - price, line[1] + 1.0, price + 1.0);
        }
        if rows.len() > fit {
            let track = [left + wide - 2.0, y + top, 1.0, fit as f32 * 10.0];
            let part = fit as f32 / rows.len() as f32;
            let at = self.scroll as f32 / (rows.len() - fit) as f32;
            let knob = (track[3] * part).max(6.0);
            p.fill([track[0], track[1] + ((track[3] - knob) * at).round(), 1.0, knob], paint::ORANGE);
        }
        if let Some(row) = over {
            let mut tip = row.tip.clone();
            if !cookie {
                tip.pop();
                tip.push(format!("§c{}", world.say("hql.essence.cookie")));
            }
            let lines: Vec<_> = tip.iter().map(|line| paint::styled(line)).collect();
            let _ = p.draw.gui_tooltip(&lines, p.mouse);
        }
    }
}
