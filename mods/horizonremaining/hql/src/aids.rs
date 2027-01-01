//! What helps here and there: the way to an NPC pinned from its page, the players hidden in front of
//! the NPCs, Tia's relays, Trevor's animals, Melody's harp, and the hands of the game of old.

use crate::plots::number;
use crate::zones::{self, At, Block, Cx, Heard, Mark, Menu, Point, Sheet, Sight, middle};
use crate::{DATA, diana, on};
use mod_api::{ClientHost, Hand, ItemStack};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

/// Where the NPCs stand, island by island, as the NotEnoughUpdates repository has them.
const NPCS: &str = include_str!("../assets/hql/npcs.txt");
const ISLANDS: [(&str, &str); 19] = [
    ("hub", "Hub"), ("rift", "The Rift"), ("foraging_1", "The Park"), ("foraging_2", "Galatea"), ("foraging_3", "Torrhus Canyon"), ("crimson_isle", "Crimson Isle"), ("dungeon_hub", "Dungeon Hub"),
    ("mining_1", "Golemforge"), ("mining_2", "Deep Caverns"), ("mining_3", "Dwarven Mines"), ("crystal_hollows", "Crystal Hollows"), ("combat_1", "Spider's Den"), ("combat_3", "The End"),
    ("farming_1", "The Farming Islands"), ("winter", "Jerry's Workshop"), ("safari", "Critter Safari"), ("fishing_1", "Backwater Bayou"), ("lotus_atoll", "Lotus Atoll"), ("garden", "Garden"),
];
const FARM: &str = "The Farming Islands";
const RELAY: u32 = 0xFF_55FF;
const GREEN: u32 = 0x55_FF55;

/// Where the NPC the table calls `id` stands: the islands and the places.
pub fn stands(id: &str) -> Vec<(&'static str, Block)> {
    let Some(name) = id.strip_suffix("_NPC") else { return Vec::new() };
    NPCS.split('@').filter_map(|part| {
        let (island, all) = part.split_once(' ')?;
        let shown = ISLANDS.iter().find(|i| i.0 == island)?.1;
        let at = all.split_whitespace().find_map(|n| zones::block(n.strip_prefix(name)?.strip_prefix(':')?))?;
        Some((shown, at))
    }).collect()
}
/// An NPC to go to: its name and its places.
struct Pin {
    id: String,
    name: String,
    at: Vec<(&'static str, Block)>,
}
static PIN: LazyLock<Mutex<Option<Pin>>> = LazyLock::new(Mutex::default);
fn pin() -> MutexGuard<'static, Option<Pin>> {
    PIN.lock().unwrap_or_else(PoisonError::into_inner)
}
pub fn pinned(id: &str) -> bool {
    pin().as_ref().is_some_and(|p| p.id == id)
}
/// Pins the NPC of a page, or lets go of it.
pub fn turn_pin(id: &str) {
    let mut pin = pin();
    if pin.as_ref().is_some_and(|p| p.id == id) {
        *pin = None;
        return;
    }
    let at = stands(id);
    if let Some(item) = DATA.find(id).filter(|_| !at.is_empty()) {
        let name = crate::data::plain(DATA.item(item).name);
        *pin = Some(Pin { id: id.to_owned(), name: name.split(" (").next().unwrap_or("").trim().to_owned(), at });
    }
}

/// The players hidden for now, in front of the NPCs, by the name of their profile.
static HIDDEN: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
pub fn hides(name: &str) -> bool {
    HIDDEN.try_lock().is_ok_and(|h| h.contains(name))
}
/// Whether a profile is a real player's: those the server makes up have another kind of number.
pub fn real(uuid: u128) -> bool {
    uuid >> 76 & 0xF == 4
}

/// Tia's relays: the island, the place, and what she says of where it is.
pub const RELAYS: [(&str, Point, &str); 9] = [
    ("Hub", [144.0, 108.0, 93.5], "The first relay is on a branch of the large tree"),
    ("Hub", [-246.0, 123.0, 56.0], "The next relay is in the castle ruins!"),
    ("Dwarven Mines", [129.0, 232.0, 201.0], "The next relay is in the Royal Palace"),
    ("The End", [-559.5, 164.0, -286.5], "The next relay is on the highest spike of The End"),
    ("Crimson Isle", [-375.0, 207.0, -798.5], "The next relay was placed by our consultant, Odger."),
    ("Crimson Isle", [-68.5, 157.5, -878.5], "Scarleton itself has one of the most robust connection"),
    ("Hub", [93.5, 85.0, 187.5], "The next relay is on top of the shack next to the shady inn"),
    ("Dungeon Hub", [0.5, 146.5, -75.5], "The next relay is on top of a statue in the dungeon hub"),
    ("Hub", [-23.0, 86.5, -12.5], "The next relay is on top of the Auction House"),
];
/// The relay a message of Tia's is about.
pub fn relay(said: &str) -> Option<usize> {
    said.contains("Tia the Fairy").then(|| RELAYS.iter().position(|r| said.contains(r.2)))?
}
/// The order to click the sounds in, the lowest first, once the four were heard.
pub fn order(heard: &HashMap<usize, f32>) -> Vec<usize> {
    if heard.len() < 4 {
        return Vec::new();
    }
    let mut all: Vec<_> = heard.iter().map(|(slot, pitch)| (*slot, *pitch)).collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    all.into_iter().map(|s| s.0).collect()
}

const GROUNDS: [(&str, Point); 6] = [
    ("Oasis", [126.0, 77.0, -456.0]), ("Mushroom Gorge", [300.0, 80.0, -509.0]), ("Overgrown Mushroom Cave", [242.0, 60.0, -389.0]),
    ("Desert Settlement", [184.0, 86.0, -384.0]), ("Glowing Mushroom Cave", [199.0, 50.0, -512.0]), ("Desert Mountain", [255.0, 148.0, -518.0]),
];
const ANIMALS: [(&str, u32); 5] = [("Trackable", 0xFF_FFFF), ("Untrackable", 0x55_FF55), ("Undetected", 0x55_55FF), ("Endangered", 0xAA_00AA), ("Elusive", 0xFF_AA00)];
/// How long Trevor takes before the next animal, in milliseconds.
const RESTS: u64 = 20_000;
/// "[NPC] Trevor: You can find your ELUSIVE animal near the Oasis.": the rarity and the place.
pub fn quarry(said: &str) -> Option<(String, String)> {
    let rest = said.split_once("You can find your ")?.1;
    let (kind, place) = rest.split_once(" animal near the ")?;
    said.contains("Trevor: ").then(|| (kind.to_owned(), place.trim_end_matches('.').to_owned()))
}
/// What Talbot's Theodolite says: how much higher the animal is, and at what angle.
pub fn theodolite(said: &str) -> Option<(f64, f64)> {
    if said == "You are at the exact height!" {
        return Some((0.0, 0.0));
    }
    let rest = said.strip_prefix("The target is around ")?;
    let (blocks, rest) = rest.split_once(" blocks ")?;
    let angle = rest.split(" at a ").nth(1)?.split(' ').next().and_then(number)?;
    Some((number(blocks)? * if rest.starts_with("below") { -1.0 } else { 1.0 }, angle))
}
/// How far away the animal is on the ground, by those two.
pub fn around(up: f64, angle: f64) -> Option<f64> {
    let far = (90.0 - angle).to_radians().tan() * up.abs();
    (angle > 0.0 && (1.0..=500.0).contains(&far)).then_some(far)
}
/// The rarity of the animal whose name this is: "[Lv60] Elusive Cow 1,000/1,000❤".
fn animal(name: &str) -> Option<(&'static str, u32)> {
    let words = name.split_once("] ").map_or(name, |n| n.1);
    ANIMALS.into_iter().find(|a| words.to_lowercase().starts_with(&a.0.to_lowercase()))
}

/// What the harp's menu shows: the buttons to press now, and the notes one row above.
pub fn harp(kinds: &[String]) -> (Vec<usize>, Vec<usize>) {
    let is = |n: usize, what: &str| kinds.get(n).is_some_and(|k| k.contains(what));
    let now = (37..44).filter(|n| is(*n, "quartz")).collect();
    let soon = (28..35).filter(|n| is(*n, "wool") || is(*n, "terracotta")).collect();
    (now, soon)
}

#[derive(Default)]
pub struct Aids {
    hidden_at: u64,
    /// The relay whose menu is open: the sounds heard by slot, the slot last asked, the answer.
    heard: HashMap<usize, f32>,
    asked: Option<(usize, u64)>,
    order: Vec<usize>,
    /// Trevor's animal: its rarity, its place, the circles it is on, when it was seen.
    quarry: Option<(String, String)>,
    circles: Vec<(Point, f64)>,
    seen: bool,
    rested: u64,
}
impl Aids {
    pub fn leave(&mut self) {
        self.heard.clear();
        self.order.clear();
        self.circles.clear();
        self.seen = false;
        HIDDEN.lock().unwrap_or_else(PoisonError::into_inner).clear();
    }
    /// The sounds of a tick: what a relay plays after a right click.
    pub fn sounds(&mut self, notes: &[(String, f32, f32)], now: u64) {
        let Some((slot, at)) = self.asked else { return };
        if now.saturating_sub(at) > 3000 {
            self.asked = None;
            return;
        }
        let tune = |n: &&(String, f32, f32)| !["wolf", "step", "music", "ambient", "ui.button", "click"].iter().any(|s| n.0.contains(s));
        if let Some(note) = notes.iter().find(tune) {
            self.heard.entry(slot).or_insert(note.1);
            self.asked = None;
            self.order = order(&self.heard);
        }
    }
    pub fn listens(&self) -> bool {
        self.asked.is_some()
    }
    /// The player clicked slot `n` of the menu titled `title`.
    pub fn clicks(&mut self, title: &str, n: usize, right: bool, now: u64) {
        if title.contains("Network Relay") && right && self.order.is_empty() {
            self.asked = Some((n, now));
        }
    }
    pub fn follow(&mut self, s: &Sight, c: &mut Cx) {
        self.lead(s, c);
        self.crowd(s);
        self.relays(s, c);
        if s.area == FARM {
            self.track(s, c);
        }
    }
    /// The way to the NPC that is pinned.
    fn lead(&self, s: &Sight, c: &mut Cx) {
        let mut pin = pin();
        let Some(p) = &*pin else { return };
        let Some((_, at)) = p.at.iter().find(|a| a.0 == s.area) else {
            let (island, at) = p.at[0];
            c.texts[zones::RELAY].push(format!("§6» §f{}§7: §b{island} §7{} {} {}", p.name, at[0], at[1], at[2]));
            return;
        };
        let at = middle(*at);
        if s.far(at) < 3.5 {
            *pin = None;
            return;
        }
        c.marks.push(Mark { at: At::Spot([at[0], at[1] - 0.5, at[2]]), half: 0.4, tall: 1.9, rgb: 0xFF_AA00, through: true, line: true, label: format!("§6{}", p.name), bar: None });
        c.texts[zones::RELAY].push(format!("§6» §f{}§7: §b{} §7{:.0} {:.0} {:.0}", p.name, if s.place.is_empty() { &s.area } else { &s.place }, at[0].floor(), at[1].floor(), at[2].floor()));
    }
    /// Those who stand in front of an NPC.
    fn crowd(&mut self, s: &Sight) {
        if s.now.saturating_sub(self.hidden_at) < 500 {
            return;
        }
        self.hidden_at = s.now;
        let mut hidden = HIDDEN.lock().unwrap_or_else(PoisonError::into_inner);
        hidden.clear();
        if !s.on("npc_players") {
            return;
        }
        let Some(list) = s.host.client_session().client_tab_list() else { return };
        let players: HashSet<&str> = list.entries.iter().filter(|e| real(e.uuid)).map(|e| e.name.as_str()).collect();
        let own = s.host.local_player().map(|p| p.entity().id());
        let all: Vec<_> = s.things().iter().filter(|t| t.kind == "player" && Some(t.entity.id()) != own).filter_map(|t| Some((t.entity.name(s.host)?, t.at))).collect();
        let is = |name: &str| players.contains(crate::data::plain(name).trim());
        // An NPC is a player the list has not; one alone in the list's silence hides nobody.
        let npcs: Vec<Point> = all.iter().filter(|a| !is(&a.0)).map(|a| a.1).collect();
        for (name, at) in all.iter().filter(|a| is(&a.0)) {
            if npcs.iter().any(|n| diana::far(*n, *at) < 2.5) {
                hidden.insert(crate::data::plain(name).trim().to_owned());
            }
        }
    }
    fn relays(&self, s: &Sight, c: &mut Cx) {
        let all = s.on("tia_all");
        let next = c.book.text("relay").parse::<usize>().ok().filter(|_| s.on("tia_next"));
        for (n, (island, at, _)) in RELAYS.iter().enumerate().filter(|r| all || next == Some(r.0)) {
            if *island == s.area {
                let base = [at[0], at[1].floor(), at[2]];
                c.marks.push(Mark { at: At::Spot(base), half: 0.5, tall: 1.0, rgb: RELAY, through: true, line: next == Some(n), label: format!("§dRelay {}", n + 1), bar: None });
            }
        }
        if let Some(n) = next.filter(|n| *n < RELAYS.len()) {
            c.texts[zones::RELAY].push(format!("§dTia§7: §fRelay {}/9 §b{}", n + 1, RELAYS[n].0));
        }
    }
    /// Trevor's animal: where it is said to be, then itself.
    fn track(&mut self, s: &Sight, c: &mut Cx) {
        if !s.on("trapper") {
            return;
        }
        if let Some((kind, place)) = &self.quarry {
            // The scoreboard knows better where it is by now.
            let now = s.rows.iter().find_map(|r| Some(crate::data::plain(r).trim().strip_prefix("Location: ")?.trim().to_owned()));
            let place = now.as_deref().filter(|p| GROUNDS.iter().any(|g| g.0 == *p)).unwrap_or(place);
            c.texts[zones::RELAY].push(format!("§2Trevor§7: §f{kind} §7- §b{place}"));
            let mut seen = false;
            for t in s.things() {
                let Some((name, rgb)) = animal(&t.name) else { continue };
                if s.sees(t.at) {
                    seen = true;
                    c.marks.push(Mark::named(t, 1.4, rgb).told(format!("§l{name}")).led(true));
                }
            }
            if seen && !self.seen {
                c.alert("pop_trapper", "Trevor", s.say("hql.trap.seen"));
            }
            self.seen |= seen;
            if !seen {
                if self.circles.is_empty() {
                    if let Some(ground) = GROUNDS.iter().find(|g| g.0 == place) {
                        c.marks.push(Mark { at: At::Spot(ground.1), half: 0.0, tall: 0.0, rgb: GREEN, through: true, line: true, label: format!("§a{place}"), bar: None });
                    }
                }
                for (at, far) in &self.circles {
                    c.wires.extend(zones::circle(*at, *far, 0xFF_AA00));
                }
            }
        } else if self.rested > s.now {
            c.texts[zones::RELAY].push(format!("§2Trevor§7: §b{}s", (self.rested - s.now).div_ceil(1000)));
        } else if self.rested > 0 {
            self.rested = 0;
            c.alert("pop_trapper", "Trevor", s.say("hql.trap.ready"));
        }
    }
    pub fn hear(&mut self, h: &Heard, said: &str, c: &mut Cx) {
        if let Some(n) = relay(said) {
            c.book.put("relay", n);
        } else if said == "You completed the maintenance on the relay!" {
            c.book.drop("relay");
            (self.heard, self.order) = Default::default();
        } else if let Some(quarry) = quarry(said) {
            c.alert("pop_trapper", &quarry.0, quarry.1.clone());
            (self.quarry, self.circles, self.seen, self.rested) = (Some(quarry), Vec::new(), false, 0);
        } else if self.quarry.is_some() && (said.contains("Return to the Trapper soon to get a new animal to hunt!") || said.contains("You ran out of time and the animal disappeared!")) {
            (self.quarry, self.circles, self.rested) = (None, Vec::new(), h.now + RESTS);
        } else if self.quarry.is_some() && let Some((up, angle)) = theodolite(said) {
            let base = [h.feet[0], h.feet[1] + up, h.feet[2]];
            self.circles.extend(around(up, angle).map(|far| (base, far)));
        }
    }
    pub fn menu(&mut self, m: &Menu, sheet: &mut Sheet) {
        if m.title.starts_with("Harp - ") {
            if m.on("harp_help") {
                let kinds: Vec<String> = m.stacks.iter().map(|s| s.as_ref().map_or_else(String::new, |s| s.item().id(m.host).to_string())).collect();
                let (now, soon) = harp(&kinds);
                sheet.frames.extend(soon.iter().map(|n| (*n, 0xFF_AA00)));
                // The button a note comes to, and those to press at once.
                sheet.frames.extend(soon.iter().map(|n| (n + 9, 0xFF_AA00)));
                sheet.frames.extend(now.iter().map(|n| (*n, GREEN)));
                sheet.words.extend((37..44).map(|n| (n, format!("{}{}", if now.contains(&n) { "§a§l" } else { "§7" }, n - 36))));
            }
            return;
        }
        if !m.title.contains("Network Relay") {
            self.heard.clear();
            self.order.clear();
            return;
        }
        if !m.on("tia_help") {
            return;
        }
        for (slot, lines) in m.filled().filter(|i| i.0 < 54) {
            if lines.iter().any(|l| l.contains("Done!")) && self.order.first() == Some(&slot) {
                self.order.remove(0);
            }
            if let Some(n) = self.order.iter().position(|o| *o == slot) {
                sheet.words.push((slot, format!("§a§l{}", n + 1)));
                if n == 0 {
                    sheet.frames.push((slot, GREEN));
                }
            } else if self.order.is_empty() && !self.heard.contains_key(&slot) && lines.iter().any(|l| l.contains("Hear!")) {
                sheet.frames.push((slot, 0xFF_FF55));
                sheet.words.push((slot, "§e?".into()));
            }
        }
    }
}

/// The hand of the game of old: a sword held up while the button is, and neither it nor a bow
/// that dips each time the server says again what it is. The offset, then pitch, yaw and roll.
pub fn hand(kind: &str, holds_up: bool, equip: f32) -> Option<([f32; 3], [f32; 3])> {
    let sword = kind.ends_with("_sword");
    if !sword && !kind.ends_with(":bow") {
        return None;
    }
    // What the game lowers it by, given back.
    let back = equip * 0.6;
    if !(sword && holds_up) {
        return (equip > 0.0).then_some(([0.0, back, 0.0], [0.0; 3]));
    }
    let turn = [-102.25_f32, 13.365, 78.05];
    // The pose is asked for around the hand, where the game turns around the eyes.
    let hand = [0.56_f32, -0.52 - back, -0.72];
    let held = turned(hand, turn);
    let raise = [-0.141_421_36, 0.08, 0.141_421_36];
    Some((std::array::from_fn(|n| hand[n] + raise[n] - held[n] + if n == 1 { back } else { 0.0 }), turn))
}
/// A point turned by roll, then yaw, then pitch, in degrees.
pub fn turned(p: [f32; 3], [pitch, yaw, roll]: [f32; 3]) -> [f32; 3] {
    let ([x, y, z], (s, c)) = (p, roll.to_radians().sin_cos());
    let [x, y] = [x * c - y * s, x * s + y * c];
    let (s, c) = yaw.to_radians().sin_cos();
    let [x, z] = [x * c + z * s, z * c - x * s];
    let (s, c) = pitch.to_radians().sin_cos();
    [x, y * c - z * s, y * s + z * c]
}
/// The slot of the hotbar that was last chosen, and since when.
static CHOSEN: Mutex<(u8, u64)> = Mutex::new((0, 0));
/// How the hand is held instead, when it holds a sword or a bow.
pub fn holds(host: &dyn ClientHost, hand: Hand, stack: Option<&ItemStack>, equip: f32) -> Option<([f32; 3], [f32; 3])> {
    if hand != Hand::Main || !on(host, "old_hands") {
        return None;
    }
    let kind = stack?.item().id(host).to_string();
    if !kind.ends_with("_sword") && !kind.ends_with(":bow") {
        return None;
    }
    let (now, slot) = (host.millis(), host.local_player().and_then(|p| p.selected_slot(host)).unwrap_or(0) as u8);
    let mut chosen = CHOSEN.lock().unwrap_or_else(PoisonError::into_inner);
    if chosen.0 != slot {
        *chosen = (slot, now);
    }
    // Another item taken in hand comes up as it always did.
    if now.saturating_sub(chosen.1) < 400 {
        return None;
    }
    let up = host.screen_menu().is_none() && host.all_keybinds().iter().any(|k| k.id == "key.use" && host.is_key_down(&k.key));
    self::hand(&kind, up, equip)
}
