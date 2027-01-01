//! Money: the orders of the Bazaar, the warnings before a bad sale, the price to sell at, what the
//! Forge, Kat, the bits and the minions bring, the limit of the shopkeepers, the coins an hour,
//! and how a price went.
//!
//! What the minions give is what the wiki says; how prices went is asked of sky.coflnet.com by the
//! name of the item alone, and only when the player opens the graph.

use crate::data::{Data, Kind, Crafting, Way, brief, long, plain, time};
use crate::digs::held_id;
use crate::paint::{self, Painter, Rect};
use crate::plots::number;
use crate::price::{Bazaar, Prices, market};
use crate::ui::World;
use crate::zones::{self, Cx, Heard, Menu, Sheet, Sight};
use crate::{DATA, Game, haul, json, on, stack, ui};
use mod_api::{ClientHost, Compound, ItemStack, Tag};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// What the shopkeepers take in a day, in coins.
pub const LIMIT: f64 = 500e6;
/// What is worth so much is not thrown or sold at the first press.
pub const DEAR: f64 = 1e6;
/// How long the second press may take, in milliseconds.
const AGAIN: u64 = 2500;
/// What a Booster Cookie gives in bits before any bonus.
const COOKIE: f64 = 4800.0;
const TIERS: [&str; 6] = ["COMMON", "UNCOMMON", "RARE", "EPIC", "LEGENDARY", "MYTHIC"];
/// What a minion gives each time, on average.
const YIELDS: &str = "Acacia=Acacia Log*4;Birch=Birch Log*4;Blaze=Blaze Rod*1;Cactus=Cactus*3;Carrot=Carrot*3;Cave Spider=Spider Eye*1,String*1;Chicken=Raw Chicken*1,Feather*1;Clay=Clay Ball*4;Coal=Coal*1;Cobblestone=Cobblestone*1;Cocoa Beans=Cocoa Beans*3;Cod=Raw Cod*1;Copper=Copper Ingot*1;Cow=Raw Beef*1,Leather*1;Creeper=Gunpowder*1;Dark Oak=Dark Oak Log*4;Diamond=Diamond*1;Emerald=Emerald*1;Enderman=Ender Pearl*1;End Stone=End Stone*1;Fishing=Raw Cod*.54,Raw Salmon*.225,Pufferfish*.117,Tropical Fish*.036,Prismarine Crystals*.02734,Prismarine Shard*.02734,Sponge*.02734;Flower=Dandelion*.35,Poppy*.15,Allium*.0455,Azure Bluet*.0455,Blue Orchid*.0455,Oxeye Daisy*.0455,Red Tulip*.0455,Orange Tulip*.0455,White Tulip*.0455,Pink Tulip*.0455,Lilac*.0455,Peony*.0455,Rose Bush*.0455;Ghast=Ghast Tear*1;Glowstone=Glowstone Dust*3;Gold=Gold Ore*1;Gravel=Gravel*1;Hard Stone=Hard Stone*2;Ice=Ice*1;Inferno=Crude Gabagool*1;Iron=Iron Ore*1;Jungle=Jungle Log*4;Lapis=Lapis Lazuli*6;Lily Pad=Lily Pad*1;Magma Cube=Magma Cream*2;Melon=Melon Slice*5;Mithril=Mithril*2;Mushroom=Red Mushroom*.5,Brown Mushroom*.5;Mycelium=Mycelium*1;Nether Wart=Nether Wart*2.5;Oak=Oak Log*4;Obsidian=Obsidian*1;Pig=Raw Porkchop*1;Potato=Potato*3;Pufferfish=Pufferfish*1;Pumpkin=Pumpkin*1;Quartz=Nether Quartz*1;Rabbit=Raw Rabbit*1,Rabbit's Foot*.7,Rabbit Hide*.7;Redstone=Redstone Dust*4.5;Red Sand=Red Sand*1;Revenant=Rotten Flesh*3.16,Diamond*.2;Salmon=Raw Salmon*1;Sand=Sand*1;Sheep=Raw Mutton*1,White Wool*1;Skeleton=Bone*1;Slime=Slimeball*2;Snow=Snowball*4;Spider=String*1,Spider Eye*1;Sponge=Sponge*1;Spruce=Spruce Log*4;Squid=Ink Sac*1;Sugar Cane=Sugar Cane*3;Sunflower=Sunflower*1,Moonflower*1;Sven=Leather*3.08,Raw Mutton*.4,Gold Ingot*.2;Tarantula=String*3.16,Spider Eye*1,Iron Ingot*.2;Tropical Fish=Tropical Fish*1;Vampire=Hemovibe*1;Voidling=Obsidian*2.5,Nether Quartz*.4,Enchanted Ender Pearl*.000625;Wheat=Wheat*1,Seeds*1.5;Zombie=Rotten Flesh*1,Poisonous Potato*.05,Carrot*.025,Potato*.025";
/// What the wiki calls some of them, and the table's name.
const CALLED: [(&str, &str); 24] = [
    ("Cactus", "CACTUS"), ("Brown Mushroom", "BROWN_MUSHROOM"),
    ("Raw Cod", "RAW_FISH"), ("Raw Salmon", "RAW_FISH-1"), ("Tropical Fish", "RAW_FISH-2"), ("Pufferfish", "RAW_FISH-3"),
    ("Acacia Log", "LOG_2"), ("Dark Oak Log", "LOG_2-1"), ("Oak Log", "LOG"), ("Spruce Log", "LOG-1"), ("Birch Log", "LOG-2"), ("Jungle Log", "LOG-3"),
    ("Ink Sac", "INK_SACK"), ("Lapis Lazuli", "INK_SACK-4"), ("Cocoa Beans", "INK_SACK-3"), ("Raw Rabbit", "RABBIT"), ("Raw Porkchop", "PORK"),
    ("White Wool", "WOOL"), ("Red Sand", "SAND-1"), ("Lily Pad", "WATER_LILY"), ("Mycelium", "MYCEL"), ("Nether Wart", "NETHER_STALK"), ("Mithril", "MITHRIL_ORE"), ("Rabbit's Foot", "RABBIT_FOOT"),
];

/// What the minion named so gives each time.
pub fn yields(minion: &str) -> Option<Vec<(&'static str, f64)>> {
    let all = YIELDS.split(';').find_map(|m| m.split_once('=').filter(|m| m.0 == minion))?.1;
    Some(all.split(',').filter_map(|d| d.split_once('*')).filter_map(|(name, n)| Some((name, n.parse().ok()?))).collect())
}
/// What the table calls an item the wiki names so.
pub fn known(data: &Data, name: &str) -> Option<String> {
    let own = CALLED.iter().find(|c| c.0 == name).map(|c| c.1.to_owned()).filter(|id| data.find(id).is_some());
    own.or_else(|| haul::id(data, name))
}
/// The most one brings, as it is or pressed into the next thing it makes: how much, and of what
/// when it is pressed.
pub fn best(data: &Data, prices: &Prices, id: &str) -> (f64, Option<u32>) {
    let sells = |id: &str| {
        let ids = market(data, id);
        let of = |get: &dyn Fn(&str) -> Option<f64>| ids.iter().find_map(|id| get(id)).unwrap_or(0.0);
        of(&|id| prices.any(id)).max(of(&|id| prices.npc(id)))
    };
    let mut top = (sells(id), None);
    let Some(item) = data.find(id) else { return top };
    for n in data.ways(item, true) {
        let recipe = &data.recipes[*n as usize];
        let alone = recipe.way == Way::Craft && recipe.parts.iter().flatten().all(|p| p.item == Some(item));
        let takes: f64 = recipe.parts.iter().flatten().map(|p| p.count).sum();
        if let Some(made) = recipe.made.item.filter(|_| alone && takes > 0.0 && recipe.made.id.contains("ENCHANTED")) {
            let each = sells(recipe.made.id) * recipe.made.count / takes;
            if each > top.0 {
                top = (each, Some(made));
            }
        }
    }
    top
}
/// What a minion brings in a day, resting `rests` seconds between actions: every other one gives.
pub fn daily(data: &Data, prices: &Prices, minion: &str, rests: f64) -> Option<(f64, Vec<(String, f64, f64)>)> {
    if rests <= 0.0 {
        return None;
    }
    let times = 86_400.0 / (rests * 2.0);
    let each: Vec<_> = yields(minion)?.into_iter().map(|(name, n)| {
        let (worth, pressed) = known(data, name).map_or((0.0, None), |id| best(data, prices, &id));
        (pressed.map_or_else(|| name.to_owned(), |i| data.item(i).name.to_owned()), n * times, n * times * worth)
    }).collect();
    Some((each.iter().map(|e| e.2).sum(), each))
}
/// The seconds "Time Between Actions: 14s" says.
fn rests(lines: &[String]) -> Option<f64> {
    lines.iter().find_map(|l| plain(l).trim().strip_prefix("Time Between Actions: ")?.trim_end_matches('s').parse().ok())
}
/// "Cobblestone Minion XI": its family and its tier.
pub fn minion(name: &str) -> Option<(&str, usize)> {
    let (family, tier) = name.trim().split_once(" Minion")?;
    let tier = tier.trim();
    Some((family, if tier.is_empty() { 1 } else { crate::essence::unroman(tier)? }))
}

/// An order of the Bazaar.
#[derive(Clone, Debug, PartialEq)]
pub struct Order {
    pub slot: usize,
    pub sells: bool,
    pub name: String,
    pub amount: f64,
    /// How much of it is done, of 1.
    pub done: f64,
    pub price: f64,
    pub claims: bool,
}
impl Order {
    /// What an item of the menu says of an order.
    pub fn read(slot: usize, lines: &[String]) -> Option<Self> {
        let name = lines.first()?.trim();
        let (sells, name) = name.strip_prefix("SELL ").map(|n| (true, n)).or_else(|| name.strip_prefix("BUY ").map(|n| (false, n)))?;
        let after = |start: &str| lines.iter().find_map(|l| l.trim().strip_prefix(start)).map(str::trim);
        let amount = after("Order amount:").or_else(|| after("Offer amount:")).and_then(|n| number(n.trim_end_matches('x')))?;
        let price = after("Price per unit:").and_then(|n| number(n.trim_end_matches(" coins").trim_end_matches(" Coins")))?;
        let done = after("Filled:").and_then(|f| {
            let share = f.rsplit(' ').next()?.trim_end_matches('!').trim_end_matches('%');
            share.parse::<f64>().ok().map(|n| n / 100.0)
        });
        Some(Self { slot, sells, name: name.to_owned(), amount, done: done.unwrap_or(0.0), price, claims: lines.iter().any(|l| l.contains(" to claim!")) })
    }
    fn write(&self) -> String {
        format!("{}|{}|{}|{}|{}|{}", u8::from(self.sells), self.name, self.amount, self.done, self.price, u8::from(self.claims))
    }
    fn parse(text: &str) -> Option<Self> {
        let [sells, name, amount, done, price, claims] = text.split('|').collect::<Vec<_>>()[..] else { return None };
        Some(Self { slot: 0, sells: sells == "1", name: name.to_owned(), amount: amount.parse().ok()?, done: done.parse().ok()?, price: price.parse().ok()?, claims: claims == "1" })
    }
    /// Whether someone asks for less, or gives more.
    pub fn beaten(&self, now: Bazaar) -> bool {
        if self.done >= 1.0 {
            return false;
        }
        if self.sells { now.buy > 0.0 && now.buy < self.price - 0.09 } else { now.sell > self.price + 0.09 }
    }
}
/// "[Bazaar] Buy Order Setup! 64x Enchanted Coal for 12,345 Coins.": an order that starts.
pub fn placed(said: &str) -> Option<Order> {
    let said = said.strip_prefix("[Bazaar] ")?;
    let (sells, rest) = said.strip_prefix("Buy Order Setup! ").map(|r| (false, r)).or_else(|| said.strip_prefix("Sell Offer Setup! ").map(|r| (true, r)))?;
    let (amount, rest) = rest.split_once("x ")?;
    let (name, coins) = rest.rsplit_once(" for ")?;
    let amount = number(amount)?;
    let price = number(coins.trim_end_matches('.').trim_end_matches(" coins").trim_end_matches(" Coins"))? / amount.max(1.0);
    Some(Order { slot: 0, sells, name: name.to_owned(), amount, done: 0.0, price, claims: false })
}
/// "[Bazaar] Your Buy Order for 64x Enchanted Coal was filled!": whether it sells, and the name.
pub fn filled(said: &str) -> Option<(bool, &str)> {
    let rest = said.strip_prefix("[Bazaar] Your ")?.strip_suffix(" was filled!")?;
    let (kind, rest) = rest.split_once(" for ")?;
    Some((kind.starts_with("Sell"), rest.split_once("x ")?.1))
}
/// What the Bazaar asks and gives for what is named `name`.
fn asked(prices: &Prices, name: &str) -> Option<Bazaar> {
    let id = haul::id(&DATA, name).or_else(|| DATA.shown(&["Enchanted Book".into(), name.to_owned()]).map(|i| DATA.item(i).id.to_owned()))?;
    prices.bazaar(&id).or_else(|| market(&DATA, &id).iter().find_map(|id| prices.bazaar(id)))
}
/// What it costs to make something, all that goes in bought, and what it then sells for: a pet
/// at its first level.
pub fn makes(data: &Data, prices: &Prices, recipe: &Crafting) -> Option<(f64, f64)> {
    let of = |id: &str| {
        if id == "SKYBLOCK_COIN" {
            return Some(1.0);
        }
        let pet = id.rsplit_once(';').filter(|_| data.find(id).is_some_and(|i| data.item(i).kind == Kind::Pet));
        if let Some((pet, tier)) = pet {
            return prices.any(&format!("LVL_1_{}_{pet}", TIERS.get(tier.parse::<usize>().ok()?)?));
        }
        prices.price_of(data, id)
    };
    let cost = recipe.parts.iter().flatten().map(|p| Some(of(p.id)? * p.count)).sum::<Option<f64>>()?;
    let made = of(recipe.made.id)? * recipe.made.count;
    (cost > 0.0 && made > 0.0).then_some((cost, made))
}
/// A profit with its sign and its colour.
pub fn profit(n: f64) -> String {
    if n < 0.0 { format!("§c-{}", brief(-n)) } else { format!("§a+{}", brief(n)) }
}
/// The bits something costs, by the lines under "Cost".
pub fn bits(lines: &[String]) -> Option<f64> {
    let at = lines.iter().position(|l| l.trim() == "Cost")?;
    lines[at + 1..].iter().take_while(|l| !l.trim().is_empty()).find_map(|l| number(l.trim().strip_suffix(" Bits")?))
}
/// The colour of a dyed item.
pub fn dye(patch: &Compound) -> Option<u32> {
    let tag = stack::entry(patch, "minecraft:dyed_color")?;
    let own = if let Tag::Compound(map) = tag { stack::entry(map, "rgb").and_then(stack::whole) } else { stack::whole(tag) };
    own.map(|n| n as u32 & 0xFF_FFFF)
}
/// The purse a row of the scoreboard tells.
pub fn purse(row: &str) -> Option<f64> {
    let line = plain(row);
    let rest = line.trim().strip_prefix("Purse: ").or_else(|| line.trim().strip_prefix("Piggy: "))?;
    number(rest.split(' ').next()?)
}
/// Coins put in the bank, or taken out of it, below 0.
pub fn banked(said: &str) -> Option<f64> {
    let (rest, by) = said.strip_prefix("You have deposited ").map(|r| (r, 1.0)).or_else(|| said.strip_prefix("You have withdrawn ").map(|r| (r, -1.0)))?;
    Some(number(rest.split(" coins").next()?)? * by)
}
/// The first tier of a minion that was not made yet, in the menu that tells them.
pub fn unmade(lines: &[String]) -> Option<usize> {
    lines.iter().filter(|l| l.contains('✖')).find_map(|l| crate::essence::unroman(l.split("Tier ").nth(1)?.split_whitespace().next()?))
}

/// How a price went, by what the markets call the item.
#[derive(Default)]
struct Graphs {
    asked: String,
    number: u64,
    known: HashMap<String, Vec<f64>>,
}
static GRAPHS: LazyLock<Mutex<Graphs>> = LazyLock::new(Mutex::default);
fn graphs() -> MutexGuard<'static, Graphs> {
    GRAPHS.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Where the numbers of these questions start.
const GRAPH: u64 = 0x4752_0000;
/// The prices in an answer, the oldest first.
pub fn went(body: &str) -> Option<Vec<f64>> {
    let all = json::Json::parse(body)?;
    let mut points: Vec<(&str, f64)> = all.list()?.iter().filter_map(|p| Some((p.get("time")?.text()?, p.get("avg")?.number()?))).collect();
    points.sort_by(|a, b| a.0.cmp(b.0));
    Some(points.into_iter().map(|p| p.1).filter(|n| *n > 0.0).collect())
}
/// Hears an answer: whether it was for a graph.
pub fn answered(token: u64, body: Option<&str>) -> bool {
    let mut g = graphs();
    if token < GRAPH || token > GRAPH + 0xFFFF {
        return false;
    }
    if token == g.number {
        let of = g.asked.clone();
        g.known.insert(of, body.and_then(went).unwrap_or_default());
    }
    true
}
/// Draws how the price of the item the table calls `id` went over the week.
pub fn draw_graph<A: Clone>(p: &mut Painter<'_, A>, world: &dyn World, data: &Data, id: &str, [x, y, w, h]: Rect) {
    let Some(name) = market(data, id).into_iter().next().map(|n| n.replace(':', "-")) else {
        return p.centred(&world.say("hql.graph.none"), [x, y, w, h], paint::FAINT);
    };
    let mut g = graphs();
    let Some(points) = g.known.get(&name) else {
        if g.asked != name {
            g.number = GRAPH + (g.number.wrapping_sub(GRAPH) + 1) % 0xFFFF;
            world.fetch(&format!("https://sky.coflnet.com/api/item/price/{name}/history/week"), g.number);
            g.asked = name;
        }
        return p.centred(&world.say("hql.graph.waits"), [x, y, w, h], paint::FAINT);
    };
    if points.len() < 2 {
        return p.centred(&world.say("hql.graph.none"), [x, y, w, h], paint::FAINT);
    }
    let (low, high) = points.iter().fold((f64::MAX, 0.0_f64), |(a, b), n| (a.min(*n), b.max(*n)));
    let span = (high - low).max(high * 0.01).max(0.01);
    let well = [x, y + 11.0, w, h - 24.0];
    p.framed(well, paint::EDGE, paint::WELL);
    let columns = (w - 2.0) as usize;
    let at = |n: usize| points[(n * (points.len() - 1) + columns / 2) / columns.max(1)];
    let level = |n: f64| well[1] + 3.0 + ((1.0 - (n - low) / span) * f64::from(well[3] - 7.0)) as f32;
    let mut before = level(at(0));
    for n in 0..columns {
        let now = level(at(n));
        let (top, end) = (before.min(now).floor(), before.max(now).floor() + 1.0);
        p.fill([x + 1.0 + n as f32, top, 1.0, end - top], paint::ORANGE);
        p.fill([x + 1.0 + n as f32, end, 1.0, well[1] + well[3] - 1.0 - end], 0x30_FFAA00);
        before = now;
    }
    let (first, last) = (points[0], points[points.len() - 1]);
    let change = (last / first - 1.0) * 100.0;
    p.rich(&format!("§6{} Coins §{}{change:+.1}%", brief(last), if change < 0.0 { 'c' } else { 'a' }), x, y, w);
    p.rich(&format!("§7min §f{} §7max §f{}", brief(low), brief(high)), x, y + h - 9.0, w - 60.0);
    let source = "§8coflnet.com";
    p.rich(source, x + w - p.width("coflnet.com"), y + h - 9.0, 70.0);
    if p.hover(well) {
        let n = ((p.mouse[0] - x - 1.0).max(0.0) as usize).min(columns.saturating_sub(1));
        p.fill([x + 1.0 + n as f32, well[1] + 1.0, 1.0, well[3] - 2.0], 0x80_FFFFFF);
        let word = brief(at(n));
        let wide = p.width(&word);
        p.text(&word, (x + n as f32 + 4.0).min(x + w - wide - 3.0), well[1] + 3.0, paint::WHITE);
    }
}

/// What was about to be thrown or sold, and when.
static SECOND: Mutex<(u64, String)> = Mutex::new((0, String::new()));
/// Whether something dear is kept from being thrown or sold: only at the first press.
pub fn guards(host: &dyn ClientHost, stack: Option<&ItemStack>) -> bool {
    let Some(stack) = stack.filter(|_| on(host, "guard_value")) else { return false };
    let id = held_id(Some(stack));
    if id.is_empty() || id == "SKYBLOCK_MENU" {
        return false;
    }
    let lines = Game(host).lines(stack);
    let Ok(held) = crate::UI.try_lock() else { return false };
    let worth = held.prices.each(&DATA, stack::tag(stack), &lines, None) * f64::from(stack.count());
    drop(held);
    if worth < DEAR {
        return false;
    }
    let (now, name) = (host.millis(), format!("{id}{}", lines.first().map_or("", |l| l)));
    let mut second = SECOND.lock().unwrap_or_else(PoisonError::into_inner);
    let again = second.1 == name && now.saturating_sub(second.0) < AGAIN && now.saturating_sub(second.0) > 150;
    *second = if again { (0, String::new()) } else { (now, name) };
    if !again {
        ui().notify(format!("{} §6{} Coins§r, {}", lines.first().map_or("", |l| l), brief(worth), Game(host).say("hql.guard.again")), now);
    }
    !again
}
/// Whether a click on the player's own items sells or breaks them, in the menu of these items.
pub fn takes(title: &str, items: &[Vec<String>]) -> bool {
    title.contains("Salvage") || items.iter().take(54).any(|l| l.last().is_some_and(|l| l.trim() == "them to this Shop!" || l.trim() == "Click to buyback!"))
}

#[derive(Default)]
pub struct Market {
    orders: Vec<Order>,
    /// The orders told of as beaten.
    told: Vec<String>,
    read: String,
    /// The coins of the session, the time spent earning, and when they last changed.
    purse: Option<f64>,
    earned: f64,
    active: u64,
    moved: u64,
    sold: u64,
    /// The item to sell whose price was copied, and the price told of as low.
    listed: String,
    low: String,
}
impl Market {
    pub fn restart(&mut self) {
        (self.earned, self.active, self.moved) = (0.0, 0, 0);
    }
    /// Something came or went, worth `coins`.
    fn moves(&mut self, coins: f64, now: u64) {
        let since = now.saturating_sub(self.moved);
        self.active += if self.moved == 0 { 0 } else { since.min(120_000) };
        self.moved = now;
        self.earned += coins;
    }
    /// The sacks took in, or gave, some items.
    pub fn sacks(&mut self, moved: &[(String, f64)], now: u64) {
        let ui = ui();
        let worth: f64 = moved.iter().map(|(id, n)| market(&DATA, id).iter().find_map(|id| ui.prices.any(id)).unwrap_or(0.0) * n).sum();
        drop(ui);
        if worth != 0.0 {
            self.moves(worth, now);
        }
    }
    fn load(&mut self, c: &Cx) {
        if self.read != c.book.text("orders") {
            self.read = c.book.text("orders").to_owned();
            self.orders = self.read.split(';').filter_map(Order::parse).collect();
        }
    }
    fn save(&mut self, c: &mut Cx) {
        self.read = self.orders.iter().map(Order::write).collect::<Vec<_>>().join(";");
        c.book.put("orders", &self.read);
    }
    pub fn follow(&mut self, s: &Sight, c: &mut Cx) {
        self.load(c);
        if !self.orders.is_empty() && (s.shows(zones::ORDERS) || s.on("pop_order")) {
            self.follow_orders(s, c);
        }
        if let Some(now) = s.rows.iter().find_map(|r| purse(r)) {
            if let Some(was) = self.purse.filter(|was| *was != now) {
                self.moves(now - was, s.now);
            }
            self.purse = Some(now);
        }
        if self.moved > 0 && s.now.saturating_sub(self.moved) < 600_000 {
            // The time since the last change counts too, up to two minutes.
            let spent = (self.active + s.now.saturating_sub(self.moved).min(120_000)) as f64 / 3_600_000.0;
            let rate = if spent > 1.0 / 60.0 { self.earned / spent } else { 0.0 };
            c.texts[zones::PURSE] = vec![format!("§6§l{}", s.say("hql.purse.title")), format!("§e{}§7: {}", s.say("hql.purse.earned"), profit(self.earned)), format!("§e{}§7: {}/h", s.say("hql.purse.rate"), profit(rate)), format!("§e{}§7: §b{}", s.say("hql.purse.spent"), time((spent * 3600.0).floor()))];
        }
        if s.unix < self.sold + 300 {
            let sold = today(c, s.unix);
            c.texts[zones::LIMIT] = vec![format!("§e{}§7: §{}{}§7/{}", s.say("hql.limit"), if sold > LIMIT * 0.9 { 'c' } else { '6' }, brief(sold), brief(LIMIT))];
        }
    }
    fn follow_orders(&mut self, s: &Sight, c: &mut Cx) {
        let mut lines = vec![format!("§6§l{}", s.say("hql.order.title"))];
        let mut beaten = Vec::new();
        {
            let ui = ui();
            for o in &self.orders {
                let beats = asked(&ui.prices, &o.name).is_some_and(|b| o.beaten(b));
                let state = if o.done >= 1.0 { format!("§a{}", s.say("hql.order.done")) } else if beats { format!("§c{}", s.say("hql.order.beaten")) } else { format!("§7{:.0}%", o.done * 100.0) };
                lines.push(format!("{}§f{}x {} {state}", if o.sells { "§6S " } else { "§aB " }, brief(o.amount), o.name));
                if beats {
                    beaten.push((o.write(), o.name.clone()));
                }
            }
        }
        lines.truncate(15);
        c.texts[zones::ORDERS] = lines;
        self.told.retain(|t| beaten.iter().any(|b| b.0 == *t));
        for (key, name) in beaten {
            if !self.told.contains(&key) {
                self.told.push(key);
                c.alert("pop_order", "Bazaar", format!("{name}: {}", s.say("hql.order.beaten")));
            }
        }
    }
    pub fn hear(&mut self, h: &Heard, said: &str, c: &mut Cx) {
        if let Some(order) = placed(said) {
            self.load(c);
            self.orders.push(order);
            self.save(c);
        } else if let Some((sells, name)) = filled(said) {
            self.load(c);
            if let Some(o) = self.orders.iter_mut().find(|o| o.sells == sells && o.name == name && o.done < 1.0) {
                o.done = 1.0;
                self.save(c);
            }
            c.alert("pop_order", "Bazaar", format!("{name}: {}", h.say("hql.order.done")));
        } else if said.starts_with("[Auction] ") && said.contains(" outbid you by ") {
            let what = said.split_once(" for ").map_or("", |s| s.1).trim_end_matches("CLICK").trim();
            c.alert("pop_outbid", &h.say("hql.outbid"), what.to_owned());
        } else if let Some(coins) = said.strip_prefix("You sold ").and_then(|r| r.rsplit_once(" for ")).and_then(|r| number(r.1.strip_suffix(" Coins!")?)) {
            let sold = today(c, h.unix) + coins;
            c.book.put("npc.sold", sold);
            self.sold = h.unix;
        } else if let Some(coins) = banked(said) {
            // It is no gain, nor a loss.
            self.earned += coins;
        }
    }
    pub fn menu(&mut self, m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
        let prices = &m.ui.prices;
        if m.title.ends_with("Bazaar Orders") {
            let mut orders: Vec<Order> = m.filled().filter(|i| i.0 < 54).filter_map(|(slot, lines)| Order::read(slot, lines)).collect();
            if m.on("order_marks") {
                for o in &orders {
                    let beats = asked(prices, &o.name).is_some_and(|b| o.beaten(b));
                    sheet.frames.extend(if o.done >= 1.0 { Some(0x55_FF55) } else if beats { Some(0xFF_5555) } else if o.claims { Some(0xFF_FF55) } else { None }.map(|rgb| (o.slot, rgb)));
                }
            }
            orders.iter_mut().for_each(|o| o.slot = 0);
            if orders != self.orders {
                self.orders = orders;
                self.save(c);
            }
        } else if m.title == "Create BIN Auction" {
            self.lists(m, c, sheet);
        } else if m.title == "Pet Sitter" && m.on("kat_profit") {
            sheet.panel = kat(m);
        } else if m.title.ends_with("Crafted Minions") && m.on("minion_next") {
            next_minion(m, sheet);
        } else if ["Select Process", "Refine Ore", "Item Casting", "Tool Forging", "Gear Forging", "Reforging", "Casting"].iter().any(|t| m.title.ends_with(t)) && m.on("craft_profit") {
            forge(m, sheet);
        } else if m.title.contains("➜") {
            instant(m, c, sheet);
        } else if let Some((family, _)) = minion(m.title).filter(|_| m.on("minion_day")) {
            let found = m.items.get(4).and_then(|l| rests(l)).and_then(|t| daily(&DATA, prices, family, t));
            if let Some((all, each)) = found {
                let mut lines: Vec<_> = each.into_iter().filter(|e| e.2 > 0.0).map(|(name, n, worth)| (name, format!("§7{} §6{}", brief(n), brief(worth)))).collect();
                lines.push((m.say("hql.minion.day"), format!("§a{} Coins", brief(all))));
                sheet.panel = Some((m.title.to_owned(), lines));
            }
        } else if m.on("bits_worth") {
            bits_worth(m, sheet);
        }
    }
    /// An auction about to be made: its price is copied, and one far too low is told of.
    fn lists(&mut self, m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
        let Some(stack) = m.stacks.get(13).and_then(Option::as_ref) else {
            self.listed.clear();
            return;
        };
        let tag = stack::tag(stack);
        let worth = m.ui.prices.each(&DATA, tag, &m.coloured[13], None) * f64::from(stack.count());
        let id = held_id(Some(stack));
        if id.is_empty() || worth <= 1.0 {
            return;
        }
        if self.listed != id {
            self.listed = id;
            let price = format!("{:.0}", (worth - 1.0).floor());
            if m.on("ah_copy") && Game(m.host).copy(&price) {
                c.tells.push(format!("§6HQL §8> §7{} : §6{} Coins", m.say("hql.sell.copied"), long(worth - 1.0)));
            }
        }
        let asks = m.items.iter().enumerate().find_map(|(n, l)| Some((n, number(l.first()?.trim().strip_prefix("Item price: ")?.trim_end_matches(" coins").trim_end_matches(" Coins"))?)));
        if let Some((slot, asks)) = asks.filter(|a| a.1 > 0.0 && a.1 < worth * 0.85) {
            if m.on("pop_lowbin") {
                sheet.frames.push((slot, 0xFF_5555));
            }
            let key = format!("{asks}");
            if self.low != key {
                self.low = key;
                c.alert("pop_lowbin", &m.say("hql.sell.low"), format!("{} < {} Coins", brief(asks), brief(worth)));
            }
        }
    }
}
/// The coins the shopkeepers gave today.
fn today(c: &mut Cx, unix: u64) -> f64 {
    let day = unix / 86_400;
    if c.book.num("npc.day") as u64 != day {
        c.book.put("npc.day", day);
        c.book.put("npc.sold", 0);
    }
    c.book.num("npc.sold")
}
/// The page of an item in the Bazaar: selling at once when it gives little.
fn instant(m: &Menu, c: &mut Cx, sheet: &mut Sheet) {
    let Some((slot, lines)) = m.filled().find(|(_, l)| l[0].trim() == "Sell Instantly") else { return };
    // Nothing to sell, nothing to warn of.
    if !m.on("pop_badsell") || lines.iter().any(|l| l.contains("None to sell") || l.contains("None in inventory") || l.contains("don't have any")) {
        return;
    }
    let name = m.title.rsplit('➜').next().unwrap_or("").trim();
    let Some(now) = asked(&m.ui.prices, name) else { return };
    let npc = haul::id(&DATA, name).and_then(|id| m.ui.prices.npc(&id)).unwrap_or(0.0);
    let why = if npc > now.sell { Some(format!("{} {} > {}", m.say("hql.sell.npc"), brief(npc), brief(now.sell))) } else { (now.buy > 0.0 && now.sell < now.buy * 0.85).then(|| format!("{} -{:.0}%", m.say("hql.sell.offer"), (1.0 - now.sell / now.buy) * 100.0)) };
    if let Some(why) = why {
        sheet.frames.push((slot, 0xFF_5555));
        c.remind("pop_badsell", 8000, m.now, &m.say("hql.sell.bad"), why);
    }
}
/// What raising the pet Kat is shown brings.
fn kat(m: &Menu) -> Option<(String, Vec<(String, String)>)> {
    let stack = m.stacks.get(13)?.as_ref()?;
    let pet = stack::text(stack::tag(stack)?, "petInfo")?;
    let (kind, tier) = (stack::field(&pet, "type")?, stack::field(&pet, "tier")?);
    let at = TIERS.iter().position(|t| *t == tier)?;
    let made = DATA.find(&format!("{kind};{}", at + 1))?;
    let recipe = DATA.ways(made, false).iter().map(|n| &DATA.recipes[*n as usize]).find(|r| r.way == Way::Kat)?;
    let level = crate::price::pet_level(m.items[13].first()?);
    // A level takes 0.3% off the coins.
    let off = 1.0 - 0.003 * f64::from(level.saturating_sub(1).min(99));
    let mut lines = Vec::new();
    let mut cost = 0.0;
    for part in recipe.parts.iter().flatten().filter(|p| !p.id.contains(';')) {
        let coins = part.id == "SKYBLOCK_COIN";
        let sum = if coins { part.count * off } else { m.ui.prices.price_of(&DATA, part.id).unwrap_or(0.0) * part.count };
        cost += sum;
        let name = if coins { "Coins".to_owned() } else { format!("{}x {}", long(part.count), part.item.map_or(part.id, |i| DATA.item(i).name)) };
        lines.push((name, format!("§c-{}", brief(sum))));
    }
    let at_level = if level >= 100 { 100 } else { 1 };
    let price = |n: usize| m.ui.prices.any(&format!("LVL_{at_level}_{}_{kind}", TIERS[n]));
    if let (Some(now), Some(then)) = (price(at), price(at + 1)) {
        lines.push((format!("{} → {}", tier.to_lowercase(), TIERS[at + 1].to_lowercase()), profit(then - now)));
        lines.push(("Profit".to_owned(), profit(then - now - cost)));
    }
    lines.push((m.say("hql.duration"), format!("§b{}", time(recipe.seconds))));
    Some(("Kat".to_owned(), lines))
}
/// What the things of the Forge bring.
fn forge(m: &Menu, sheet: &mut Sheet) {
    let mut all = Vec::new();
    for (slot, lines) in m.filled().filter(|i| i.0 < 54) {
        let Some(item) = DATA.named(lines[0].trim()) else { continue };
        let Some(recipe) = DATA.ways(item, false).iter().map(|n| &DATA.recipes[*n as usize]).find(|r| r.way == Way::Forge && r.made.item == Some(item)) else { continue };
        if let Some((cost, made)) = makes(&DATA, &m.ui.prices, recipe) {
            all.push((slot, lines[0].trim().to_owned(), made - cost, recipe.seconds / 3600.0));
        }
    }
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    if all.is_empty() {
        return;
    }
    if let Some(best) = all.first().filter(|a| a.2 > 0.0) {
        sheet.frames.push((best.0, 0x55_FF55));
    }
    let lines = all.into_iter().map(|(_, name, n, hours)| (name, if hours > 0.0 { format!("{} §8{}/h", profit(n), brief((n / hours).abs())) } else { profit(n) })).collect();
    sheet.panel = Some((m.say("hql.forge.profit"), lines));
}
/// What a bit brings, spent on each thing of the shop.
fn bits_worth(m: &Menu, sheet: &mut Sheet) {
    let mut all = Vec::new();
    for (slot, lines) in m.filled().filter(|i| i.0 < 54) {
        let Some(takes) = bits(lines).filter(|n| *n > 0.0) else { continue };
        let own = m.stacks[slot].as_ref().map(|s| held_id(Some(s))).filter(|id| !id.is_empty());
        let worth = own.and_then(|id| m.ui.prices.price_of(&DATA, &id)).unwrap_or_else(|| haul::price(&DATA, &m.ui.prices, lines[0].trim()));
        if worth > 0.0 {
            all.push((slot, lines[0].trim().to_owned(), worth / takes));
        }
    }
    all.sort_by(|a, b| b.2.total_cmp(&a.2));
    let Some(best) = all.first().cloned() else { return };
    sheet.frames.push((best.0, 0x55_FF55));
    let mut lines: Vec<_> = all.into_iter().take(16).map(|(_, name, n)| (name, format!("§6{}/bit", long(n.round())))).collect();
    if let Some(cookie) = m.ui.prices.bazaar("BOOSTER_COOKIE").map(|b| b.buy).filter(|n| *n > 0.0) {
        lines.push((format!("Booster Cookie ({} bits)", long(COOKIE)), profit(COOKIE * best.2 - cookie)));
    }
    sheet.panel = Some((m.say("hql.bits.worth"), lines));
}
/// The coins it takes to raise a minion to tier `tier`, without the minion before it.
pub fn raises(data: &Data, prices: &Prices, item: u32) -> Option<f64> {
    let of = |r: &Crafting| {
        r.parts.iter().flatten().filter(|p| !p.id.contains("_GENERATOR_")).map(|p| {
            let each = if p.id == "SKYBLOCK_COIN" { 1.0 } else { prices.price_of(data, p.id)? };
            Some(each * p.count)
        }).sum::<Option<f64>>()
    };
    data.ways(item, false).iter().map(|n| &data.recipes[*n as usize]).filter(|r| r.made.item == Some(item) && r.way != Way::Drop).filter_map(of).min_by(f64::total_cmp)
}
/// The minions whose next tier costs the least.
fn next_minion(m: &Menu, sheet: &mut Sheet) {
    let mut all = Vec::new();
    for (slot, lines) in m.filled().filter(|i| i.0 < 54) {
        let (name, Some(tier)) = (lines[0].trim(), unmade(lines)) else { continue };
        let family = name.trim_end_matches(" Minion");
        let whole = format!("{family} Minion {}", crate::price::roman(tier as i64));
        if let Some(cost) = DATA.named(&whole).and_then(|i| raises(&DATA, &m.ui.prices, i)) {
            all.push((slot, whole, cost));
        }
    }
    all.sort_by(|a, b| a.2.total_cmp(&b.2));
    sheet.frames.extend(all.iter().take(3).map(|a| (a.0, 0x55_FF55)));
    if !all.is_empty() {
        sheet.panel = Some((m.say("hql.minion.next"), all.into_iter().take(18).map(|(_, name, cost)| (name, format!("§6{}", brief(cost)))).collect()));
    }
}
/// The lines for an item's tooltip.
pub fn tip(host: &dyn ClientHost, prices: &Prices, held: &ItemStack, lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let game = Game(host);
    if on(host, "minion_day") && let Some((family, _)) = lines.first().map(|l| plain(l)).as_deref().and_then(minion)
        && held_id(Some(held)).contains("_GENERATOR_") && let Some((all, _)) = rests(lines).and_then(|t| daily(&DATA, prices, family, t))
    {
        out.push(format!("§7{}: §6{} Coins", game.say("hql.minion.day"), long(all.round())));
    }
    out
}
/// The code of a dyed item's colour, for the line under its name.
pub fn hex(host: &dyn ClientHost, held: &ItemStack) -> Option<String> {
    let rgb = held.components().and_then(|c| dye(c.as_nbt())).filter(|_| on(host, "dye_hex"))?;
    Some(format!("§{}#{rgb:06X}", paint::code(rgb)))
}
