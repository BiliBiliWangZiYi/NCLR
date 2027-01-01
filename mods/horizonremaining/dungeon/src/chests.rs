//! What the chests at the end of a run are worth, there and at Croesus. After Devonian's
//! CroesusProfit, CroesusChestCounter and CroesusHighlightUnopened, and NoammAddons' ChestProfit.

use crate::cfg::{Cat, Feature, feature, is, num, on, slide, toggle};
use crate::hud::{Element, element};
use crate::item;
use crate::json::Json;
use crate::pen::{HEIGHT, Pen, WHITE};
use crate::text::{flat, long, number, plain, roman, short};
use crate::world::{What, World};
use mod_api::{ClientHost, ScreenView};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

pub const FEATURES: &[Feature] = &[
    feature(
        Cat::Dungeon,
        "croesus",
        "Croesus Profit",
        ["What each chest of a run is worth, in Croesus' menu, and which two are worth the most.", "Ce que vaut chaque coffre d'une partie, dans le menu de Croesus, et les deux qui valent le plus."],
        &[
            toggle("croesus.hud", "Croesus Profit HUD", true),
            toggle("croesus.items", "Croesus Profit Contents", false).on("croesus.hud").tip("Also what each chest costs and holds, under its profit.", "Aussi ce que coûte et contient chaque coffre, sous son profit."),
            toggle("croesus.essence", "Croesus Profit Essence", true).tip("Counts the wither and undead essence.", "Compte les essences wither et undead."),
        ],
    ),
    feature(
        Cat::Dungeon,
        "count",
        "Chest Counter",
        ["How many chests wait at Croesus, who keeps 60 of them.", "Combien de coffres attendent chez Croesus, qui en garde 60."],
        &[toggle("count.alert", "Alert When Full", true), toggle("count.ring", "Alert Sound", true).on("count.alert")],
    ),
    feature(
        Cat::Dungeon,
        "unopened",
        "Croesus Run Colors",
        ["In Croesus' menu: green, nothing opened yet; yellow, a Dungeon Chest Key still opens a chest; red, nothing left.", "Dans le menu de Croesus : vert, rien d'ouvert ; jaune, une Dungeon Chest Key ouvre encore un coffre ; rouge, plus rien à ouvrir."],
        &[
            toggle("unopened.hide", "Croesus Hide Opened", false).tip("Hides the runs that have nothing left to open.", "Cache les parties qui n'ont plus rien à ouvrir."),
            toggle("unopened.feather", "Mark Rerolled Chests", true).tip("A feather on those a kismet feather was used on.", "Une plume sur celles où une plume kismet a été utilisée."),
            toggle("unopened.key", "Croesus Use Dungeon Keys", true).tip("Off, a run with one chest opened counts as finished.", "Désactivé, une partie dont un coffre a été ouvert compte comme finie."),
        ],
    ),
    feature(
        Cat::Dungeon,
        "chests",
        "Chest Profit",
        ["What the chest you open at the end of a run is worth, and a guard on the good ones.", "Ce que vaut le coffre ouvert en fin de partie, et une protection pour les bons."],
        &[
            toggle("chests.panel", "Detail While Open", true).tip("Beside the open chest: what each item is worth, what the chest costs, and the profit of all those opened.", "À côté du coffre ouvert : ce que vaut chaque objet, ce que coûte le coffre, et le profit de tous ceux ouverts."),
            toggle("chests.hud", "HUD Display", true),
            slide("chests.reroll", "Reroll Value", 5.0, 0.0, 100.0, 1.0, "M").tip("Refuses to reroll a chest worth more than this. Hold Ctrl to do it anyway; 0 turns it off.", "Refuse de relancer un coffre qui vaut plus. Maintenez Ctrl pour le faire quand même ; 0 pour désactiver."),
        ],
    ),
];

/// The lowest "buy it now" of the auctions, and the bazaar.
pub const SOURCES: [&str; 2] = ["https://hysky.de/api/auctions/lowestbins", "https://hysky.de/api/bazaar"];
static PRICES: Mutex<[Option<HashMap<String, f64>>; 2]> = Mutex::new([None, None]);
/// Which reading of the prices this is: what they were counted with is counted anew.
static ROUND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn prices() -> MutexGuard<'static, [Option<HashMap<String, f64>>; 2]> {
    PRICES.lock().unwrap_or_else(PoisonError::into_inner)
}
fn read_prices(which: usize, body: &str) -> Option<HashMap<String, f64>> {
    let Json::Map(all) = Json::parse(body)? else { return None };
    let price = |said: &Json| if which == 0 { said.number() } else { said.get("buyPrice").and_then(Json::number) };
    let all: HashMap<_, _> = all.into_iter().filter_map(|(id, said)| Some((id, price(&said).filter(|n| *n > 0.0)?))).collect();
    (!all.is_empty()).then_some(all)
}
/// A page of prices came. They are long: read beside the game.
pub fn answered(which: usize, body: Vec<u8>) {
    #[cfg(target_arch = "wasm32")]
    if let Some(new) = read_prices(which, &String::from_utf8_lossy(&body)) {
        prices()[which] = Some(new);
        ROUND.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::thread::spawn(move || {
        if let Some(new) = read_prices(which, &String::from_utf8_lossy(&body)) {
            prices()[which] = Some(new);
            ROUND.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    });
}
/// Whether something here asks for prices.
pub fn asks(w: &World) -> bool {
    (on("croesus") || on("chests")) && (w.dungeon || w.all.chests.hub || w.all.chests.open != Shown::None)
}
type Price<'a> = &'a dyn Fn(&str) -> f64;
fn market(id: &str) -> f64 {
    let all = prices();
    all[1].as_ref().and_then(|a| a.get(id)).or_else(|| all[0].as_ref().and_then(|a| a.get(id))).copied().unwrap_or(0.0)
}

/// The lowest auction of an item, 0 for none.
pub fn lowest(id: &str) -> f64 {
    prices()[0].as_ref().and_then(|a| a.get(id)).copied().unwrap_or(0.0)
}

/// The chests, with the code of their colour.
const KINDS: [(&str, &str); 8] = [("Wood", "§f"), ("Gold", "§6"), ("Diamond", "§b"), ("Emerald", "§2"), ("Obsidian", "§5"), ("Bedrock", "§8"), ("Free Chest", "§f"), ("Paid Chest", "§6")];
fn kind(name: &str) -> Option<usize> {
    let name = name.trim();
    KINDS.iter().position(|k| k.0 == name || name.strip_suffix(" Chest") == Some(k.0))
}
#[derive(Clone, Debug, PartialEq)]
struct Drop {
    /// As the menu writes it.
    shown: String,
    id: String,
    price: f64,
    essence: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
struct Chest {
    kind: usize,
    slot: usize,
    drops: Vec<Drop>,
    /// What it holds that has no price, as the menu writes it.
    unpriced: Vec<String>,
    cost: f64,
    /// What the cost is made of.
    costs: Vec<(String, f64)>,
    /// Opened already, and whether it takes a Dungeon Chest Key.
    bought: bool,
    key: bool,
    /// Holds something the player does not count.
    skips: bool,
}
impl Chest {
    /// Adds what it holds, when that has a price.
    fn holds(&mut self, line: &str, shown: &str, price: Price, skips: &dyn Fn(&str) -> bool) -> bool {
        let Some((id, n, essence)) = found(price, line, shown) else { return false };
        let skipped = skips(&id);
        self.skips |= skipped;
        self.drops.push(Drop { shown: shown.trim().to_owned(), id, price: if skipped { 0.0 } else { n }, essence });
        true
    }
    fn profit(&self, essence: bool) -> f64 {
        self.drops.iter().filter(|d| essence || !d.essence).map(|d| d.price).sum::<f64>() - self.cost
    }
}
/// The key of the options of an item that is not counted, among the records.
fn skip(id: &str) -> String {
    format!("skip.{id}")
}
/// What an item is worth by its name, and its id.
fn found(price: Price, line: &str, shown: &str) -> Option<(String, f64, bool)> {
    let line = line.trim().trim_start_matches("Shiny ");
    let worth = |id: String| Some(price(&id)).filter(|n| *n > 0.0).map(|n| (id, n));
    if let Some(book) = line.strip_prefix("Enchanted Book (").and_then(|b| b.strip_suffix(')')) {
        let (name, level) = book.rsplit_once(' ')?;
        let (name, level) = (name.replace([' ', '-'], "_").replace('\'', "").to_uppercase(), roman(level));
        // Ultimate ones do not say so.
        let (id, n) = worth(format!("ENCHANTMENT_{name}_{level}")).or_else(|| worth(format!("ENCHANTMENT_ULTIMATE_{name}_{level}")))?;
        return Some((id, n, false));
    }
    if let Some((kind, many)) = line.split_once(" Essence x") {
        let id = format!("ESSENCE_{}", kind.to_uppercase());
        let n = price(&id) * number(many)?;
        return Some((id, n, true));
    }
    if let Some(pet) = line.strip_prefix("[Lvl 1] ") {
        let tier = shown.rsplit_once('§').and_then(|(_, rest)| rest.chars().next()).map(|c| match c { 'a' => "UNCOMMON", '9' => "RARE", '5' => "EPIC", '6' => "LEGENDARY", _ => "COMMON" })?;
        let (id, n) = worth(format!("LVL_1_{tier}_{}", pet.replace(' ', "_").to_uppercase()))?;
        return Some((id, n, false));
    }
    const ODD: [(&str, &str); 9] = [
        ("NECROMANCERS_BROOCH", "NECROMANCER_BROOCH"),
        ("WITHER_SHIELD", "WITHER_SHIELD_SCROLL"),
        ("IMPLOSION", "IMPLOSION_SCROLL"),
        ("SHADOW_WARP", "SHADOW_WARP_SCROLL"),
        ("WARPED_STONE", "AOTE_STONE"),
        ("SPIRIT_STONE", "SPIRIT_DECOY"),
        ("SPIRIT_BOW", "ITEM_SPIRIT_BOW"),
        ("SPIRIT_BOOTS", "THORNS_BOOTS"),
        ("SPIRIT_SCEPTRE", "BAT_WAND"),
    ];
    let upper = line.to_uppercase().replace("- ", "").replace(' ', "_");
    let id = upper.replace('\'', "");
    let id = ODD.iter().find(|o| o.0 == id).map_or(id, |o| o.1.to_owned());
    // "Necron's Handle" is NECRON_HANDLE, "Giant's Sword" GIANTS_SWORD.
    let owned = upper.replace("'S_", "_");
    let end = |tail: &str, head: &str| id.strip_suffix(tail).map(|name| format!("{head}{name}"));
    let (id, n) = worth(id.clone()).or_else(|| worth(owned)).or_else(|| worth(end("_SHARD", "SHARD_")?)).or_else(|| worth(end("_DYE", "DYE_")?))?;
    Some((id, n, false))
}
/// The coins and shards a key of Kuudra's takes.
fn kuudra_key(price: Price, line: &str) -> Option<f64> {
    const KEYS: [(&str, f64, f64); 5] = [("Kuudra Key", 2.0, 200_000.0), ("Hot Kuudra Key", 6.0, 400_000.0), ("Burning Kuudra Key", 20.0, 750_000.0), ("Fiery Kuudra Key", 60.0, 1_500_000.0), ("Infernal Kuudra Key", 120.0, 3_000_000.0)];
    let key = KEYS.iter().find(|k| k.0 == line)?;
    let sand = price("ENCHANTED_MYCELIUM").min(price("ENCHANTED_RED_SAND"));
    Some(key.1 * sand + 2.0 * price("CORRUPTED_NETHER_STAR") + key.2)
}
/// Reads the description of a chest: what it holds, then what it costs.
fn chest(lines: &[String], kind: usize, slot: usize, price: Price, skips: &dyn Fn(&str) -> bool) -> Chest {
    let mut chest = Chest { kind, slot, ..Chest::default() };
    let (mut cost, mut holds) = (false, false);
    for shown in lines {
        let line = plain(shown);
        let line = line.trim();
        match line {
            "Contents" => holds = true,
            "" | "FREE" => {}
            "Already opened!" => chest.bought = true,
            "Cost" => cost = true,
            "Dungeon Chest Key" if cost => {
                chest.key = true;
                chest.costs.push((shown.trim().to_owned(), price("DUNGEON_CHEST_KEY")));
            }
            _ if cost => {
                let n = match line.strip_suffix(" Coins") {
                    Some(coins) => number(coins),
                    None => kuudra_key(price, line),
                };
                chest.costs.extend(n.map(|n| (shown.trim().to_owned(), n)));
            }
            _ => {
                if !chest.holds(line, shown, price, skips) && holds {
                    chest.unpriced.push(shown.trim().to_owned());
                }
            }
        }
    }
    chest.cost = chest.costs.iter().map(|c| c.1).sum();
    chest
}
/// How the description of a chest would write an item it shows, from the item's own: books tell
/// what they are under their name.
fn written(lines: &[String]) -> Option<String> {
    let name = lines.first().filter(|n| !plain(n).trim().is_empty())?;
    match lines.get(1) {
        Some(book) if plain(name).trim() == "Enchanted Book" => Some(format!("§fEnchanted Book ({}§f)", book.trim())),
        _ => Some(name.trim().to_owned()),
    }
}

/// A run in Croesus' menu.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Past {
    slot: usize,
    left: bool,
    opened: bool,
    kismet: bool,
}
fn past(lines: &[String], slot: usize) -> Past {
    let mut past = Past { slot, left: true, opened: false, kismet: true };
    for shown in lines {
        let line = plain(shown);
        match line.trim() {
            "No more chests to open!" => past.left = false,
            "Kismet Feather" => past.kismet = !shown.contains("§m"),
            line => past.opened |= line.starts_with("Opened Chest: "),
        }
    }
    past
}
/// Whether an item stands for a run, by its description.
fn is_run(lines: &[String]) -> bool {
    lines.iter().skip(1).any(|l| {
        let line = plain(l);
        matches!(line.trim(), "No chests opened yet!" | "No more chests to open!") || line.trim().starts_with("Opened Chest: ")
    })
}
/// Green while nothing is opened, yellow while a key opens one more, then red.
fn run_tint(run: &Past) -> u32 {
    match (wanted(run), run.opened) {
        (false, _) => 0xFFA0_1414,
        (true, true) => 0xFF9A_9A14,
        (true, false) => 0xFF14_8C14,
    }
}
/// The menu that is open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Shown {
    #[default]
    None,
    Croesus,
    Run,
    Chest(usize),
}
fn shown(title: &str) -> Shown {
    let title = title.trim();
    let bare = title.strip_prefix('(').and_then(|t| t.split_once(") ")).map_or(title, |t| t.1);
    if bare == "Croesus" {
        Shown::Croesus
    } else if title.strip_prefix("Master ").unwrap_or(title).starts_with("Catacombs - Flo") || title.starts_with("Kuudra - ") {
        // The menu cuts a long title short.
        Shown::Run
    } else {
        kind(title).map_or(Shown::None, Shown::Chest)
    }
}
/// The title of the menu that was last drawn, and at which tick.
static DRAWN: Mutex<(String, u64)> = Mutex::new((String::new(), 0));
/// The menu that is open: by what the server said, or by what shows. A menu closed late by the
/// server takes the name of the next one with it.
fn now_open(w: &World, drawn: &(String, u64)) -> Shown {
    match shown(&w.menu) {
        Shown::None if drawn.1 + 2 >= w.ticks => shown(&drawn.0),
        open => open,
    }
}
/// The menus of Croesus are known by their titles alone; "Gold" may be another's anywhere else.
fn told_here(w: &World, open: Shown) -> Shown {
    match open {
        Shown::Chest(_) if !w.dungeon && !w.all.chests.hub => Shown::None,
        open => open,
    }
}
/// Whether an item is the one that opens a chest, by its description.
fn opener(lines: &[String]) -> bool {
    lines.iter().skip(1).any(|l| matches!(plain(l).trim(), "Cost" | "Contents" | "Already opened!"))
}
/// How many Croesus keeps.
const MOST: u32 = 60;
#[derive(Default)]
pub struct Chests {
    pub hub: bool,
    open: Shown,
    /// When the menu came, in ticks, and the prices it was read with.
    since: u64,
    round: u64,
    runs: Vec<Past>,
    chests: Vec<Chest>,
    /// Those opened one after the other at the end of the run.
    seen: Vec<Chest>,
    last: Vec<Drop>,
    waiting: Option<u32>,
    added: bool,
    told: bool,
}
pub fn hear(w: &mut World, host: &dyn ClientHost, what: &What) {
    match what {
        What::Tick => tick(w, host),
        What::Said(_, said) if on("count") => {
            let all = &mut w.all.chests;
            let score = said.trim_start().strip_prefix("Team Score: ").is_some();
            if score && !all.added {
                all.added = true;
                all.waiting = all.waiting.map(|n| (n + 1).min(MOST));
            } else if said == "Warning! The instance will close in 10s." && all.added {
                (all.added, all.told) = (false, false);
                all.waiting = all.waiting.map(|n| n.saturating_sub(1));
            }
        }
        What::Left => {
            let old = std::mem::take(&mut w.all.chests);
            w.all.chests = Chests { waiting: old.waiting, told: old.told, last: old.last, ..Chests::default() };
        }
        _ => {}
    }
}
fn tick(w: &mut World, host: &dyn ClientHost) {
    if w.ticks % 20 == 0 && (!w.dungeon || on("count")) && FEATURES.iter().any(|f| on(f.id)) {
        read_tab(w, host);
    }
    let open = told_here(w, now_open(w, &DRAWN.lock().unwrap_or_else(PoisonError::into_inner)));
    let ticks = w.ticks;
    let all = &mut w.all.chests;
    if open != all.open {
        (all.open, all.since) = (open, ticks);
        all.runs.clear();
        all.chests.clear();
    }
    // Its items come one after the other: read at once, then seldom.
    if open == Shown::None || ticks - all.since > 12 && ticks % 8 != 0 {
        return;
    }
    let Some(menu) = host.screen_menu() else { return };
    let head = |n: usize, id: &str| menu.slot(host, n).flatten().filter(|s| item::plain_id(host, s) == id).map(|s| item::lines(host, &s));
    let records = &w.records;
    let skips = |id: &str| records.best(&skip(id)).is_some();
    all.round = ROUND.load(std::sync::atomic::Ordering::Relaxed);
    match open {
        Shown::Croesus => {
            all.runs = (9..45).filter(|n| (1..8).contains(&(n % 9))).filter_map(|n| {
                // A finished one may be of another kind than a head.
                let lines = item::lines(host, &menu.slot(host, n).flatten()?);
                is_run(&lines).then(|| past(&lines[1..], n))
            }).collect();
            if on("unopened") && is("unopened.hide") {
                for run in all.runs.iter().filter(|r| !wanted(r)) {
                    let _ = host.set_screen_slot(run.slot, None);
                }
            }
        }
        Shown::Run => {
            let mut new: Vec<Chest> = (9..18)
                .filter_map(|n| {
                    let lines = head(n, "player_head")?;
                    Some(chest(&lines[1..], kind(&plain(&lines[0]))?, n, &market, &skips))
                })
                .collect();
            let essence = is("croesus.essence");
            new.sort_by(|a, b| a.bought.cmp(&b.bought).then(b.profit(essence).total_cmp(&a.profit(essence))));
            all.chests = new;
        }
        Shown::Chest(kind) => {
            // Above the player's own; whatever it looks like, it tells what the chest costs.
            let any = |n: usize| menu.slot(host, n).flatten().map(|s| item::lines(host, &s)).filter(|l| opener(l));
            let Some(lines) = head(31, "chest").or_else(|| any(31)).or_else(|| (0..54).find_map(|n| head(n, "chest").or_else(|| any(n)))) else { return };
            let mut new = chest(&lines[1..], kind, 31, &market, &skips);
            // Its description may tell the cost only: what it holds shows above.
            if new.drops.is_empty() && new.unpriced.is_empty() {
                let shown = (0..27).filter_map(|n| menu.slot(host, n).flatten()).filter(|s| !item::plain_id(host, s).ends_with("_pane"));
                for shown in shown.filter_map(|s| written(&item::lines(host, &s))) {
                    if !new.holds(plain(&shown).trim(), &shown, &market, &skips) {
                        new.unpriced.push(shown);
                    }
                }
            }
            all.last = new.drops.clone();
            all.seen.retain(|c| c.kind != kind);
            all.seen.push(new.clone());
            all.seen.sort_by(|a, b| b.profit(true).total_cmp(&a.profit(true)));
            all.chests = vec![new];
        }
        Shown::None => {}
    }
}
fn read_tab(w: &mut World, host: &dyn ClientHost) {
    let session = host.client_session();
    let Some(tab) = session.client_tab_list() else { return };
    let mut hub = false;
    for entry in &tab.entries {
        let line = plain(&flat(&entry.display));
        let line = line.trim();
        hub |= line.strip_prefix("Area:").is_some_and(|area| area.trim() == "Dungeon Hub");
        if let Some(n) = line.strip_prefix("Unclaimed chests: ").and_then(number) {
            let n = n as u32;
            w.all.chests.told &= n >= MOST;
            w.all.chests.waiting = Some(n.min(MOST));
        }
    }
    w.all.chests.hub = hub;
    let all = &mut w.all.chests;
    if on("count") && is("count.alert") && all.waiting == Some(MOST) && !all.told {
        all.told = true;
        w.out.title("&cCroesus Chest Full", "", 3.0);
        if is("count.ring") {
            w.out.sound("minecraft:block.note_block.pling", 1.0, 1.0);
        }
    }
}
fn wanted(run: &Past) -> bool {
    run.left && (!run.opened || is("unopened.key"))
}

/// The slots of the open menu to colour.
fn tints(all: &Chests) -> Vec<(usize, u32)> {
    match all.open {
        Shown::Croesus if on("unopened") => all.runs.iter().map(|run| (run.slot, run_tint(run))).collect(),
        Shown::Run if on("croesus") => all.chests.iter().filter(|c| !c.bought).map(|c| c.slot).zip([0xFF00_FF00, 0xFFFF_FF00]).collect(),
        _ => Vec::new(),
    }
}
/// Colours a slot with its frame. HQL paints its theme after this mod has drawn under the items, and
/// would hide it: it goes over the item, which is drawn again on top.
pub fn tinted(pen: &mut Pen, [x, y]: [f32; 2], tint: u32, stack: Option<&mod_api::ItemStack>, mouse: [f32; 2]) {
    pen.rect([x - 1.0, y - 1.0, 18.0, 18.0], tint);
    if let Some(stack) = stack {
        pen.item(stack, [x, y], 16.0);
    }
    if (x..x + 16.0).contains(&mouse[0]) && (y..y + 16.0).contains(&mouse[1]) {
        pen.rect([x, y, 16.0, 16.0], 0x40FF_FFFF);
    }
}
/// Over the items of a menu.
pub fn over(pen: &mut Pen, w: &World, screen: &ScreenView<'_>) {
    *DRAWN.lock().unwrap_or_else(PoisonError::into_inner) = (screen.title.map(|t| plain(&flat(t))).unwrap_or_default(), w.ticks);
    let all = &w.all.chests;
    let host = pen.host;
    let place = |slot: usize| host.screen_slot(slot).map(|[x, y]| [screen.rect[0] + x, screen.rect[1] + y]);
    let menu = host.screen_menu();
    for (slot, tint) in tints(all) {
        if let Some(at) = place(slot) {
            tinted(pen, at, tint, menu.and_then(|m| m.slot(host, slot).flatten()).as_ref(), screen.mouse);
        }
    }
    match all.open {
        Shown::Croesus if on("unopened") && is("unopened.feather") => {
            static FEATHER: std::sync::OnceLock<Option<mod_api::ItemStack>> = std::sync::OnceLock::new();
            let Some(feather) = FEATHER.get_or_init(|| item::made(host, "{id:\"minecraft:feather\",count:1}")) else { return };
            for run in all.runs.iter().filter(|r| !r.kismet) {
                if let Some([x, y]) = place(run.slot) {
                    pen.item(feather, [x + 7.0, y + 7.0], 11.0);
                }
            }
        }
        Shown::Chest(_) if on("chests") => {
            if let Some(chest) = all.chests.first() {
                let text = format!("Profit: {}{}", sign(chest.profit(true)), short(chest.profit(true)));
                let wide = pen.width(&text);
                pen.text_at(&text, [screen.rect[0] + screen.rect[2] - wide - 7.0, screen.rect[1] + 6.0], WHITE, 1.0, true);
                if is("chests.panel") {
                    let (lines, size) = (detailed(chest, &all.seen), pen.size());
                    let [x, y, own] = crate::hud::placed(&HUDS[3]);
                    let fit = crate::gui::scale(size);
                    let wide = lines.iter().map(|l| pen.width(l)).fold(1.0, f32::max);
                    // Never under the menu, when it was left on that side of it.
                    let room = (screen.rect[0] - 4.0 - x * fit).max(0.0);
                    let own = if x * fit < screen.rect[0] - 40.0 { own.min(room / (wide * fit)) } else { own };
                    pen.moved([0.0; 2], fit, |pen| pen.moved([x, y], own, |pen| { pen.lines(&lines); }));
                }
            }
        }
        _ => {}
    }
    if matches!(all.open, Shown::Run) && on("croesus") && is("croesus.hud") {
        let lines = listed(&all.chests, is("croesus.essence"), is("croesus.items"));
        // Left of the menu, HQL's items being on its right, unless the player gave it a place.
        if crate::cfg::cfg().huds.contains_key(HUDS[0].id) {
            let [x, y, size] = crate::hud::placed(&HUDS[0]);
            let fit = crate::gui::scale(pen.size());
            pen.moved([0.0; 2], fit, |pen| pen.moved([x, y], size, |pen| { pen.lines(&lines); }));
        } else {
            let wide = lines.iter().map(|l| pen.width(l)).fold(1.0, f32::max);
            let (at, size) = beside(screen.rect, pen.size(), [wide, lines.len() as f32 * HEIGHT]);
            pen.moved(at, size, |pen| { pen.lines(&lines); });
        }
    }
}
/// Where a list this large goes left of a menu, and how large: twice the menu's own writing when
/// there is room for it.
fn beside(menu: [f32; 4], screen: [f32; 2], [wide, high]: [f32; 2]) -> ([f32; 2], f32) {
    let (right, top) = (menu[0] - 12.0, menu[1] + 6.0);
    let size = ((right - 4.0) / wide.max(1.0)).min((screen[1] - top - 4.0) / high.max(1.0)).clamp(0.3, 2.0);
    ([right - wide * size, top], size)
}
fn sign(n: f64) -> &'static str {
    if n < 0.0 { "§c" } else { "§a" }
}
/// Whether a click on `slot` of the open menu is refused.
pub fn refuses(w: &World, host: &dyn ClientHost, slot: usize, ctrl: bool) -> bool {
    let most = num("chests.reroll") * 1e6;
    if slot != 50 || ctrl || most <= 0.0 || !on("chests") || !matches!(w.all.chests.open, Shown::Chest(_)) {
        return false;
    }
    let good = w.all.chests.chests.first().is_some_and(|c| c.profit(true) > most);
    good && crate::world::slot(host, 50).is_some_and(|s| item::lines(host, &s).last().is_some_and(|l| plain(l) == "Click to reroll this chest!"))
}

pub const HUDS: &[Element] = &[
    element("croesuslist", "Croesus Profit", [20.0, 60.0], || on("croesus") && is("croesus.hud"), |pen, w, sample| {
        // In play there is no menu to tell of.
        if !sample {
            return None;
        }
        let _ = w;
        let chest = |kind: usize, cost: f64| Chest { kind, cost, drops: example().drops, ..Chest::default() };
        Some(pen.lines(&listed(&[chest(5, 4.8e6), chest(1, 1e7), chest(4, 1.1e7)], true, is("croesus.items"))))
    })
    .sized(1.5),
    element("count", "Chest Counter", [10.0, 300.0], || on("count"), counted),
    element("chests", "Chest Profit", [10.0, 320.0], || on("chests") && is("chests.hud"), opened),
    element("chestopen", "Open Chest Profit", [20.0, 60.0], || on("chests") && is("chests.panel"), |pen, _, sample| {
        // In play it goes with the menu of the chest.
        sample.then(|| pen.lines(&detailed(&example(), &[example()])))
    })
    .sized(1.5),
];
fn example() -> Chest {
    let drop = |shown: &str, price: f64| Drop { shown: shown.into(), id: String::new(), price, essence: false };
    let drops = vec![drop("§6Recombobulator 3000", 10_100_000.0), drop("§dUndead Essence §8x118", 53_000.0), drop("§dWither Essence §8x94", 172_000.0)];
    Chest { kind: 5, drops, cost: 4.8e6, costs: vec![("§64,800,000 Coins".into(), 4.8e6)], ..Chest::default() }
}
/// All that an open chest comes to, and the profit of those opened in this run.
fn detailed(chest: &Chest, seen: &[Chest]) -> Vec<String> {
    let name = |kind: usize| KINDS[kind].0.trim_end_matches(" Chest");
    let gain = |n: f64| format!("{}{}", if n < 0.0 { "§c" } else { "§6" }, short(n));
    let mut lines = vec![format!("§d§l{} Profit", name(chest.kind)), String::new()];
    lines.push(format!("§a§lTotal Revenue§r {}", gain(chest.profit(true) + chest.cost)));
    lines.extend(chest.drops.iter().map(|d| if d.price > 0.0 { format!("{}§r {}", d.shown, gain(d.price)) } else { format!("{}§r §8-", d.shown) }));
    lines.extend(chest.unpriced.iter().map(|shown| format!("{shown}§r §8?")));
    lines.push(String::new());
    lines.push(format!("§c§lTotal Cost§r §c{}", short(-chest.cost)));
    lines.extend(chest.costs.iter().map(|(shown, n)| format!("{shown}§r §c{}", short(-n))));
    lines.extend([String::new(), format!("§a§lProfit§r {}", gain(chest.profit(true))), String::new(), "§d§lAll Chest Profits".into()]);
    lines.extend(seen.iter().map(|c| format!("§f{} {}", name(c.kind), gain(c.profit(true)))));
    lines
}
/// The chests of a run still to open with their profits, in the order they are given.
fn listed(chests: &[Chest], essence: bool, items: bool) -> Vec<String> {
    let mut lines = Vec::new();
    // One without a word of what it holds has not come yet.
    for chest in chests.iter().filter(|c| !c.bought && !(c.drops.is_empty() && c.unpriced.is_empty())) {
        let (name, tint) = KINDS[chest.kind];
        let profit = chest.profit(essence);
        lines.push(format!("{tint}{name}§f: {}{}", sign(profit), long(profit)));
        if items {
            lines.push(format!("  §7Cost: {}{}", if chest.key { "§9*§7" } else { "" }, long(chest.cost)));
            lines.extend(chest.drops.iter().map(|d| format!("  {}", d.shown)));
        }
    }
    lines
}
fn counted(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let n = w.all.chests.waiting.filter(|_| w.dungeon || w.all.chests.hub).or(sample.then_some(5))?;
    let tint = if n >= 45 { "§4" } else if n >= 30 { "§c" } else if n >= 15 { "§e" } else { "§a" };
    let wide = pen.text(&format!("{tint}{n}§f/§4{MOST}"), [0.0; 2], WHITE);
    Some([wide, HEIGHT])
}
fn opened(pen: &mut Pen, w: &World, sample: bool) -> Option<[f32; 2]> {
    let line = |kind: usize, n: f64| format!("{}{} Chest§7: {}{} Coins", KINDS[kind].1, KINDS[kind].0.trim_end_matches(" Chest"), sign(n), short(n));
    // Told beside the menu.
    if !sample && is("chests.panel") && matches!(w.all.chests.open, Shown::Chest(_)) {
        return None;
    }
    let mut lines: Vec<String> = w.all.chests.seen.iter().filter(|_| w.dungeon).map(|c| line(c.kind, c.profit(true))).collect();
    if lines.is_empty() {
        lines = sample.then(|| vec![line(5, 5e6), line(0, 75_000.0), line(4, -624_000.0)])?;
    }
    Some(pen.lines(&lines))
}
/// `/croesusblacklist`, and with an item's id.
pub fn command(w: &mut World, id: &str) {
    if !id.is_empty() {
        let id = id.to_uppercase();
        let had = w.records.all.remove(&skip(&id)).is_some();
        if !had {
            w.records.all.insert(skip(&id), 1.0);
        }
        w.records.dirty = true;
        return w.out.tell(format!("&bCroesusBlacklist {} &6{id}", if had { "&cRemoved" } else { "&aAdded" }));
    }
    if w.all.chests.last.is_empty() {
        return w.out.tell("&cOpen a chest of a run first!");
    }
    w.out.tell("&bLast viewed chest");
    for drop in &w.all.chests.last {
        let tint = if w.records.best(&skip(&drop.id)).is_some() { "&c" } else { "&e" };
        w.out.links.push((format!("&8- {tint}{}", drop.id), format!("/croesusblacklist {}", drop.id)));
    }
    w.out.links.push(("&7Click a name to add or remove it".into(), String::new()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Fake, alone, drawn};

    fn price(id: &str) -> f64 {
        match id {
            "RECOMBOBULATOR_3000" => 8_000_000.0,
            "NECRON_HANDLE" => 6e8,
            "ENCHANTMENT_ULTIMATE_WISDOM_1" => 40_000.0,
            "ESSENCE_WITHER" => 3000.0,
            "DUNGEON_CHEST_KEY" => 100_000.0,
            "LVL_1_EPIC_SPIRIT" => 1e6,
            _ => 0.0,
        }
    }
    fn lines(text: &str) -> Vec<String> {
        text.split('|').map(str::to_owned).collect()
    }
    #[test]
    fn a_chest_is_counted() {
        let said = lines("§7Contents|§9Recombobulator 3000|§6Necron's Handle|§fEnchanted Book (§d§lWisdom I§f)|§dWither Essence §8x20|§5Mystery||§7Cost|§62,000,000 Coins|§9Dungeon Chest Key");
        let found = chest(&said, 5, 14, &price, &|id| id == "NECRON_HANDLE");
        assert_eq!(found.drops.iter().map(|d| d.id.as_str()).collect::<Vec<_>>(), ["RECOMBOBULATOR_3000", "NECRON_HANDLE", "ENCHANTMENT_ULTIMATE_WISDOM_1", "ESSENCE_WITHER"]);
        assert_eq!((found.cost, found.key, found.skips, found.bought), (2_100_000.0, true, true, false));
        assert_eq!(found.profit(true), 8_100_000.0 - 2_100_000.0);
        assert_eq!(found.profit(false), 8_040_000.0 - 2_100_000.0);
        assert!(chest(&lines("§aAlready opened!"), 0, 9, &price, &|_| false).bought);
        assert_eq!(super::found(&price, "[Lvl 1] Spirit", "§7[Lvl 1] §5Spirit").unwrap().0, "LVL_1_EPIC_SPIRIT");
    }
    #[test]
    fn menus_are_known_by_their_titles() {
        assert_eq!(shown("Croesus"), Shown::Croesus);
        assert_eq!(shown("(1/3) Croesus"), Shown::Croesus);
        assert_eq!(shown("Master Catacombs - Floor VII"), Shown::Run);
        assert_eq!(shown("Bedrock Chest"), Shown::Chest(5));
        assert_eq!(shown("Bedrock"), Shown::Chest(5));
        assert_eq!(shown("Large Chest"), Shown::None);
        let run = past(&lines("§7Opened Chest: §6Gold||§5 §8§m Kismet Feather"), 10);
        assert_eq!(run, Past { slot: 10, left: true, opened: true, kismet: false });
    }
    #[test]
    fn runs_take_the_colour_of_what_is_left() {
        let _alone = alone();
        let run = |text: &str| past(&lines(text), 10);
        let tints = ["§cNo chests opened yet!", "§7Opened Chest: §6Gold", "§7Opened Chest: §6Gold|§aNo more chests to open!"].map(|t| run_tint(&run(t)));
        assert_eq!(tints, [0xFF14_8C14, 0xFF9A_9A14, 0xFFA0_1414]);
        assert!(is_run(&lines("§cThe Catacombs|§7Floor VI|§7Opened Chest: §6Gold")) && !is_run(&lines("§aNext Page|§ePage 2")));
    }
    #[test]
    fn the_slots_of_croesus_are_coloured() {
        let _alone = alone();
        let mut all = Chests { open: Shown::Croesus, runs: vec![past(&lines("§cNo chests opened yet!"), 10), past(&lines("§aNo more chests to open!"), 11)], ..Chests::default() };
        assert_eq!(tints(&all), [(10, 0xFF14_8C14), (11, 0xFFA0_1414)]);
        // The two best still to open, best first.
        let of = |slot: usize, bought: bool| Chest { slot, bought, ..Chest::default() };
        (all.open, all.chests) = (Shown::Run, vec![of(14, false), of(12, true), of(9, false), of(10, false)]);
        assert_eq!(tints(&all), [(14, 0xFF00_FF00), (9, 0xFFFF_FF00)]);
        all.open = Shown::None;
        assert!(tints(&all).is_empty());
    }
    #[test]
    fn the_chests_of_a_run_are_listed_beside_the_menu() {
        let _alone = alone();
        let of = |kind: usize, worth: f64| Chest { kind, cost: -worth, unpriced: vec!["x".into()], ..Chest::default() };
        let mut chests = vec![of(5, 266_753.0), of(1, 158_585.0), of(0, 97_472.0), of(2, -37_709.0), of(3, -95_951.0), of(4, -370_232.0)];
        let told = listed(&chests, true, false);
        assert_eq!((told.len(), told[0].as_str(), told[5].as_str()), (6, "§8Bedrock§f: §a266 753", "§5Obsidian§f: §c-370 232"));
        let menu = [232.0, 47.0, 176.0, 166.0];
        let (at, size) = beside(menu, [640.0, 360.0], [100.0, 60.0]);
        assert_eq!((at, size), ([20.0, 53.0], 2.0));
        // Never off the screen.
        let (at, size) = beside([152.0, 47.0, 176.0, 166.0], [480.0, 270.0], [100.0, 60.0]);
        assert!(at[0] >= 4.0 && at[0] + 100.0 * size <= 140.0);
        let log = drawn([640.0, 360.0], &Fake::default(), |pen| {
            pen.rect(menu, 0xFF20_2020);
            pen.moved([20.0, 53.0], 2.0, |pen| { pen.lines(&told); });
            tinted(pen, [300.0, 80.0], 0xFF14_8C14, None, [0.0; 2]);
        });
        crate::tests::picture("croesus", &log);
        chests[0].bought = true;
        assert_eq!(listed(&chests, true, false).len(), 5);
    }
    #[test]
    fn an_open_chest_is_told_in_detail() {
        let mut found = chest(&lines("§7Contents|§9Recombobulator 3000|§5Mystery||§7Cost|§62,000,000 Coins|§9Dungeon Chest Key||§eClick to open!"), 5, 31, &price, &|_| false);
        let told: Vec<String> = detailed(&found, &[found.clone()]).iter().map(|l| plain(l)).collect();
        assert_eq!(told, ["Bedrock Profit", "", "Total Revenue 8,0M", "Recombobulator 3000 8,0M", "Mystery ?", "", "Total Cost -2,1M", "2,000,000 Coins -2,0M", "Dungeon Chest Key -100,0k", "", "Profit 5,9M", "", "All Chest Profits", "Bedrock 5,9M"]);
        // From the items themselves, when the chest tells its cost only.
        let book = written(&lines("§fEnchanted Book|§d§lWisdom I|§7Rest")).unwrap();
        assert!(found.holds(plain(&book).trim(), &book, &price, &|_| false));
        assert_eq!(written(&lines("§dWither Essence §8x20|")).unwrap(), "§dWither Essence §8x20");
        assert!(chest(&lines("§7Buy it||§7Cost|§aFREE"), 0, 31, &price, &|_| false).unpriced.is_empty());
        let _alone = alone();
        let log = drawn([960.0, 540.0], &Fake::default(), |pen| pen.moved([20.0, 60.0], 1.5, |pen| { pen.lines(&detailed(&example(), &[example()])); }));
        crate::tests::picture("chest", &log);
    }
    #[test]
    fn a_chest_is_known_by_what_shows() {
        let mut w = World::default();
        w.ticks = 100;
        assert_eq!(now_open(&w, &("Bedrock".into(), 99)), Shown::Chest(5));
        assert_eq!(now_open(&w, &("Bedrock".into(), 90)), Shown::None);
        // Croesus is known anywhere, a chest only where there are dungeons.
        assert_eq!([Shown::Croesus, Shown::Run, Shown::Chest(1)].map(|open| told_here(&w, open)), [Shown::Croesus, Shown::Run, Shown::None]);
        w.all.chests.hub = true;
        assert_eq!(told_here(&w, Shown::Chest(1)), Shown::Chest(1));
        w.menu = "Obsidian".into();
        assert_eq!(now_open(&w, &("Bedrock".into(), 99)), Shown::Chest(4));
        assert!(opener(&lines("§aOpen Reward Chest|§7Buy it||§7Cost|§62,000,000 Coins")) && !opener(&lines("§9Recombobulator 3000|§7Cost of it")));
    }
    #[test]
    fn prices_are_read() {
        assert_eq!(read_prices(0, r#"{"A":5,"B":0}"#).unwrap().len(), 1);
        assert_eq!(read_prices(1, r#"{"A":{"buyPrice":2.5,"sellPrice":1}}"#).unwrap()["A"], 2.5);
        assert!(read_prices(0, "<html>").is_none());
    }
    #[test]
    fn the_last_chest_can_be_left_out() {
        let _alone = alone();
        let mut w = World::default();
        command(&mut w, "necron_handle");
        assert!(w.records.best("skip.NECRON_HANDLE").is_some());
        command(&mut w, "NECRON_HANDLE");
        assert!(w.records.best("skip.NECRON_HANDLE").is_none());
        w.dungeon = true;
        w.all.chests.seen = vec![Chest { kind: 5, cost: 1e6, ..Chest::default() }];
        let log = drawn([960.0, 540.0], &Fake::default(), |pen| assert!(opened(pen, &w, false).is_some()));
        assert!(log.contains("-1,0M"), "{log}");
    }
}
