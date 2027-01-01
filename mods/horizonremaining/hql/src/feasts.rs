//! The events of the year, each with what serves in it, and what the experimentation table brings.

use crate::data::{brief, plain, time};
use crate::digs::{CUBE, edges, held_id, sees, tracer};
use crate::haul::{Hauls, Kind, RUNS};
use crate::hollows::Fate;
use crate::ui::World;
use crate::waters::{Bag, ring};
use crate::{DATA, Game, board, calendar, carnival, etherwarp, experiment, farm, hud, lockable, on, own_feet, own_place, paint, plots, ui};
use mod_api::{ClientHost, DrawContext, EntityRef, EquipmentSlot, Hand, SubmitCustomGeometryEvent, WorldDepth};
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

type Point = [f64; 3];
type Block = [i32; 3];

/// The blocks of text, by their place.
pub const TEXTS: usize = 16;
/// How many of them are written here; the others are of `years`.
const OWN: usize = 8;
const TABLE: usize = 0;
const EVENT: usize = 1;
const FIESTA: usize = 2;
const ICE: usize = 3;
const GIFTS: usize = 4;
const JYRRE: usize = 5;
const CROPS: usize = 6;
const BINGO: usize = 7;

pub const WORKSHOP: &str = "Jerry's Workshop";
const ISLAND: &str = "Private Island";
const OFTEN: u64 = 250;
/// How long the rewards of the table take to be told, and how long between two reminders.
const COMES: u64 = 3000;
const REMINDS: u64 = 15 * 60_000;
/// How long a word over the table's menu stays.
const TELLS: u64 = 6000;
/// How many players there are to give a present to.
const PLAYERS: u32 = 600;
/// How far the zombies and the ice are looked for, and how long a lamp stays lit.
const REACH: f64 = 48.0;
const LAMP: u64 = 6000;

/// The zombies of the shootout: the helmet, what they are worth, how long they stay, their colour.
const ZOMBIES: [(&str, u32, u64, u32); 4] = [
    ("leather_helmet", 30, 8000, 0xA5_5A2A),
    ("iron_helmet", 50, 7000, 0xE0_E0E0),
    ("golden_helmet", 80, 6000, 0xFF_D700),
    ("diamond_helmet", 120, 5000, 0x2C_D6FA),
];
/// What the ice gives, where it gives more than one.
const MANY: [(&str, i64); 4] = [("Packed Ice", 32), ("Enchanted Ice", 9), ("Ice Bait", 16), ("Glowy Chum Bait", 16)];

/// What is kept from one time to the next.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Kept {
    /// The Superpairs since the last ULTRA-RARE, and the experience they gave.
    pub dry: u32,
    pub dry_xp: u64,
    /// The day the tickets were taken, and the year of the cake.
    pub ticket: u64,
    pub cake: u64,
    pub gifts: Option<u32>,
    pub jyrre: u64,
    /// The crops in season, and until when.
    pub crops: Vec<String>,
    pub season: u64,
    /// The goals of the bingo card, whether each is reached, and when it was read.
    pub goals: Vec<(String, bool)>,
    pub card: u64,
}
pub fn write(k: &Kept) -> String {
    let mut out = format!("dry {}\ndryxp {}\nticket {}\ncake {}\njyrre {}\nseason {}\ncard {}\n", k.dry, k.dry_xp, k.ticket, k.cake, k.jyrre, k.season, k.card);
    out.extend(k.gifts.map(|n| format!("gifts {n}\n")));
    out.extend(k.crops.iter().map(|c| format!("crop {c}\n")));
    out.extend(k.goals.iter().map(|(name, done)| format!("goal {} {name}\n", u8::from(*done))));
    out
}
pub fn read(text: &str) -> Kept {
    let mut k = Kept::default();
    for (key, value) in text.lines().filter_map(|l| l.split_once(' ')) {
        let n = value.parse::<u64>().unwrap_or(0);
        match key {
            "dry" => k.dry = n as u32,
            "dryxp" => k.dry_xp = n,
            "ticket" => k.ticket = n,
            "cake" => k.cake = n,
            "jyrre" => k.jyrre = n,
            "season" => k.season = n,
            "card" => k.card = n,
            "gifts" => k.gifts = Some(n as u32),
            "crop" => k.crops.push(value.to_owned()),
            "goal" => k.goals.extend(value.split_once(' ').map(|(done, name)| (name.to_owned(), done == "1"))),
            _ => {}
        }
    }
    k
}

#[derive(Default)]
struct Feasts {
    area: String,
    looked: u64,
    entered: u64,
    hauls: Hauls,
    file: String,
    kept: Kept,
    saved: Kept,
    /// Until when the lines are those of the table's rewards, and whether this game gave an ULTRA-RARE.
    opened: u64,
    rare: bool,
    said: Option<(String, u64)>,
    /// When the player was last at the table.
    table: u64,
    ticket: u64,
    cake: u64,
    bag: Bag,
    ice: Vec<Block>,
    shoots: bool,
    zombies: BTreeMap<u32, (EntityRef, usize, u64, bool)>,
    lamp: Option<(Block, u64)>,
    read: (String, u64),
}
static FEASTS: LazyLock<Mutex<Feasts>> = LazyLock::new(Mutex::default);
fn feasts() -> MutexGuard<'static, Feasts> {
    FEASTS.lock().unwrap_or_else(PoisonError::into_inner)
}
pub fn leave() {
    let mut f = feasts();
    let f = &mut *f;
    f.area.clear();
    f.ice.clear();
    f.zombies.clear();
    (f.lamp, f.shoots, f.looked, f.entered, f.bag) = (None, false, 0, 0, Bag::default());
}
pub fn restart() {
    feasts().hauls.restart();
}
fn alert(host: &dyn ClientHost, key: &str, title: &str, line: String) {
    if on(host, key) && on(host, "notifs_events") {
        ui().hud.announce(key, title.to_owned(), line, host.millis());
        ring(host);
    }
}

/// At each tick.
pub fn follow(host: &dyn ClientHost) {
    if !lockable(host) {
        return;
    }
    let (now, Some(feet)) = (host.millis(), own_feet(host)) else { return };
    let mut f = feasts();
    let f = &mut *f;
    if now.saturating_sub(f.looked) >= if f.shoots { 100 } else { OFTEN } {
        f.looked = now;
        let area = crate::souls::island(&Game(host).area()).to_owned();
        if area != f.area {
            (f.area, f.entered) = (area, now);
        }
        keep(host, f);
        near(host, f, feet, now);
        remind(host, f, now);
        texts(host, f, now);
    }
    if mines(&f.area) {
        for (name, n) in f.bag.gains(host, now).into_iter().filter(|g| fiesta(&g.0)) {
            f.hauls.add(Kind::Fiesta, &name, n, now);
        }
    }
    f.hauls.tick(now);
    f.hauls.save(&Game(host), now);
}
pub fn mines(area: &str) -> bool {
    ["Golemforge", "Deep Caverns", "Dwarven Mines", "Crystal Hollows"].contains(&area) || area.contains("Glacite") || area.contains("Mineshaft")
}
/// What only the Mining Fiesta gives.
fn fiesta(name: &str) -> bool {
    ["Refined Mineral", "Glossy Gemstone"].contains(&name)
}
fn keep(host: &dyn ClientHost, f: &mut Feasts) {
    let game = Game(host);
    let file = {
        let mut ui = ui();
        ui.storage.load(&game);
        f.hauls.at(&game, ui.storage.file("feasts"));
        ui.storage.file("events")
    };
    if file != f.file {
        f.kept = read(&game.load(&file).unwrap_or_default());
        (f.file, f.saved) = (file, f.kept.clone());
    } else if f.kept != f.saved {
        game.keep(&f.file, &write(&f.kept));
        f.saved = f.kept.clone();
    }
}
/// The ice that holds something, and the zombies.
fn near(host: &dyn ClientHost, f: &mut Feasts, feet: Point, now: u64) {
    f.ice.clear();
    let ice = f.area == WORKSHOP && on(host, "ice_marks");
    if !f.shoots {
        f.zombies.clear();
    }
    let Some(level) = host.client_session().client_level().filter(|_| ice || f.shoots) else { return };
    let eye = own_place(host).unwrap_or(feet);
    let mut there = Vec::new();
    for entity in level.entities_in(host, feet.map(|n| n - REACH), feet.map(|n| n + REACH)).unwrap_or_default() {
        let Some(kind) = entity.kind(host).map(|k| k.id(host).to_string()) else { continue };
        let Some(at) = entity.position(host) else { continue };
        if ice && kind.ends_with("armor_stand") && f.ice.len() < 40 {
            let slots = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet, EquipmentSlot::MainHand, EquipmentSlot::OffHand];
            let has: Vec<_> = slots.into_iter().filter_map(|slot| carnival::worn(host, entity, slot).map(|stack| (slot, stack))).collect();
            // A present or a block alone on its head; the players' statues wear a head of theirs.
            if let [(EquipmentSlot::Head, stack)] = &has[..] && !stack.display_name_plain(host).is_some_and(|n| plain(&n).trim().ends_with("Head")) {
                let block = [at[0].floor() as i32, at[1].floor() as i32 + 2, at[2].floor() as i32];
                let is_ice = level.block_state(host, block).and_then(|s| host.block_state_string(s)).is_some_and(|s| ["ice", "packed_ice"].contains(&crate::trees::block(&s)));
                if is_ice {
                    f.ice.push(block);
                }
            }
        } else if f.shoots && kind.ends_with(":zombie") {
            let helmet = carnival::worn(host, entity, EquipmentSlot::Head).map(|s| s.item().id(host).to_string()).unwrap_or_default();
            if let Some(which) = ZOMBIES.iter().position(|z| helmet.ends_with(z.0)) {
                let visible = sees(host, eye, [at[0], at[1] + 1.2, at[2]]);
                there.push(entity.id());
                f.zombies.entry(entity.id()).or_insert((entity, which, now, visible)).3 = visible;
            }
        }
    }
    f.zombies.retain(|id, _| there.contains(id));
}
/// What is not to be missed.
fn remind(host: &dyn ClientHost, f: &mut Feasts, now: u64) {
    // Not at once: the world is still coming.
    if now.saturating_sub(f.entered) < 15_000 {
        return;
    }
    let (game, unix) = (Game(host), hud::unix());
    if f.kept.ticket != unix / 86_400 && (f.ticket == 0 || now.saturating_sub(f.ticket) > REMINDS) && on(host, "pop_ticket") {
        let mayor = ui().hud.board.mayor.as_ref().is_some_and(open);
        if mayor {
            f.ticket = now;
            alert(host, "pop_ticket", "Carnival Tickets", game.say("hql.fest.ticket"));
        }
    }
    let new_year = || board::latest().rows.iter().any(|r| plain(r).contains("New Year Event!"));
    if f.kept.cake != year(unix) && (f.cake == 0 || now.saturating_sub(f.cake) > REMINDS) && on(host, "pop_cake") && new_year() {
        f.cake = now;
        alert(host, "pop_cake", "New Year Cake", game.say("hql.fest.cake"));
    }
}
fn year(unix: u64) -> u64 {
    calendar::day(unix) / 372 + 1
}
/// Whether the carnival is open under this mayor.
fn open(mayor: &board::Mayor) -> bool {
    mayor.perks.iter().chain(mayor.minister.iter().map(|m| &m.1)).any(|p| p.contains("Carnival"))
}
/// The event the player list tells of, and its time: "Event: Mining Fiesta", " Ends In: 1h".
pub fn running(tab: &[String]) -> Option<(String, bool, String)> {
    let at = tab.iter().position(|l| plain(l).trim().starts_with("Event: "))?;
    let name = plain(&tab[at]).trim()["Event: ".len()..].trim().to_owned();
    let (starts, left) = tab[at + 1..].iter().take(3).map(|l| plain(l)).find_map(|l| {
        let l = l.trim();
        l.strip_prefix("Ends In: ").map(|t| (false, t.to_owned())).or_else(|| l.strip_prefix("Starts In: ").map(|t| (true, t.to_owned())))
    })?;
    Some((name, starts, left))
}
fn texts(host: &dyn ClientHost, f: &mut Feasts, now: u64) {
    let game = Game(host);
    let say = |key: &str| game.say(key);
    let is = |key: &str| on(host, key);
    let (unix, open) = (hud::unix(), host.screen_menu().is_some());
    let mut out: [Vec<String>; TEXTS] = Default::default();
    let held = held_id(host.local_held_stack(Hand::Main).as_ref());
    let tab: Vec<String> = host.client_session().client_tab_list().iter().flat_map(|t| &t.entries).map(|e| board::flat(&e.display)).collect();
    let event = running(&tab);
    if let Some((name, starts, left)) = &event {
        out[EVENT] = vec![format!("§6{name} §7{}: §b{left}", say(if *starts { "hql.fest.starts" } else { "hql.fest.ends" }))];
    }
    let mut ui = ui();
    let ui = &mut *ui;
    let hauls = &f.hauls;
    let hauled = |hud: &hud::Hud, kind| hud.haul(hauls, kind, is("fest_total"), open, &ui.prices, &DATA, &say);
    let recent = |kind, within| hauls.since(kind, within, now) || crate::haul::paused(Some(kind));
    if f.area == ISLAND && (recent(Kind::Table, 600_000) || f.table > 0 && now.saturating_sub(f.table) < 60_000) {
        out[TABLE] = hauled(&ui.hud, Kind::Table);
        if out[TABLE].is_empty() {
            out[TABLE].push(Hauls::title(Kind::Table, &say));
        }
        out[TABLE].push(format!("§e{}§7: §b{} Superpairs §7({} XP)", say("hql.fest.dry"), f.kept.dry, brief(f.kept.dry_xp as f64)));
    }
    let fiesta = event.as_ref().filter(|e| e.0.contains("Mining Fiesta") && !e.1 && mines(&f.area));
    if fiesta.is_some() || recent(Kind::Fiesta, 600_000) {
        out[FIESTA] = hauled(&ui.hud, Kind::Fiesta);
        if let Some((.., left)) = fiesta {
            let head = format!("§6§lMining Fiesta§7: §b{left}");
            if out[FIESTA].is_empty() { out[FIESTA].push(head) } else { out[FIESTA][0] = head }
        }
    }
    if f.area == WORKSHOP && recent(Kind::Ice, 600_000) {
        out[ICE] = hauled(&ui.hud, Kind::Ice);
    }
    if held.ends_with("_GIFT") && let Some(n) = f.kept.gifts {
        out[GIFTS] = vec![format!("§e{}§7: {}{n}§7/{PLAYERS}", say("hql.fest.gifts"), if n >= PLAYERS { "§a" } else { "§b" })];
    }
    if let Some(left) = f.kept.jyrre.checked_sub(unix).filter(|left| *left > 0) {
        out[JYRRE] = vec![format!("§6Refined Bottle of Jyrre§7: §b{}", time(left as f64))];
    }
    if (f.area == "Garden" || f.area == crate::garden::FARMS) && let Some(left) = f.kept.season.checked_sub(unix).filter(|l| *l > 0 && !f.kept.crops.is_empty()) {
        out[CROPS] = vec![format!("§6§l{}§7: §b{}", say("hql.fest.season"), time(left as f64)), format!("§a{}", f.kept.crops.join("§7, §a"))];
    }
    let bingo = !f.kept.goals.is_empty() && unix.saturating_sub(f.kept.card) < 8 * 86_400 && board::latest().rows.iter().any(|r| r.contains('Ⓑ') || plain(r).trim() == "Bingo");
    if bingo {
        out[BINGO] = goals(&f.kept.goals);
    }
    for (n, lines) in out.into_iter().enumerate().take(OWN) {
        ui.hud.fest[n] = lines;
    }
}
/// The goals still to reach.
pub fn goals(all: &[(String, bool)]) -> Vec<String> {
    let left: Vec<_> = all.iter().filter(|g| !g.1).collect();
    let mut out = vec![format!("§6§lBingo §7({}/{})", all.len() - left.len(), all.len())];
    out.extend(left.iter().take(8).map(|g| format!(" §c✖ §f{}", g.0)));
    if left.len() > 8 {
        out.push(format!(" §8+{}", left.len() - 8));
    }
    out
}

/// "141k", "2,500" or "1.2M".
fn amount(text: &str) -> Option<u64> {
    let text = text.trim().replace(',', "");
    let (n, unit) = match text.chars().last()? {
        'k' | 'K' => (&text[..text.len() - 1], 1e3),
        'M' => (&text[..text.len() - 1], 1e6),
        _ => (&text[..], 1.0),
    };
    n.parse::<f64>().ok().map(|n| (n * unit).round() as u64)
}
/// A line of the table's rewards.
#[derive(Debug, PartialEq)]
pub enum Reward {
    Xp(u64),
    Goods(String),
}
pub fn reward(line: &str) -> Option<Reward> {
    let said = line.trim().strip_prefix('+')?.trim();
    if let Some(n) = said.strip_suffix(" Enchanting Exp") {
        return amount(n).map(Reward::Xp);
    }
    if said.is_empty() || said.ends_with("Superpairs clicks") || said.ends_with("Clicks") {
        return None;
    }
    let said = said.strip_prefix("[Lvl 1] ").unwrap_or(said);
    let book = said.rsplit_once(' ').is_some_and(|w| crate::essence::unroman(w.1).is_some()) && DATA.named(said).is_none();
    Some(Reward::Goods(if book { format!("Enchanted Book ({said})") } else { said.to_owned() }))
}
/// What a block of ice gave, and how many.
pub fn treasure(said: &str) -> Option<(String, i64)> {
    let name = said.strip_prefix("FROZEN TREASURE! You found ")?.trim_end_matches('!').trim();
    Some((name.to_owned(), MANY.iter().find(|m| m.0 == name).map_or(1, |m| m.1)))
}

/// What becomes of a message of the ice, once counted.
fn hides(host: &dyn ClientHost) -> Fate {
    if on(host, "ice_hide") { Fate::Goes } else { Fate::Stays }
}
/// Hears a message of the chat.
pub fn hear(host: &dyn ClientHost, flat: &str, moved: &[(String, f64)]) -> Fate {
    if !lockable(host) {
        return Fate::Stays;
    }
    let line = plain(flat);
    let (said, now, game) = (line.trim(), host.millis(), Game(host));
    let mut f = feasts();
    let f = &mut *f;
    for (name, n) in moved.iter().filter_map(|(id, n)| Some((DATA.item(DATA.find(id)?).plain_name(), *n))).filter(|m| m.1 > 0.0 && fiesta(m.0)) {
        f.hauls.add(Kind::Fiesta, name, n as i64, now);
    }
    if let Some(rest) = said.strip_prefix("You claimed the ").and_then(|r| r.strip_suffix(" rewards!")) {
        (f.opened, f.table) = (now + COMES, now);
        if rest == "Superpairs" {
            f.hauls.add(Kind::Table, RUNS, 1, now);
            if !std::mem::take(&mut f.rare) {
                f.kept.dry += 1;
            }
        }
        return Fate::Stays;
    }
    if now < f.opened && let Some(reward) = reward(&line) {
        match reward {
            Reward::Xp(n) => {
                f.hauls.add(Kind::Table, crate::haul::XP, n as i64, now);
                f.kept.dry_xp += n;
            }
            Reward::Goods(name) => f.hauls.add(Kind::Table, &name, 1, now),
        }
        return Fate::Stays;
    }
    if let Some((name, n)) = treasure(said) {
        f.hauls.add(Kind::Ice, RUNS, 1, now);
        f.hauls.add(Kind::Ice, &name, n, now);
        return hides(host);
    } else if said == "COMPACT! You found an Enchanted Ice!" {
        f.hauls.add(Kind::Ice, "Enchanted Ice", 1, now);
        return hides(host);
    } else if said.starts_with("+1 Unique Gift given! To ") {
        f.kept.gifts = Some(f.kept.gifts.unwrap_or(0) + 1);
    } else if said.starts_with("You consumed a Refined Bottle of Jyrre") {
        let lasts = said.rsplit_once(" for ").and_then(|w| plots::seconds(w.1.trim_end_matches('!')));
        f.kept.jyrre = hud::unix() + lasts.unwrap_or(3600);
    } else if said.starts_with("WOAH! ") && said.contains(" summoned ") && said.contains("Reindrake") {
        alert(host, "pop_reindrake", "Reindrake", game.say("hql.fest.reindrake"));
    } else if said == "You claimed a New Year Cake!" {
        f.kept.cake = year(hud::unix());
    } else if said.starts_with("You claimed Carnival Ticket") || said.contains("Carnival Leader: You've already claimed your Carnival Tickets") {
        f.kept.ticket = hud::unix() / 86_400;
    } else if said == "SPOOKY! A Trick or Treat Chest has appeared!" {
        alert(host, "pop_chest", "Trick or Treat Chest", game.say("hql.fest.chest"));
    } else if said == "PARTY! A Party Chest has appeared!" {
        alert(host, "pop_chest", "Party Chest", game.say("hql.fest.chest"));
    } else if said == "[NPC] Carnival Cowboy: Good luck, pal!" {
        (f.shoots, f.lamp) = (true, None);
    } else if said == "Zombie Shootout" {
        (f.shoots, f.lamp) = (false, None);
    } else if let Some(name) = said.strip_prefix("BINGO GOAL COMPLETE! ") {
        f.kept.goals.iter_mut().filter(|g| g.0 == name).for_each(|g| g.1 = true);
    }
    Fate::Stays
}
/// A lamp of the shootout is lit or goes out.
pub fn changed(host: &dyn ClientHost, at: Block, old: mod_api::BlockState, new: mod_api::BlockState) {
    let Ok(mut f) = FEASTS.try_lock() else { return };
    if !f.shoots || old == new {
        return;
    }
    let lit = |state| host.block_state_string(state).filter(|s| s.contains("redstone_lamp")).map(|s| s.contains("lit=true"));
    match (lit(old), lit(new)) {
        (Some(false), Some(true)) => f.lamp = Some((at, host.millis())),
        (Some(true), Some(false)) if f.lamp.is_some_and(|l| l.0 == at) => f.lamp = None,
        _ => {}
    }
}
/// The zombies to mark: all, or those worth the most.
fn targets<'a>(host: &dyn ClientHost, f: &'a Feasts) -> impl Iterator<Item = &'a (EntityRef, usize, u64, bool)> {
    let best = f.zombies.values().filter(|z| z.3).map(|z| z.1).max().filter(|_| on(host, "shoot_best"));
    f.zombies.values().filter(move |z| z.3 && best.is_none_or(|b| z.1 == b))
}
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(f) = FEASTS.try_lock() else { return };
    if f.ice.is_empty() && !f.shoots {
        return;
    }
    let (mut quads, mut lines) = (Vec::new(), Vec::new());
    let mut box_of = |at: Block, rgb: u32| {
        let (sides, rims) = etherwarp::marked(at, CUBE, rgb, 0x40, WorldDepth::Tested);
        quads.extend(sides);
        lines.extend(rims);
    };
    f.ice.iter().for_each(|at| box_of(*at, 0x55_FF55));
    if f.shoots {
        if let Some((at, _)) = f.lamp.filter(|_| on(host, "shoot_lamp")) {
            box_of(at, 0xFF_5555);
            lines.extend(host.camera().map(|t| tracer(event.view.camera, etherwarp::look([t.yaw, t.pitch]), at.map(|n| f64::from(n) + 0.5), 0xFF_5555)));
        }
        if on(host, "shoot_marks") {
            for (entity, which, ..) in targets(host, &f) {
                let Some([x, y, z]) = entity.position(host) else { continue };
                lines.extend(edges([x - 0.4, y, z - 0.4], [x + 0.4, y + 2.0, z + 0.4], ZOMBIES[*which].3, WorldDepth::Tested));
            }
        }
    }
    let _ = event.draw.quads(&quads);
    let _ = event.draw.lines(&lines);
}
/// How long each zombie and the lamp still stay, over them.
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (Ok(f), true) = (FEASTS.try_lock(), lockable(host)) else { return };
    if !f.shoots {
        return;
    }
    let (now, screen) = (host.millis(), draw.size());
    let mut write = |left: u64, whole: u64, at: Point| {
        if let Some([x, y]) = host.project(at).map(|at| paint::on_screen(at, screen)) {
            let label = format!("{:.1}s", left as f64 / 1000.0);
            let rgb = if left * 3 > whole * 2 { 0x55_FF55 } else if left * 3 > whole { 0xFF_FF55 } else { 0xFF_5555 };
            draw.text(&label, [(x - draw.text_width(&label) / 2.0).floor(), y.floor() - 4.0], 0xFF00_0000 | rgb, true);
        }
    };
    if on(host, "shoot_timer") {
        for (entity, which, since, _) in targets(host, &f) {
            if let (Some([x, y, z]), Some(left)) = (entity.position(host), (since + ZOMBIES[*which].2).checked_sub(now)) {
                write(left, ZOMBIES[*which].2, [x, y + 2.5, z]);
            }
        }
    }
    if on(host, "shoot_lamp") && let Some((at, since)) = f.lamp && let Some(left) = (since + LAMP).checked_sub(now) {
        write(left, LAMP, at.map(|n| f64::from(n) + 0.5));
    }
}

/// A card of the Superpairs was turned: maybe the rarest.
pub fn uncovers(host: &dyn ClientHost, lines: &[String]) {
    let Some(first) = lines.first().map(|l| plain(l)).filter(|l| l.contains("ULTRA-RARE")) else { return };
    let Ok(mut f) = FEASTS.try_lock() else { return };
    if std::mem::replace(&mut f.rare, true) {
        return;
    }
    (f.kept.dry, f.kept.dry_xp) = (0, 0);
    if on(host, "exp_rare") {
        let what = lines.iter().skip(1).map(|l| plain(l).trim().to_owned()).find(|l| !l.is_empty()).unwrap_or(first);
        f.said = Some((what, host.millis() + TELLS));
        let _ = host.play_local_sound(&mod_api::SoundPlay::ui("minecraft:ui.toast.challenge_complete"), 0);
    }
}
/// Reads the menus of the events, and says over the table's what is to be said there.
pub fn slots(host: &dyn ClientHost, draw: &mut dyn DrawContext, title: &str, rect: [f32; 4], ui: &crate::ui::Ui) {
    let (Some(menu), Ok(mut f), true) = (host.screen_menu(), FEASTS.try_lock(), lockable(host)) else { return };
    let (f, now, game) = (&mut *f, host.millis(), Game(host));
    if title.starts_with("Experimentation Table") || experiment::titled(title).is_some() {
        f.table = now;
        let mut p = paint::Painter { draw: &mut *draw, mouse: [-1.0; 2], zones: &mut Vec::<([f32; 4], ())>::new(), plain: false };
        if let Some((what, _)) = f.said.as_ref().filter(|s| now < s.1) {
            experiment::tell(&mut p, rect, "ULTRA-RARE !", what);
        } else if title.starts_with("Experimentation Table") && on(host, "exp_guardian") && ui.pets.out.as_ref().is_some_and(|o| !o.name.contains("Guardian")) {
            experiment::tell(&mut p, rect, &game.say("hql.fest.guardian"), &game.say("hql.fest.guardian_why"));
        }
        return;
    }
    if f.read.0 == title && now.saturating_sub(f.read.1) < OFTEN || !["All Crops", "Bingo Card", "Generow", "Baker"].contains(&title) {
        return;
    }
    f.read = (title.to_owned(), now);
    let items: Vec<Option<Vec<String>>> = (0..54).map_while(|n| menu.slot(host, n)).map(|s| s.map(|s| game.lines(&s).iter().map(|l| plain(l)).collect())).collect();
    let unix = hud::unix();
    match title {
        "All Crops" => {
            if let Some((crops, left)) = in_season(&items) {
                (f.kept.crops, f.kept.season) = (crops, left.map_or_else(|| calendar::month_ends(unix), |left| (unix + left) / 60 * 60));
            }
        }
        "Bingo Card" => {
            let goals = card(&items);
            if !goals.is_empty() {
                // To the hour: it is not written again each time.
                (f.kept.goals, f.kept.card) = (goals, unix / 3600 * 3600);
            }
        }
        "Generow" => {
            let says = |l: &String| l.trim().strip_prefix("Unique Players Gifted: ").and_then(|n| n.replace(',', "").split('/').next()?.trim().parse().ok());
            if let Some(n) = items.iter().flatten().flatten().find_map(says) {
                f.kept.gifts = Some(n);
            }
        }
        _ => f.kept.cake = year(unix),
    }
}
/// The four crops in season, and in how many seconds others come.
pub fn in_season(items: &[Option<Vec<String>>]) -> Option<(Vec<String>, Option<u64>)> {
    let name = |n: usize| items.get(n)?.as_ref()?.first().map(|l| l.trim().to_owned()).filter(|l| farm::named(l).is_some());
    let crops: Vec<_> = [11, 12, 14, 15].into_iter().filter_map(name).collect();
    let next = items.iter().flatten().flatten().filter_map(|l| plots::seconds(l.trim().strip_prefix("Will be in-season in ")?.trim_end_matches('!'))).min();
    (crops.len() == 4).then_some((crops, next))
}
/// The player's own goals of a bingo card.
pub fn card(items: &[Option<Vec<String>>]) -> Vec<(String, bool)> {
    let own = |lines: &&Vec<String>| lines.iter().any(|l| l.trim().ends_with("Personal Goal"));
    items.iter().flatten().filter(own).filter_map(|lines| Some((lines.first()?.trim().to_owned(), lines.iter().any(|l| l.contains("GOAL REACHED"))))).collect()
}

