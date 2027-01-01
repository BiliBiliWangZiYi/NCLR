//! What ties the slayers to the game: reads the scoreboard, the chat, the names over the mobs and
//! what the server says of them, and draws what `slay` makes of it.
//!
//! `SLAY` is always taken before the window's own lock, never while it is held.

use crate::digs::{CUBE, Slots, draw_slots, edges, far, held_id, middle, sees, tell, tracer};
use crate::haul::{Hauls, Kind, RUNS};
use crate::hollows::Fate;
use crate::slay::{self, BOSSES, Book, DEMONS, INFERNO, Kills, Pace, Quest, SVEN, Said, Stage, TARANTULA, TUNES, Tag, VAMPIRE, VOIDGLOOM, key};
use crate::ui::World;
use crate::{DATA, Game, board, data, diana, etherwarp, hud, later, lockable, on, own_feet, own_name, own_place, paint, settings, ui};
use mod_api::{ClientHost, DrawContext, EntityRef, EquipmentSlot, Hand, Identifier, SubmitCustomGeometryEvent, WorldDepth, WorldLine, WorldQuad};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

type Point = [f64; 3];
type Block = [i32; 3];

/// The blocks of text of the slayers, in the order of the HUD's.
pub const TEXTS: usize = 6;
const QUEST: usize = 0;
const FIGHT: usize = 1;
const PROFIT: usize = 2;
const METER: usize = 3;
const ARMOUR: usize = 4;
const DAGGERS: usize = 5;
/// The trackers, in the order of the bosses.
const KINDS: [Kind; 6] = [Kind::Zombie, Kind::Spider, Kind::Wolf, Kind::Vampire, Kind::Enderman, Kind::Blaze];
/// How often who is near is looked at, in milliseconds, and how far they may be.
const OFTEN: u64 = 100;
const NEAR: f64 = 40.0;
/// How long after a boss what comes is still its loot, and how long the blocks of text stay.
const LOOT: u64 = 30_000;
const STAYS: u64 = 120_000;
/// How long a cocoon, a glyph that landed and the laser of a Voidgloom Seraph last, in milliseconds.
const COCOON: u64 = 6350;
const GLYPH: u64 = 5000;
const LASER: u64 = 8200;
/// The effect of a Re-Heated Gummy Polar Bear, in seconds.
const BEAR: u64 = 3600;

/// What the bosses drop that comes into the inventory or the sacks.
const DROPS: [&[&str]; 6] = [
    &["REVENANT_FLESH", "FOUL_FLESH", "UNDEAD_CATALYST", "BEHEADED_HORROR", "REVENANT_CATALYST", "SNAKE_RUNE", "FESTERING_MAGGOT", "REVENANT_VISCERA", "SCYTHE_BLADE", "SEVERED_HAND", "SHARD_OF_THE_SHREDDED", "WARDEN_HEART", "DYE_MATCHA", "GOLDEN_POWDER", "REVENANT_FRAGMENT"],
    &["TARANTULA_WEB", "TOXIC_ARROW_POISON", "SPIDER_CATALYST", "TARANTULA_CATALYST", "FLY_SWATTER", "TARANTULA_TALISMAN", "VIAL_OF_VENOM", "DIGESTED_MOSQUITO", "SHRIVELED_WASP", "ENSNARED_SNAIL", "TARANTULA_SILK", "PRIMORDIAL_EYE", "DYE_BRICK_RED", "TARANTULA_FRAGMENT", "BURNING_EYE", "SPIDERS_DEN_TOP_TRAVEL_SCROLL"],
    &["WOLF_TOOTH", "HAMSTER_WHEEL", "FURBALL", "RED_CLAW_EGG", "OVERFLUX_CAPACITOR", "BOWL_OF_FRESH_AIR", "GRIZZLY_BAIT", "GOLDEN_TOOTH", "EVER_REGENERATING_HEART", "NATURE_SPIRIT", "POINTY_EYE", "SOUL_OF_THE_OMEGA", "PLASMA_NUCLEUS", "DYE_CELESTE", "SVEN_FRAGMENT", "WEAK_WOLF_CATALYST", "PARK_CAVE_TRAVEL_SCROLL"],
    &["COVEN_SEAL", "HEMOVIBE", "VAMPIRIC_MELON", "BUBBA_BLISTER", "CHOCOLATE_CHIP", "GUARDIAN_LUCKY_BLOCK", "MCGRUBBER_BURGER", "UNFANGED_VAMPIRE_PART", "DYE_SANGRIA"],
    &["NULL_SPHERE", "TWILIGHT_ARROW_POISON", "SUMMONING_EYE", "TRANSMISSION_TUNER", "HAZMAT_ENDERMAN", "NULL_ATOM", "POCKET_ESPRESSO_MACHINE", "HANDY_BLOOD_CHALICE", "SINFUL_DICE", "EXCEEDINGLY_RARE_ENDER_ARTIFACT_UPGRADER", "ETHERWARP_MERGER", "PET_SKIN_ENDERMAN_SLAYER", "ENDSTONE_IDOL", "JUDGEMENT_CORE", "DYE_BYZANTIUM", "ENDERMAN_CORTEX_REWRITER", "VOIDGLOOM_FRAGMENT"],
    &["DERELICT_ASHE", "ENCHANTED_BLAZE_POWDER", "WISP_POTION", "ARROW_BUNDLE_MAGMA", "MANA_DISINTEGRATOR", "SCORCHED_BOOKS", "KELVIN_INVERTER", "BLAZE_ROD_DISTILLATE", "MAGMA_CREAM_DISTILLATE", "NETHER_STALK_DISTILLATE", "CRUDE_GABAGOOL_DISTILLATE", "SCORCHED_POWER_CRYSTAL", "ARCHFIEND_DICE", "FINE_OPAL_GEM", "FLAWED_OPAL_GEM", "HIGH_CLASS_ARCHFIEND_DICE", "WILSON_ENGINEERING_PLANS", "SUBZERO_INVERTER", "DYE_FLAME", "BLAZE_ASHES", "CORRUPTED_NETHER_STAR", "INFERNO_FRAGMENT", "SWORD_OF_BAD_HEALTH", "NETHERRACK_LOOKING_SUNSHADE", "DYE_CYCLAMEN"],
];

/// The heads that count, by the picture they wear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Head {
    Nukekubi,
    Ichor,
    Spring,
    /// The Yang Glyph on its way: a stand with a beacon.
    Glyph,
}
const PICTURES: [(Head, &str); 3] = [
    (Head::Nukekubi, "eb07594e2df273921a77c101d0bfdfa1115abed5b9b2029eb496ceba9bdbb4b3"),
    (Head::Ichor, "c0340923a6de4825a176813d133503eff186db0896e32b6704928c2a2bf68422"),
    (Head::Spring, "77f7a7bc8ac86f23ca7bf98afeb76960227e1832fe209a3026f6ceb8bde74f54"),
];
/// The one whose picture is written in a packet: the address of it is in base64, in a long run.
pub fn pictured(body: &[u8]) -> Option<Head> {
    let sign = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/');
    for run in body.split(|b| !sign(b)).filter(|r| r.len() >= 120) {
        // Its length before it may look like a part of it.
        for from in 0..4 {
            let run = &run[from..];
            let text = std::str::from_utf8(&run[..run.len() / 4 * 4]).ok()?;
            let Some(said) = crate::json::decode(text) else { continue };
            let said = String::from_utf8_lossy(&said).into_owned();
            if let Some(found) = PICTURES.iter().find(|p| said.contains(p.1)) {
                return Some(found.0);
            }
        }
    }
    None
}
/// The item of SkyBlock that lies on the ground, as the body of a `set_entity_data` packet has it:
/// the entity, the item's id and how many.
pub fn lies(mut body: &[u8]) -> Option<(u32, String, i64)> {
    const ID: [u8; 5] = [8, 0, 2, b'i', b'd'];
    let id = diana::varint(&mut body)?;
    let at = body.windows(5).position(|w| w == ID)? + 5;
    let long = usize::from(u16::from_be_bytes([*body.get(at)?, *body.get(at + 1)?]));
    let name = std::str::from_utf8(body.get(at + 2..at + 2 + long)?).ok()?.to_owned();
    // Alone, the stack comes first: its place, its type, then how many.
    let count = body.strip_prefix(&[8]).and_then(|mut rest| {
        diana::varint(&mut rest)?;
        diana::varint(&mut rest)
    });
    Some((u32::from_ne_bytes(id.to_ne_bytes()), name, i64::from(count.filter(|n| (1..=64).contains(n)).unwrap_or(1))))
}
/// Whether an Enderman carries a block, where that is what the packet tells first.
pub fn carries(mut body: &[u8]) -> Option<(u32, bool)> {
    let id = diana::varint(&mut body)?;
    let mut body = body.strip_prefix(&[16])?;
    diana::varint(&mut body)?;
    Some((u32::from_ne_bytes(id.to_ne_bytes()), diana::varint(&mut body)? != 0))
}

/// Who is near.
struct Being {
    entity: EntityRef,
    kind: String,
    at: Point,
    name: String,
}
impl Being {
    fn is(&self, kind: &str) -> bool {
        self.kind == kind
    }
    fn stand(&self) -> bool {
        self.is("armor_stand")
    }
}
fn flat(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}
fn apart(a: Point, b: Point) -> f64 {
    crate::souls::far(a, b)
}
/// The player's own boss.
#[derive(Clone)]
struct Fight {
    entity: Option<EntityRef>,
    tag: Tag,
    at: Point,
    /// The most health it has.
    most: f64,
    /// Whether it hides in one of its wolves.
    hides: bool,
}
#[derive(Default)]
struct Slay {
    looked: u64,
    zone: String,
    quest: Option<Quest>,
    kills: Kills,
    book: Book,
    hauls: Hauls,
    pace: Pace,
    /// When the quest and the boss came, and when the last one ended.
    started: Option<u64>,
    fought: Option<u64>,
    ended: u64,
    fight: Option<Fight>,
    soon: bool,
    wrong: u64,
    /// The minibosses in view with their names, those already told, and those about to be.
    minis: Vec<(EntityRef, &'static str, bool)>,
    told: BTreeSet<u32>,
    comes: Vec<(&'static str, u64)>,
    spoke: u64,
    cocoon: u64,
    /// Where a boss that can't be hurt was, and when it was said.
    shield: Option<(Point, u64)>,
    frenzy: Option<u32>,
    frenzied: bool,
    glyph: Option<(Block, u64)>,
    hand: bool,
    glyphed: bool,
    laser: Option<u64>,
    heads: Vec<(EntityRef, Head)>,
    eggs: Vec<(Point, String)>,
    pillars: Vec<(Point, [u32; 2])>,
    tuned: Vec<(EntityRef, usize)>,
    soul: Option<EntityRef>,
    mania: Option<(u64, bool)>,
    /// What was told once: the explosion, the pits, the steak, the claws, the health.
    boom: bool,
    pits: bool,
    steak: bool,
    claws: bool,
    melon: bool,
    /// Until when the polar bear lasts, in seconds of the clock, and when it was last asked for.
    bear: u64,
    bears: String,
    asked: u64,
    ground: Vec<(Point, String)>,
    bag: Option<BTreeMap<String, i64>>,
    effigies: Vec<Block>,
    /// When the message that calls Maddox is due.
    calls: u64,
}
static SLAY: LazyLock<Mutex<Slay>> = LazyLock::new(Mutex::default);
fn slay() -> MutexGuard<'static, Slay> {
    SLAY.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Whether there is something to do here; the boss fought, from 1; its number among the entities.
static HERE: AtomicBool = AtomicBool::new(false);
static FIGHTS: AtomicU32 = AtomicU32::new(0);
static BODY: AtomicU32 = AtomicU32::new(u32::MAX);
/// What is hidden, for the hooks that can't ask: the names of the mobs of each boss, then those below.
static HIDES: AtomicU32 = AtomicU32::new(0);
const DAMAGE: u32 = 1 << 8;
const PUFFS: u32 = 1 << 9;
const FADE: u32 = 1 << 10;
const FLAMES: u32 = 1 << 11;
const PUPS: u32 = 1 << 12;
const MUTE_TARA: u32 = 1 << 13;
const MUTE_SVEN: u32 = 1 << 14;
const MUTE_BLAZE: u32 = 1 << 15;
const SPRINGS: u32 = 1 << 16;
const LYING: u32 = 1 << 17;
fn hides(what: u32) -> bool {
    HIDES.load(Relaxed) & what != 0
}
/// Who glows and in which colour, and who still shows while the others fade.
static GLOW: Mutex<BTreeMap<u32, u32>> = Mutex::new(BTreeMap::new());
static KEEP: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
/// Where the boss is, for the particles.
static SPOT: Mutex<Option<Point>> = Mutex::new(None);
/// The heads worn and the items that lie, as the server told them.
static HEADS: Mutex<BTreeMap<u32, Head>> = Mutex::new(BTreeMap::new());
static ITEMS: Mutex<BTreeMap<u32, (String, i64)>> = Mutex::new(BTreeMap::new());
const MOST: usize = 2000;
/// The number of the beacon among the items, once asked; when a wither was last heard, from the start.
static BEACONS: AtomicI32 = AtomicI32::new(-1);
static SPRUNG: AtomicU64 = AtomicU64::new(0);
fn lock<T>(what: &'static Mutex<T>) -> MutexGuard<'static, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The world was left: the quest goes on, who was near is gone.
pub fn leave() {
    let mut s = slay();
    let s = &mut *s;
    (s.looked, s.fight, s.soul, s.glyph, s.laser, s.mania, s.shield, s.bag) = (0, None, None, None, None, None, None, None);
    s.minis.clear();
    s.told.clear();
    s.comes.clear();
    s.heads.clear();
    s.eggs.clear();
    s.pillars.clear();
    s.tuned.clear();
    s.ground.clear();
    s.effigies.clear();
    s.zone.clear();
    quiet();
    lock(&HEADS).clear();
    lock(&ITEMS).clear();
    BEACONS.store(-1, Relaxed);
}
fn quiet() {
    HERE.store(false, Relaxed);
    FIGHTS.store(0, Relaxed);
    BODY.store(u32::MAX, Relaxed);
    HIDES.store(0, Relaxed);
    lock(&GLOW).clear();
    lock(&KEEP).clear();
    *lock(&SPOT) = None;
}
/// Starts the session of the trackers again.
pub fn restart() {
    let mut s = slay();
    s.hauls.restart();
    s.book.times.clear();
}
fn alert(host: &dyn ClientHost, key: &str, title: &str, line: &str, now: u64) {
    if on(host, key) {
        ui().hud.announce(key, title.to_owned(), line.to_owned(), now);
    }
}
/// The value chosen of `settings::PICKS[n]`.
fn pick(host: &dyn ClientHost, n: usize) -> f64 {
    settings::PICKS[n].2[settings::picked(host, n)]
}

/// At each tick.
pub fn follow(host: &mut dyn ClientHost) {
    let now = host.millis();
    if !lockable(host) {
        if HERE.load(Relaxed) {
            quiet();
            ui().hud.slay = Default::default();
        }
        return;
    }
    let Some(feet) = own_feet(host) else { return };
    let mut s = slay();
    let s = &mut *s;
    if now.saturating_sub(s.looked) >= OFTEN {
        s.looked = now;
        look(host, s, feet, now);
    }
    s.hauls.tick(now);
    s.hauls.save(&Game(host), now);
    s.book.save(&Game(host));
    if s.calls > 0 && now >= s.calls {
        s.calls = 0;
        if s.quest.is_none_or(|q| q.stage == Stage::Slain) {
            let mut text = paint::styled(&format!("§6HQL §8> §e§n{}", Game(host).say("hql.slay.call")));
            text.style.click = Some(mod_api::text::TextClick::RunCommand("/call slayer".into()));
            let _ = host.chat_line(text);
        }
    }
}
/// Opens Maddox's menu: the player pressed the key.
pub fn call() {
    later().send.push("call slayer".into());
}

fn look(host: &dyn ClientHost, s: &mut Slay, feet: Point, now: u64) {
    let game = Game(host);
    let say = |key: &str| game.say(key);
    let rows = board::latest().rows;
    let area = |r: &String| {
        let r = data::plain(r);
        r.split_once(['⏣', 'ф']).map(|(_, name)| name.trim().to_owned())
    };
    if let Some(zone) = rows.iter().find_map(area) {
        s.zone = zone;
    }
    {
        let mut ui = ui();
        ui.storage.load(&game);
        s.hauls.at(&game, ui.storage.file("slayer"));
        s.book.at(&game, ui.storage.file("slaybook"));
        let file = ui.storage.file("gummy");
        if file != s.bears {
            s.bear = game.load(&file).and_then(|t| t.trim().parse().ok()).unwrap_or(0);
            s.bears = file;
        }
    }
    let before = s.quest;
    s.quest = Quest::read(&rows);
    follow_quest(host, s, before, now);
    let zone = slay::zoned(&s.zone);
    let château = zone == Some(VAMPIRE);
    if s.quest.is_none() && zone.is_none() {
        s.fight = None;
        s.minis.clear();
        s.ground.clear();
        if HERE.load(Relaxed) {
            quiet();
        }
    } else {
        HERE.store(true, Relaxed);
        s.effigies = if château && on(host, "slay_effigies") { slay::effigies(&rows) } else { Vec::new() };
        near(host, s, feet, now);
        warn(host, s, now);
        hide(host, s);
        loot(host, s, now);
    }

    let mut texts: [Vec<String>; TEXTS] = Default::default();
    let which = s.quest.map(|q| q.boss).or(zone);
    let recent = s.quest.is_some() || s.ended > 0 && now.saturating_sub(s.ended) < STAYS;
    let mut ui = ui();
    let boost = if ui.hud.board.mayor.as_ref().is_some_and(|m| m.perks.iter().any(|p| p.contains("Slayer XP Buff"))) { 1.25 } else { 1.0 };
    if let Some(n) = which {
        let gain = s.quest.filter(|q| q.boss == n).map_or(0.0, |q| q.xp(boost));
        if recent {
            texts[QUEST] = quest_lines(host, s, n, gain, now, &say);
            texts[METER] = if s.book.all[n].goal.is_some() || s.book.all[n].meter > 0.0 { s.book.all[n].meter_lines(gain, &say) } else { Vec::new() };
        }
        if s.hauls.since(KINDS[n], 300_000, now) || crate::haul::paused(Some(KINDS[n])) {
            texts[PROFIT] = ui.hud.haul(&s.hauls, KINDS[n], on(host, "slay_total"), host.screen_menu().is_some(), &ui.prices, &DATA, &say);
        }
        if recent && let Some(player) = host.local_player() {
            let living = mod_api::LivingRef::new(player.entity());
            let worn = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet].into_iter().filter_map(|slot| living.equipment(host, slot));
            texts[ARMOUR] = worn.filter_map(|stack| slay::upgrade(&game.lines(&stack))).collect();
        }
    }
    if s.fight.is_some() || now < s.cocoon {
        texts[FIGHT] = fight_lines(host, s, now, &say);
    }
    if which == Some(INFERNO) && recent {
        texts[DAGGERS] = dagger_lines(host, s, &say);
    }
    ui.hud.slay = texts;
}
/// Goes by what the scoreboard says of the quest.
fn follow_quest(host: &dyn ClientHost, s: &mut Slay, before: Option<Quest>, now: u64) {
    let Some(quest) = s.quest else {
        s.fought = None;
        return;
    };
    let game = Game(host);
    if before.is_none_or(|b| b.boss != quest.boss || b.tier != quest.tier) {
        s.kills = Kills::default();
        s.soon = false;
        s.started.get_or_insert(now);
    }
    s.kills.see(quest.stage);
    match quest.stage {
        Stage::Grind([have, need]) => {
            s.fought = None;
            let part = have / need * 100.0;
            if part < 50.0 {
                s.soon = false;
            } else if !s.soon && part >= pick(host, settings::SOON_AT) {
                s.soon = true;
                if on(host, &key("soon", quest.boss)) {
                    alert(host, "slay_soon", &game.say("hql.slay.soon"), &format!("{} ({part:.0}%)", quest.title()), now);
                }
            }
            if let Some(other) = slay::zoned(&s.zone) && other != quest.boss && now.saturating_sub(s.wrong) > 60_000 {
                s.wrong = now.max(1);
                alert(host, "slay_wrong", &game.say("hql.slay.wrong"), &quest.title(), now);
            }
        }
        Stage::Fight if s.fought.is_none() => {
            s.fought = Some(now);
            s.pace.clear();
            (s.boom, s.pits, s.steak, s.claws, s.frenzied, s.glyphed) = (false, false, false, false, false, false);
            if on(host, &key("spawn", quest.boss)) {
                alert(host, "slay_spawn", &game.say("hql.slay.spawn"), &quest.title(), now);
            }
            bear(host, s, quest, now);
        }
        _ => {}
    }
}
/// Asks for a Re-Heated Gummy Polar Bear where the heat counts.
fn bear(host: &dyn ClientHost, s: &mut Slay, quest: Quest, now: u64) {
    if quest.boss == TARANTULA && s.bear <= hud::unix() && now.saturating_sub(s.asked) > 10_000 {
        s.asked = now.max(1);
        alert(host, "slay_bear", "Gummy Polar Bear", &Game(host).say("hql.slay.bear"), now);
    }
}

/// Reads who is near: the player's own boss, the minibosses, and what the names say.
fn near(host: &dyn ClientHost, s: &mut Slay, feet: Point, now: u64) {
    let Some(level) = host.client_session().client_level() else { return };
    let (own, eye) = (own_name(host), own_place(host).unwrap_or(feet));
    let me = host.local_player().map(|p| p.entity().id());
    let all: Vec<Being> = level.entities_in(host, feet.map(|n| n - NEAR), feet.map(|n| n + NEAR)).unwrap_or_default().into_iter().filter(|e| Some(e.id()) != me).filter_map(|entity| {
        let kind = entity.kind(host)?.id(host).to_string();
        let name = entity.custom_name(host).ok().flatten().map(|n| data::plain(&n.plain())).unwrap_or_default();
        Some(Being { entity, kind: kind.trim_start_matches("minecraft:").to_owned(), at: entity.position(host)?, name })
    }).collect();
    let stands: Vec<&Being> = all.iter().filter(|b| b.stand() && !b.name.is_empty()).collect();
    // The body under a name.
    let under = |at: Point, kinds: &[&str]| {
        let close = all.iter().filter(|b| !b.stand() && (kinds.is_empty() && !b.is("item") && !b.is("player") && !b.kind.ends_with("display") || kinds.contains(&b.kind.as_str())));
        close.filter(|b| flat(b.at, at) < 1.5 && (-5.0..2.0).contains(&(b.at[1] - at[1]))).min_by(|a, b| apart(a.at, at).total_cmp(&apart(b.at, at)))
    };

    // The player's own: whose it is stands beside its name.
    let mine = |at: Point| stands.iter().filter(|b| flat(b.at, at) < 0.6 && (b.at[1] - at[1]).abs() < 4.0).any(|b| slay::owner(&b.name) == Some(own.as_str()));
    let named: Vec<(Tag, Point)> = stands.iter().filter_map(|b| Some((slay::tag(&b.name)?, b.at))).collect();
    let wanted = |t: &Tag| s.quest.is_some_and(|q| q.boss == t.boss && q.stage == Stage::Fight);
    let found = named.iter().find(|(t, at)| t.health != Some(0.0) && mine(*at)).or_else(|| {
        let mut close = named.iter().filter(|(t, at)| wanted(t) && t.health != Some(0.0) && apart(*at, feet) < 20.0);
        close.next().filter(|_| close.next().is_none())
    });
    let old = s.fight.take();
    if let Some((tag, at)) = found {
        let body = under(*at, BOSSES[tag.boss].kinds);
        let quest = s.quest.filter(|q| q.boss == tag.boss);
        let most = quest.map_or(0.0, |q| q.health(tag.name)).max(tag.health.unwrap_or(0.0)).max(old.as_ref().filter(|o| o.tag.name == tag.name).map_or(1.0, |o| o.most));
        if let Some(health) = tag.health {
            s.pace.see(health, now);
        }
        let hides = tag.boss == SVEN && (tag.name == "Packmaster Soul" || body.is_none_or(|b| b.entity.is_invisible(host) == Some(true)));
        s.fight = Some(Fight { entity: body.map(|b| b.entity), tag: tag.clone(), at: body.map_or([at[0], at[1] - 2.0, at[2]], |b| b.at), most, hides });
    }
    let fight = s.fight.clone();
    let boss = fight.as_ref().map(|f| f.at);
    let close = |at: Point, most: f64| boss.is_some_and(|b| apart(b, at) < most);

    // The minibosses.
    let before = std::mem::take(&mut s.minis);
    for (n, name, stand) in stands.iter().filter_map(|b| slay::mini(&b.name).map(|(n, name)| (n, name, *b))) {
        if s.quest.is_none_or(|q| q.boss != n) || s.minis.len() >= 20 {
            continue;
        }
        let Some(body) = under(stand.at, &[]) else { continue };
        let seen = sees(host, eye, [body.at[0], body.at[1] + 1.0, body.at[2]]) || before.iter().any(|m| m.0 == body.entity && m.2);
        if s.told.insert(body.entity.id()) && on(host, &key("minipop", n)) {
            s.comes.push((name, now));
        }
        s.minis.push((body.entity, name, seen));
    }
    // The chat says which are the player's: it may come a little after.
    let (due, wait): (Vec<_>, Vec<_>) = std::mem::take(&mut s.comes).into_iter().partition(|c| now.saturating_sub(c.1) > 500);
    s.comes = wait;
    for (name, at) in due {
        let own = s.spoke > 0 && s.spoke.abs_diff(at) < 2000;
        alert(host, "slay_minipop", name, &Game(host).say(if own { "hql.slay.mini.own" } else { "hql.slay.mini.other" }), now);
    }

    // What stands around the boss say.
    s.eggs.clear();
    s.pillars.clear();
    s.tuned.clear();
    (s.frenzy, s.soul) = (None, None);
    let which = fight.as_ref().map(|f| f.tag.boss);
    let (mut mania, mut claws, mut boom) = (false, false, false);
    for b in &stands {
        let name = b.name.trim();
        match which {
            Some(slay::REVENANT) => boom |= name == "Boom!" && close(b.at, 5.0),
            Some(TARANTULA) => {
                if name == "SHOOT ME!" {
                    let left = stands.iter().find(|o| apart(o.at, b.at) < 2.5 && slay::egg(o.name.trim()).is_some()).and_then(|o| slay::egg(o.name.trim()));
                    s.eggs.push((b.at, left.map_or(String::new(), |(seconds, hits)| format!("{hits} - {seconds}s"))));
                }
            }
            Some(SVEN) => {
                if close(b.at, 5.0) && let Some((Some(count), _)) = slay::timer(name) {
                    s.frenzy = Some(count);
                }
            }
            Some(INFERNO) => {
                if let Some(pillar) = slay::pillar(name).filter(|_| close(b.at, 20.0)) {
                    s.pillars.push((b.at, pillar));
                }
                if let Some(tune) = slay::tune(name).filter(|_| close(b.at, 12.0)) {
                    let kinds = ["blaze", DEMONS[0].1, DEMONS[1].1];
                    if let Some(body) = under(b.at, &kinds) {
                        s.tuned.push((body.entity, tune));
                    }
                }
            }
            Some(VAMPIRE) => {
                mania |= name.contains("MANIA") && close(b.at, 12.0);
                claws |= name.contains("TWINCLAWS") && close(b.at, 5.0);
            }
            _ => {}
        }
    }
    if let Some(fight) = fight.as_ref().filter(|f| f.hides && on(host, "slay_soul")) {
        let wolves = all.iter().filter(|b| b.is("wolf") && b.entity.is_invisible(host) != Some(true));
        s.soul = wolves.filter(|b| flat(b.at, fight.at) < 2.0).min_by(|a, b| flat(a.at, fight.at).total_cmp(&flat(b.at, fight.at))).map(|b| b.entity);
    }

    let game = Game(host);
    if boom && !s.boom {
        alert(host, "slay_boom", "BOOM !", &game.say("hql.slay.boom"), now);
    }
    s.boom = boom;
    if claws && !s.claws {
        alert(host, "slay_claws", "TWINCLAWS", &game.say("hql.slay.claws"), now);
    }
    s.claws = claws;
    let enough = s.frenzy.is_some_and(|n| f64::from(n) >= pick(host, settings::FRENZY_AT));
    if enough && !s.frenzied {
        alert(host, "slay_frenzy", &game.say("hql.slay.frenzy.now"), &format!("Bloodfrenzy x{}", s.frenzy.unwrap_or(0)), now);
    }
    s.frenzied = enough;
    s.mania = mania.then(|| {
        let below = [feet[0].floor() as i32, (feet[1] - 0.2).floor() as i32, feet[2].floor() as i32];
        let floor = level.block_state(host, below).and_then(|b| host.block_state_string(b)).unwrap_or_default();
        (s.mania.map_or(now, |m| m.0), floor.contains("green_terracotta"))
    });
    let ride = fight.as_ref().filter(|f| f.tag.boss == VOIDGLOOM).and_then(|f| f.entity?.vehicle(host));
    s.laser = ride.map(|_| s.laser.unwrap_or(now));

    // The heads and the glyph on its way.
    let mut flies = false;
    {
        let worn = lock(&HEADS);
        s.heads = all.iter().filter_map(|b| Some((b.entity, *worn.get(&b.entity.id())?))).filter(|(entity, head)| {
            let at = entity.position(host).unwrap_or(feet);
            flies |= *head == Head::Glyph && close(at, 20.0);
            match head {
                Head::Nukekubi => on(host, "slay_heads"),
                Head::Ichor => on(host, "slay_ichor"),
                Head::Spring => on(host, "slay_spring"),
                Head::Glyph => on(host, "slay_beacon") && close(at, 20.0),
            }
        }).collect();
    }
    let holds = s.hand && which == Some(VOIDGLOOM);
    s.glyph = s.glyph.filter(|g| now < g.1);
    let glyph = holds || flies || s.glyph.is_some();
    if glyph && !s.glyphed {
        alert(host, "slay_glyph", "YANG GLYPH", &game.say(if holds { "hql.slay.glyph.hand" } else { "hql.slay.glyph.fly" }), now);
    }
    s.glyphed = glyph;

    // What lies around, worth taking.
    s.ground.clear();
    if on(host, "slay_loot") {
        let (items, ui, least) = (lock(&ITEMS), ui(), pick(host, settings::LOOT_FROM));
        for b in all.iter().filter(|b| b.is("item")) {
            let Some((id, n)) = items.get(&b.entity.id()) else { continue };
            let Some(item) = DATA.find(id) else { continue };
            let worth = ui.prices.any(id).unwrap_or(0.0) * *n as f64;
            if worth >= least && s.ground.len() < 30 {
                let many = if *n > 1 { format!("{n}x ") } else { String::new() };
                let price = if worth > 0.0 { format!(" §6{} Coins", data::brief(worth)) } else { String::new() };
                s.ground.push((b.at, format!("{many}{}{price}", DATA.item(item).name)));
            }
        }
    }
    outline(host, s, eye);
    // Whoever has something to do with the fight still shows.
    let mut keep: BTreeSet<u32> = s.minis.iter().map(|m| m.0.id()).chain(s.heads.iter().map(|h| h.0.id())).chain(s.tuned.iter().map(|t| t.0.id())).chain(s.soul.map(|e| e.id())).chain(me).collect();
    if let Some(at) = boss {
        keep.extend(all.iter().filter(|b| !b.is("player") && apart(b.at, at) < 4.0).map(|b| b.entity.id()));
    }
    keep.extend(fight.as_ref().and_then(|f| f.entity).map(|e| e.id()));
    *lock(&KEEP) = keep;
    *lock(&SPOT) = boss;
    FIGHTS.store(which.map_or(0, |n| n as u32 + 1), Relaxed);
    BODY.store(fight.and_then(|f| f.entity).map_or(u32::MAX, |e| e.id()), Relaxed);
}
/// Chooses who glows: only whom the player could see.
fn outline(host: &dyn ClientHost, s: &Slay, eye: Point) {
    let mut glow = BTreeMap::new();
    if let Some(fight) = &s.fight && let Some(entity) = fight.entity {
        let n = fight.tag.boss;
        let tuned = s.tuned.iter().find(|t| t.0 == entity).filter(|_| on(host, "slay_attune"));
        let seen = sees(host, eye, [fight.at[0], fight.at[1] + 1.0, fight.at[2]]);
        if seen && let Some((_, tune)) = tuned {
            glow.insert(entity.id(), TUNES[*tune].1);
        } else if seen && on(host, &key("mark", n)) {
            glow.insert(entity.id(), if s.shield.is_some() { 0xAA_AAAA } else { BOSSES[n].rgb });
        }
    }
    if on(host, "slay_attune") {
        glow.extend(s.tuned.iter().filter(|t| t.0.position(host).is_some_and(|[x, y, z]| sees(host, eye, [x, y + 1.0, z]))).map(|(entity, tune)| (entity.id(), TUNES[*tune].1)));
    }
    if let Some(quest) = s.quest && on(host, &key("mini", quest.boss)) {
        glow.extend(s.minis.iter().filter(|m| m.2).map(|m| (m.0.id(), 0xFF_AA00)));
    }
    if let Some(soul) = s.soul && soul.position(host).is_some_and(|[x, y, z]| sees(host, eye, [x, y + 1.0, z])) {
        glow.insert(soul.id(), 0xFF_FF55);
    }
    glow.extend(s.heads.iter().filter(|h| h.1 == Head::Nukekubi).filter(|t| t.0.position(host).is_some_and(|[x, y, z]| sees(host, eye, [x, y + 1.0, z]))).map(|h| (h.0.id(), 0xFF_5555)));
    *lock(&GLOW) = glow;
}
/// The alerts that go by the health of the boss or of the player.
fn warn(host: &dyn ClientHost, s: &mut Slay, now: u64) {
    let game = Game(host);
    if let Some((at, said)) = s.shield && s.fight.as_ref().is_none_or(|f| apart(f.at, at) > 0.5 && now.saturating_sub(said) > 500) {
        s.shield = None;
    }
    let Some(fight) = s.fight.clone() else { return };
    let part = fight.tag.health.unwrap_or(fight.most) / fight.most;
    let tier = s.quest.map_or(1, |q| q.tier);
    if fight.tag.boss == INFERNO && tier >= 3 && part < 1.0 / 3.0 && !s.pits {
        s.pits = true;
        alert(host, "slay_firepit", "FIRE PITS", &game.say("hql.slay.pits"), now);
    }
    if fight.tag.boss != VAMPIRE {
        return;
    }
    if fight.tag.steak && !s.steak {
        alert(host, "slay_steak", "STEAK STAKE", &game.say("hql.slay.steak"), now);
    }
    s.steak = fight.tag.steak;
    let life = ui().hud.life();
    let low = life.is_some_and(|l| f64::from(l) * 100.0 <= pick(host, settings::MELON_AT));
    if low && !s.melon {
        alert(host, "slay_melon", "HEALING MELON", &game.say("hql.slay.melon"), now);
    }
    s.melon = low;
}
/// What the hooks hide, all in one number.
fn hide(host: &dyn ClientHost, s: &Slay) {
    let mut all = 0;
    let mut put = |what: u32, yes: bool| all |= if yes { what } else { 0 };
    if let Some(quest) = s.quest {
        let n = quest.boss;
        put(1 << n, n != VAMPIRE && on(host, &key("names", n)));
        put(PUPS, n == SVEN && on(host, "slay_pups"));
        put(MUTE_TARA, n == TARANTULA && on(host, "slay_mute_tara"));
        put(MUTE_SVEN, n == SVEN && on(host, "slay_mute_sven"));
        put(MUTE_BLAZE, n == INFERNO && on(host, "slay_mute_blaze"));
    }
    if let Some(fight) = &s.fight {
        let n = fight.tag.boss;
        put(DAMAGE, on(host, &key("damage", n)));
        put(PUFFS, on(host, &key("puffs", n)));
        put(FADE, on(host, &key("fade", n)));
        put(FLAMES, n == INFERNO && on(host, "slay_fireballs"));
    }
    put(SPRINGS, slay::zoned(&s.zone) == Some(VAMPIRE) && on(host, "slay_spring"));
    put(LYING, on(host, "slay_loot"));
    HIDES.store(all, Relaxed);
}
/// Whether what comes now is the loot of a quest, and whose.
fn earns(s: &Slay, now: u64) -> Option<usize> {
    s.quest.map(|q| q.boss).or_else(|| slay::zoned(&s.zone).filter(|_| s.ended > 0 && now.saturating_sub(s.ended) < LOOT))
}
/// Counts what came into the inventory, no menu being open.
fn loot(host: &dyn ClientHost, s: &mut Slay, now: u64) {
    let Some(n) = earns(s, now).filter(|_| host.playing()) else {
        s.bag = None;
        return;
    };
    let mut bag = BTreeMap::<String, i64>::new();
    let all = host.local_inventory().unwrap_or_default();
    if all.iter().all(Option::is_none) {
        return;
    }
    for stack in all.iter().flatten() {
        let id = held_id(Some(stack));
        if DROPS[n].contains(&id.as_str()) {
            *bag.entry(id).or_default() += i64::from(stack.count());
        }
    }
    if let Some(old) = &s.bag {
        for (id, count) in &bag {
            let more = count - old.get(id).copied().unwrap_or(0);
            if more > 0 {
                earn(&mut s.hauls, n, id, more, now);
            }
        }
    }
    s.bag = Some(bag);
}
fn earn(hauls: &mut Hauls, n: usize, id: &str, count: i64, now: u64) {
    if let Some(item) = DATA.find(id) {
        hauls.add(KINDS[n], &crate::haul::bare(DATA.item(item).name), count, now);
    }
}

type Say<'a> = &'a dyn Fn(&str) -> String;
fn quest_lines(host: &dyn ClientHost, s: &Slay, n: usize, gain: f64, now: u64, say: Say<'_>) -> Vec<String> {
    let mut out = Vec::new();
    let title = s.quest.map_or(BOSSES[n].names[0].to_owned(), |q| q.title());
    out.push(format!("§6§l{title}"));
    if let Some(Quest { stage: Stage::Grind([have, need]), .. }) = s.quest {
        let left = s.kills.left().filter(|_| on(host, "slay_kills")).map_or(String::new(), |n| format!(" §7- §b{n} §7{}", say("hql.slay.mobs")));
        out.push(format!("§e{:.0}%{left}", have / need * 100.0));
    }
    let kept = &s.book.all[n];
    if let Some(level) = kept.level {
        let left = slay::bosses(kept.next, gain).map_or(String::new(), |n| format!(" §7(§b{} §7boss)", data::long(f64::from(n))));
        let next = if kept.next > 0.0 { format!("§7: §b{} XP{left}", data::long(kept.next)) } else { "§7: §aMAX".to_owned() };
        out.push(format!("§e{} {level}{next}", say("hql.slay.level")));
    }
    if on(host, "slay_times") {
        if let Some(started) = s.started.filter(|_| s.quest.is_some()) {
            out.push(format!("§e{}§7: §f{}", say("hql.slay.now"), slay::lasts(now.saturating_sub(started) / 1000 * 1000)));
        }
        if let Some(mean) = s.book.mean() {
            out.push(format!("§e{}§7: §f{}", say("hql.slay.mean"), slay::lasts(mean)));
        }
    }
    out
}
/// The seconds left until `until`, in tenths.
fn left(until: u64, now: u64) -> String {
    format!("{:.1}s", until.saturating_sub(now) as f64 / 1000.0).replace('.', ",")
}
fn fight_lines(host: &dyn ClientHost, s: &Slay, now: u64, say: Say<'_>) -> Vec<String> {
    let mut out = Vec::new();
    if now < s.cocoon {
        out.push(format!("§d§l{}§7: §f{}", say("hql.slay.cocoon"), left(s.cocoon, now)));
    }
    let Some(fight) = &s.fight else { return out };
    let (n, tag) = (fight.tag.boss, &fight.tag);
    let tier = s.quest.map_or(1, |q| q.tier);
    let laser = s.laser.filter(|_| on(host, "slay_laser"));
    if let Some(health) = tag.health && (on(host, &key("health", n)) || laser.is_some()) {
        out.push(format!("§c§l{}", tag.name));
        out.push(slay::bar(health, fight.most));
    }
    if on(host, &key("dps", n)) {
        out.extend(s.pace.line());
    }
    if let Some(hits) = tag.hits {
        out.push(format!("§d{}§7: §f{hits}", say("hql.slay.hits")));
    }
    let phased = |now: u32, all: u32| format!("§e{}§7: §f{now}/{all}", say("hql.slay.phase"));
    match n {
        TARANTULA if on(host, "slay_shield") => {
            if tier == 5 {
                out.push(phased(if tag.name == "Conjoined Brood" { 2 } else { 1 }, 2));
            }
            if s.shield.is_some() {
                out.push(format!("§c§l{}", say("hql.slay.shield")));
            }
        }
        SVEN => {
            if let Some(count) = s.frenzy {
                out.push(format!("§cBloodfrenzy§7: §f{count}"));
            }
        }
        VOIDGLOOM => {
            if on(host, "slay_phase_void") && let Some(health) = tag.health {
                let all = if tier == 4 { 6 } else { 3 };
                out.push(phased(slay::phase(health, fight.most, all), all));
            }
            if let Some(since) = laser {
                out.push(format!("§bLaser§7: §f{}", left(since + LASER, now)));
            }
            if on(host, "slay_beacon") && s.glyphed {
                let state = match s.glyph {
                    Some((_, until)) => left(until, now),
                    None => say(if s.hand { "hql.slay.glyph.hand" } else { "hql.slay.glyph.fly" }),
                };
                out.push(format!("§e§lYang Glyph§7: §c{state}"));
            }
        }
        INFERNO => {
            if on(host, "slay_phase_blaze") && let Some(health) = tag.health {
                out.push(phased(slay::phase(health, fight.most, 3), 3));
            }
            if on(host, "slay_pillar") {
                out.extend(s.pillars.iter().map(|(_, [seconds, hits])| format!("§6Fire Pillar§7: §c{seconds}s §7- §f{hits} {}", say("hql.slay.strikes"))));
            }
        }
        VAMPIRE => {
            if on(host, "slay_steak") && let Some(health) = tag.health {
                let more = health - fight.most * 0.2;
                out.push(if tag.steak || more <= 0.0 { format!("§c§lSteak Stake !") } else { format!("§cSteak Stake§7: §f{}❤", data::long(more)) });
            }
            if let Some((since, safe)) = s.mania.filter(|_| on(host, "slay_mania")) {
                let place = if safe { format!("§a✔ {}", say("hql.slay.mania.good")) } else { format!("§c✖ {}", say("hql.slay.mania.bad")) };
                out.push(format!("§5Mania§7: §f{} {place}", slay::lasts(now.saturating_sub(since))));
            }
        }
        _ => {}
    }
    if on(host, "slay_shuriken") {
        out.push(format!("§7Shuriken {}", if tag.shuriken { "§a✔" } else { "§c✖" }));
        if n == VOIDGLOOM {
            let count: i64 = host.local_inventory().unwrap_or_default().iter().flatten().filter(|i| held_id(Some(i)) == "TWILIGHT_ARROW_POISON").map(|i| i64::from(i.count())).sum();
            out.push(format!("§7Twilight Arrow Poison {}", if count > 0 { format!("§a{count}") } else { "§c✖".into() }));
        }
    }
    out
}
/// The daggers of the hotbar, the one to strike with first said.
fn dagger_lines(host: &dyn ClientHost, s: &Slay, say: Say<'_>) -> Vec<String> {
    let game = Game(host);
    let wanted = s.fight.as_ref().and_then(|f| f.entity).and_then(|e| s.tuned.iter().find(|t| t.0 == e)).or_else(|| s.tuned.first()).map(|t| t.1);
    let held = held_id(host.local_held_stack(Hand::Main).as_ref());
    let mut out = Vec::new();
    for (n, stack) in host.local_inventory().unwrap_or_default().iter().take(9).enumerate() {
        let Some(stack) = stack else { continue };
        let id = held_id(Some(stack));
        let Some(pair) = slay::dagger(&id) else { continue };
        let lines = game.lines(stack);
        let now = lines.iter().map(|l| data::plain(l).to_uppercase()).find(|l| l.contains("ATTUNED")).and_then(|l| slay::tune(&l)).unwrap_or(pair[0]);
        let what = match wanted {
            Some(w) if w == now && id == held => format!(" §a§l✔"),
            Some(w) if w == now => format!(" §e§l➜ {}", say("hql.slay.take")),
            Some(w) if pair.contains(&w) => format!(" §e§l➜ {}", say("hql.slay.swap")),
            _ => String::new(),
        };
        out.push(format!("§7{} §f{} §7- §{}{}{what}", n + 1, crate::haul::bare(lines.first().map_or("", String::as_str)), ['8', 'f', 'e', 'b'][now], TUNES[now].0));
    }
    out
}

/// Hears a message of the chat; what is to become of it.
pub fn hear(host: &dyn ClientHost, line: &str, moved: &[(String, f64)]) -> Fate {
    if !lockable(host) {
        return Fate::Stays;
    }
    let (now, game) = (host.millis(), Game(host));
    let plain = data::plain(line);
    let clean = plain.trim();
    let mut s = slay();
    let s = &mut *s;
    if let Some(n) = earns(s, now) {
        for (id, count) in moved.iter().filter(|m| m.1 > 0.0 && DROPS[n].contains(&m.0.as_str())) {
            earn(&mut s.hauls, n, id, *count as i64, now);
        }
    }
    if clean.contains("Re-Heated Gummy Polar Bear") && (clean.contains("ate") || clean.contains("BUFF")) {
        s.bear = hud::unix() + BEAR;
        game.keep(&s.bears, &s.bear.to_string());
    }
    if clean == "You need to kill the Broodfather's hatchlings before it can be damaged again!" {
        s.shield = s.fight.as_ref().map(|f| (f.at, now));
    }
    if on(host, "slay_strikes") && (clean.starts_with("Strike using the ") && clean.contains("attunement on your dagger") || clean.contains("reduced by Hellion Shield")) {
        return Fate::Goes;
    }
    let Some(said) = slay::said(clean) else { return Fate::Stays };
    let quest = s.quest;
    let which = quest.map(|q| q.boss).or_else(|| slay::zoned(&s.zone));
    match said {
        Said::Started => {
            (s.started, s.fought, s.soon) = (Some(now), None, false);
            s.kills = Kills::default();
            // The scoreboard comes after: the next look pays for it.
            let quest = Quest::read(&board::latest().rows).or(quest);
            if let Some(q) = quest {
                s.hauls.add(KINDS[q.boss], "Coins", -q.cost(), now);
                if s.book.all[q.boss].goal.as_deref() == Some("") {
                    alert(host, "slay_goal", "RNG Meter", &game.say("hql.slay.nogoal"), now);
                }
            }
        }
        Said::Slain | Said::Complete => {
            // Both may come for one boss.
            if s.ended > 0 && now.saturating_sub(s.ended) < 3000 {
                return Fate::Stays;
            }
            s.ended = now.max(1);
            let whole = s.started.take().map(|at| now.saturating_sub(at));
            if let Some(q) = quest {
                s.hauls.add(KINDS[q.boss], RUNS, 1, now);
                if let Some(whole) = whole {
                    s.book.took(whole);
                }
                if let Some(fought) = s.fought.take() {
                    let took = now.saturating_sub(fought);
                    let new = s.book.killed(&q, took);
                    if on(host, "slay_times") {
                        let best = s.book.all[q.boss].best.get(&q.tier).copied().unwrap_or(took);
                        let record = if new { format!("§d§l{}", game.say("hql.slay.record")) } else { format!("§7({} §f{}§7)", game.say("hql.slay.best"), slay::lasts(best)) };
                        let rest = whole.map_or(String::new(), |w| format!(" §8| §7{} §f{} §8| §7{} §f{}", game.say("hql.slay.came"), slay::lasts(w.saturating_sub(took)), game.say("hql.slay.whole"), slay::lasts(w)));
                        tell(&format!("§e{} §7{} §b{} {record}{rest}", q.title(), game.say("hql.slay.killed"), slay::lasts(took)));
                    }
                }
            }
            if on(host, "slay_call") {
                s.calls = now + 2500;
            }
        }
        Said::Failed => {
            (s.started, s.fought) = (None, None);
            if on(host, "slay_call") {
                s.calls = now + 500;
            }
        }
        Said::Cocooned => {
            s.cocoon = now + COCOON;
            if which.is_some_and(|n| on(host, &key("cocoon", n))) {
                alert(host, "slay_cocoon", &game.say("hql.slay.cocoon"), &game.say("hql.slay.cocoon.line"), now);
            }
        }
        Said::Level(n, level, next) => {
            let kept = s.book.change(n);
            (kept.level, kept.next) = (Some(level), next);
        }
        Said::Meter(stored) => {
            if let Some(n) = which {
                s.book.change(n).meter = stored;
            }
            if on(host, "slay_meterchat") {
                return Fate::Goes;
            }
        }
        Said::Goal(mob, goal) => {
            if let Some(n) = mob.or(which) {
                let kept = s.book.change(n);
                if kept.goal.as_ref() != Some(&goal) {
                    (kept.goal, kept.needs) = (Some(goal), 0.0);
                }
            }
        }
        Said::Mini => {
            s.spoke = now.max(1);
            if which.is_some_and(|n| n != VAMPIRE && on(host, &key("minichat", n))) {
                return Fate::Goes;
            }
        }
        Said::Drop(name, rare) => {
            let Some(n) = earns(s, now) else { return Fate::Stays };
            // A book has no name of its own in the inventory.
            let (what, _) = crate::essence::level(&name);
            if DATA.named(&name).is_none() && what != name {
                s.hauls.add(KINDS[n], &format!("Enchanted Book ({name})"), 1, now);
            }
            if rare {
                alert(host, "slay_drop", &name, "RNGesus !", now);
            }
            if s.book.all[n].goal.as_deref().is_some_and(|g| g == name) {
                let kept = s.book.change(n);
                (kept.goal, kept.meter, kept.needs) = (Some(String::new()), 0.0, 0.0);
                alert(host, "slay_goal", "RNG Meter", &game.say("hql.slay.nogoal"), now);
            }
        }
    }
    Fate::Stays
}

/// What the entity numbered `id` glows in.
pub fn glows(id: u32) -> Option<u32> {
    if !HERE.load(Relaxed) {
        return None;
    }
    GLOW.try_lock().ok()?.get(&id).copied()
}
/// Whether a mob or a player gives way to the boss fought. The game can't draw them half through.
pub fn fades(id: u32, kind: &str) -> bool {
    hides(FADE) && !kind.ends_with("armor_stand") && KEEP.try_lock().is_ok_and(|keep| !keep.contains(&id))
}
/// Whether a name over a mob is left out.
pub fn mutters(text: &str) -> bool {
    let all = HIDES.load(Relaxed);
    if all & (DAMAGE | PUPS | 0xFF) == 0 {
        return false;
    }
    all & PUPS != 0 && text.contains("Sven Pup") || all & DAMAGE != 0 && slay::damage(text) || all & 0xFF != 0 && slay::dull(text).is_some_and(|n| all & 1 << n != 0)
}
/// Whether a particle there is left out.
pub fn clears(at: Point) -> bool {
    let all = HIDES.load(Relaxed);
    if all & (PUFFS | FLAMES) == 0 {
        return false;
    }
    let most = if all & FLAMES != 0 { 7.0 } else { 3.0 };
    SPOT.try_lock().ok().and_then(|s| *s).is_some_and(|spot| apart(spot, at) < most)
}
/// Whether an entity that is no mob is left out: the fireballs of the Inferno Demonlord.
pub fn burns(kind: &str) -> bool {
    hides(FLAMES) && kind.ends_with("fireball")
}
/// Whether a sound is left out.
pub fn mutes(sound: &str, pitch: f32) -> bool {
    let all = HIDES.load(Relaxed);
    if all & (MUTE_TARA | MUTE_SVEN | MUTE_BLAZE | SPRINGS) == 0 {
        return false;
    }
    let has = |names: &[&str]| names.iter().any(|n| sound.contains(n));
    // The Wolf Repellent's two.
    let repels = has(&["item.trident.riptide_1"]) && (pitch - 1.793_65).abs() < 0.001 || has(&["entity.generic.extinguish_fire"]) && (pitch - 1.587_302).abs() < 0.001;
    if all & MUTE_TARA != 0 && has(&["entity.spider."]) || all & MUTE_SVEN != 0 && (has(&["entity.wolf"]) || repels) || all & MUTE_BLAZE != 0 && has(&["entity.blaze.", "block.fire.", "item.firecharge.", "block.lava.", "entity.ghast.shoot", "entity.lightning_bolt."]) {
        return true;
    }
    // The Killer Springs play theirs many times at once.
    if all & SPRINGS != 0 && has(&["entity.wither.spawn"]) {
        static START: LazyLock<crate::clock::Instant> = LazyLock::new(crate::clock::Instant::now);
        let now = START.elapsed().as_millis() as u64 + 1000;
        return now.saturating_sub(SPRUNG.swap(now, Relaxed)) < 50;
    }
    false
}
/// Reads the body of a `set_equipment` packet.
pub fn dresses(host: &dyn ClientHost, body: &[u8]) {
    if !HERE.load(Relaxed) {
        return;
    }
    let mut rest = body;
    let Some(id) = diana::varint(&mut rest) else { return };
    let head = pictured(rest).or_else(|| {
        let mut beacon = BEACONS.load(Relaxed);
        if beacon < 0 {
            let name = |n: &str| Identifier::parse(n).ok();
            beacon = name("minecraft:item").zip(name("minecraft:beacon")).and_then(|(list, name)| host.registry_protocol_id(&list, &name))?;
            BEACONS.store(beacon, Relaxed);
        }
        // Its slot, how many, which item: a glyph wears nothing else.
        diana::take::<1>(&mut rest)?;
        (diana::varint(&mut rest)? == 1 && diana::varint(&mut rest)? == beacon).then_some(Head::Glyph)
    });
    if let Some(head) = head {
        let mut all = lock(&HEADS);
        if all.len() < MOST {
            all.insert(u32::from_ne_bytes(id.to_ne_bytes()), head);
        }
    }
}
/// Reads the body of a `set_entity_data` packet.
pub fn changes(body: &[u8]) {
    if !HERE.load(Relaxed) {
        return;
    }
    if let Some((id, holds)) = carries(body) && id == BODY.load(Relaxed) && FIGHTS.load(Relaxed) == VOIDGLOOM as u32 + 1 {
        if let Ok(mut s) = SLAY.try_lock() {
            s.hand = holds;
        }
        return;
    }
    if hides(LYING) && let Some((id, item, n)) = lies(body) {
        let mut all = lock(&ITEMS);
        if all.len() >= MOST {
            all.clear();
        }
        all.insert(id, (item, n));
    }
}
/// The block at `at` changed: maybe a glyph that landed, or one that was broken.
pub fn changed(host: &dyn ClientHost, at: Block, old: mod_api::BlockState, new: mod_api::BlockState) {
    if FIGHTS.load(Relaxed) != VOIDGLOOM as u32 + 1 || old.block() == new.block() {
        return;
    }
    let beacon = |state| host.block_state_string(state).is_some_and(|b| crate::trees::block(&b).ends_with("beacon"));
    let Ok(mut s) = SLAY.try_lock() else { return };
    if beacon(new) && s.fight.as_ref().is_some_and(|f| far(at, f.at) < 25.0) {
        s.glyph = Some((at, host.millis() + GLYPH));
        s.hand = false;
    } else if s.glyph.is_some_and(|g| g.0 == at) {
        s.glyph = None;
    }
}

type Shape = (Vec<WorldQuad>, Vec<WorldLine>);
/// Draws all of it in the world.
pub fn mark(host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
    let Ok(s) = SLAY.try_lock() else { return };
    if !HERE.load(Relaxed) {
        return;
    }
    let (camera, turn) = (event.view.camera, host.camera());
    let look = turn.map(|t| etherwarp::look([t.yaw, t.pitch]));
    let mut put = |(quads, lines): Shape| {
        let _ = event.draw.quads(&quads);
        let _ = event.draw.lines(&lines);
    };
    let mut lines = Vec::new();
    let mut line = |to: Point, rgb: u32| lines.extend(look.map(|look| tracer(camera, look, to, rgb)));
    let up = |entity: EntityRef, by: f64| entity.position(host).map(|[x, y, z]| [x, y + by, z]);
    if let Some(fight) = &s.fight {
        let n = fight.tag.boss;
        let wants = n == TARANTULA && on(host, "slay_line_tara") || n == VOIDGLOOM && on(host, "slay_line_void");
        if wants && let Some(at) = fight.entity.and_then(|e| up(e, 1.2)) {
            line(at, BOSSES[n].rgb);
        }
    }
    if let Some(quest) = s.quest && on(host, &key("miniline", quest.boss)) {
        s.minis.iter().filter(|m| m.2).filter_map(|m| up(m.0, 1.0)).for_each(|at| line(at, 0xFF_AA00));
    }
    if let Some(at) = s.soul.and_then(|e| up(e, 0.6)) {
        line(at, 0xFF_FF55);
    }
    for (entity, head) in &s.heads {
        let Some(at) = up(*entity, 1.7) else { continue };
        let rgb = match head {
            Head::Nukekubi => 0xFF_5555,
            Head::Ichor => 0xFF_55FF,
            Head::Spring => 0x55_FFFF,
            Head::Glyph => 0xFF_FF55,
        };
        if matches!(head, Head::Nukekubi | Head::Glyph) {
            line(at, rgb);
        }
        put((Vec::new(), edges(at.map(|n| n - 0.35), at.map(|n| n + 0.35), rgb, WorldDepth::Tested)));
    }
    if let Some((at, _)) = s.glyph.filter(|_| on(host, "slay_beacon")) {
        line(middle(at), 0xFF_5555);
        put(etherwarp::marked(at, CUBE, 0xFF_5555, 0x70, WorldDepth::Tested));
    }
    if on(host, "slay_eggs") {
        for (at, _) in &s.eggs {
            lines.extend(edges([at[0] - 0.5, at[1] - 0.2, at[2] - 0.5], [at[0] + 0.5, at[1] + 1.0, at[2] + 0.5], 0xFF_AA00, WorldDepth::Tested));
        }
    }
    if on(host, "slay_pillar") {
        for (at, _) in &s.pillars {
            lines.extend(edges([at[0] - 0.6, at[1] - 3.0, at[2] - 0.6], [at[0] + 0.6, at[1], at[2] + 0.6], 0xFF_5555, WorldDepth::Tested));
        }
    }
    for at in &s.effigies {
        put(etherwarp::marked(*at, CUBE, 0xFF_5555, 0x40, WorldDepth::Tested));
    }
    put((Vec::new(), lines));
}
/// Writes the names over the marks.
pub fn names(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let (Ok(s), Some(camera)) = (SLAY.try_lock(), host.camera()) else { return };
    if !HERE.load(Relaxed) || !lockable(host) {
        return;
    }
    let (eye, screen): (Point, _) = (std::array::from_fn(|n| camera.position[n]), draw.size());
    let now = host.millis();
    let mut write = |label: &str, at: Point| {
        if let Some([x, y]) = host.project(at).map(|at| paint::on_screen(at, screen)) {
            let wide = draw.text_width(&data::plain(label));
            let mut p = paint::Painter { draw: &mut *draw, mouse: [-1.0; 2], zones: &mut Vec::<(paint::Rect, crate::ui::Action)>::new(), plain: false };
            p.rich(label, (x - wide / 2.0).floor(), y.floor() - 4.0, wide + 20.0);
        }
    };
    if on(host, "slay_eggs") {
        s.eggs.iter().for_each(|(at, left)| write(&format!("§6{left}"), [at[0], at[1] + 1.4, at[2]]));
    }
    s.ground.iter().for_each(|(at, name)| write(name, [at[0], at[1] + 0.7, at[2]]));
    if let Some((at, until)) = s.glyph.filter(|_| on(host, "slay_beacon")) {
        let [x, y, z] = middle(at);
        write(&format!("§c§lYang Glyph §f{}", left(until, now)), [x, y + 1.0, z]);
    }
    for (entity, head) in &s.heads {
        let label = match head {
            Head::Nukekubi => "§c§lNukekubi",
            Head::Ichor => "§d§lBlood Ichor",
            Head::Spring => "§b§lKiller Spring",
            Head::Glyph => "§e§lYang Glyph",
        };
        if let Some([x, y, z]) = entity.position(host) {
            write(label, [x, y + 2.4, z]);
        }
    }
    for at in &s.effigies {
        let [x, y, z] = middle(*at);
        write(&format!("§cEffigy §7{:.0}m", far(*at, eye)), [x, y + 1.2, z]);
    }
}

/// What was read of the open menu, and when.
#[derive(Default)]
struct Menu {
    looked: u64,
    refused: Vec<usize>,
    waits: Vec<usize>,
}
static MENU: LazyLock<Mutex<Menu>> = LazyLock::new(Mutex::default);
/// Marks the slots of Maddox's menus, and learns what they say of the RNG Meter.
pub fn slots(host: &dyn ClientHost, draw: &mut dyn DrawContext, title: &str, rect: [f32; 4]) {
    let (maddox, rewards, meter) = (title == "Slayer", title.contains("LVL Rewards"), title.contains("RNG Meter"));
    let mut m = MENU.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(menu) = host.screen_menu().filter(|_| maddox || rewards || meter) else {
        if m.looked > 0 {
            *m = Menu::default();
        }
        return;
    };
    let (now, game) = (host.millis(), Game(host));
    if now.saturating_sub(m.looked) >= 250 {
        m.looked = now.max(1);
        let items: Vec<Option<Vec<String>>> = (0..54).map_while(|n| menu.slot(host, n)).map(|i| i.map(|i| game.lines(&i))).collect();
        let these = |wanted: &dyn Fn(&Vec<String>) -> bool| items.iter().enumerate().filter(|(_, l)| l.as_ref().is_some_and(wanted)).map(|(n, _)| n).collect::<Vec<_>>();
        m.waits = if (maddox || rewards) && on(host, "slay_rewards") { these(&|l| slay::waits(l)) } else { Vec::new() };
        m.refused = Vec::new();
        if let Ok(mut s) = SLAY.try_lock() {
            if maddox && on(host, "slay_block") {
                let zone = slay::zoned(&s.zone);
                let other = |l: &Vec<String>| {
                    let name = l.first().map(|n| data::plain(n)).unwrap_or_default();
                    let which = BOSSES.iter().position(|b| b.names.iter().any(|n| name.contains(n)));
                    zone.is_some() && which.is_some() && which != zone
                };
                m.refused = these(&|l| slay::refused(l) || other(l));
            }
            if meter && let Some((n, goal, numbers)) = slay::meter(title, &items) {
                let old = &s.book.all[n];
                let same = old.goal.as_ref() == Some(&goal) && numbers.is_none_or(|[have, need]| old.meter == have && old.needs == need);
                if !same {
                    let kept = s.book.change(n);
                    kept.goal = Some(goal);
                    if let Some([have, need]) = numbers {
                        (kept.meter, kept.needs) = (have, need);
                    }
                }
            }
        }
    }
    let place = |n: usize| host.screen_slot(n).map(|[x, y]| [rect[0] + x, rect[1] + y]);
    draw_slots(draw, &Slots::Done(m.waits.clone()), &place, rect, "");
    for [x, y] in m.refused.iter().filter_map(|n| place(*n)) {
        draw.fill([x, y, 16.0, 16.0], 0xA0AA_0000);
    }
}
/// Whether a click on slot `n` is kept from Maddox's menu: that boss isn't for here.
pub fn blocks(n: usize) -> bool {
    MENU.try_lock().is_ok_and(|m| m.looked > 0 && m.refused.contains(&n))
}
