//! The server's half: eating fills the nutrients, burning food empties them, and once a second every
//! player's effects, icons and announcements follow.
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use mod_api::{Holder, Host, HurtSource, Identifier, LivingRef, PayloadCodec, PlayerRef, ServerHost, Text};

use crate::balance::{self, Hunger, KETOSIS_SECONDS, Stomach, activity};
use crate::effects::{self, Extra};
use crate::nutrient::{ALL, COUNT, NOTHING, Status};
use crate::state::{NOTES, NUTRITION, Nutrition};
use crate::table::Table;
use crate::{ID, catalog, lock, settings, text};

const SECOND: u64 = 20;
/// How long a swing or a blow counts, in ticks.
const RECENT: u64 = 100;
const COLD_BELOW: f32 = 0.15;
const HOT_FROM: f32 = 1.2;
const HEALS_FROM: i32 = 18;
/// A whole day on target.
const SUSTAINED_TICKS: i32 = 24_000;

/// What every food is worth, for the clients: only the server knows its data packs.
#[derive(Clone, Debug, PayloadCodec)]
pub struct Foods {
    pub foods: Vec<FoodRow>,
}

#[derive(Clone, Debug, PayloadCodec)]
pub struct FoodRow {
    pub item: String,
    pub values: Vec<i32>,
    pub source: i32,
    pub from: Vec<String>,
}

/// The server's settings that a player sees the outcome of.
#[derive(Clone, Debug, PayloadCodec)]
pub struct Rules {
    pub fractions: Vec<f32>,
    pub extras: Vec<Extra>,
    pub variety: bool,
    pub window: i32,
    pub penalty_percent: i32,
    pub floor_percent: i32,
}

/// What is known of a player only while they play.
#[derive(Default)]
struct Live {
    stomach: Stomach,
    entity: u32,
    swung: Option<u64>,
    fought: Option<u64>,
    /// The share of a hit their diet takes off.
    resists: f32,
    /// The tables and the settings they were last sent.
    told: Option<(i32, i32, i32)>,
}

#[derive(Default)]
struct Server {
    table: Table,
    generation: i32,
    extras_read: i32,
    /// Kinds of damage no diet softens, and the table they were read with.
    hard_damage: HashSet<String>,
    hard_read: i32,
    ticks: u64,
    live: HashMap<u128, Live>,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);

/// Never call the game from in here: it may call back.
fn with<R>(ask: impl FnOnce(&mut Server) -> R) -> R {
    ask(lock(&SERVER).get_or_insert_default())
}

/// The table, for the commands.
pub fn table<R>(ask: impl FnOnce(&mut Table) -> R) -> R {
    with(|server| ask(&mut server.table))
}

pub fn extras_changed() {
    with(|server| server.extras_read += 1);
}

/// The recipes, tags and files are new: work every food out again.
pub fn rebuild(host: &dyn Host) {
    let start = std::time::Instant::now();
    let mut table = catalog::build(host);
    let foods: Vec<usize> = table.foods().collect();
    let empty = foods.iter().filter(|food| table.worth(**food).values == NOTHING).count();
    println!(
        "{ID}: worked out {} foods in {} ms, {} from data files, {empty} with no nutrients",
        foods.len(),
        start.elapsed().as_millis(),
        table.explicit_len(),
    );
    with(|server| {
        server.table = table;
        server.generation += 1;
    });
}

fn food_rows(table: &mut Table) -> Foods {
    let foods: Vec<usize> = table.foods().collect();
    let row = |food| {
        let worth = table.worth(food);
        (worth.values != NOTHING).then(|| FoodRow {
            item: table.item(food).id.clone(),
            values: worth.values.to_vec(),
            source: worth.source as i32,
            from: worth.from.iter().map(|from| table.item(*from).id.clone()).collect(),
        })
    };
    Foods { foods: foods.into_iter().filter_map(row).collect() }
}

fn rules() -> Rules {
    let variety = settings::variety();
    Rules {
        fractions: effects::fractions().to_vec(),
        extras: effects::extras(),
        variety: variety.enabled,
        window: variety.window,
        penalty_percent: variety.penalty_percent,
        floor_percent: variety.floor_percent,
    }
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef) {
    let uuid = player.uuid();
    let settings = settings::revision();
    let (foods, told) = with(|server| {
        let now = (server.generation, server.extras_read, settings);
        let before = server.live.entry(uuid).or_default().told;
        if before == Some(now) {
            return (None, true);
        }
        let new = before.is_none_or(|before| before.0 != now.0);
        (new.then(|| food_rows(&mut server.table)), false)
    });
    let Some(keys) = crate::keys().filter(|_| !told) else {
        return;
    };
    let sent = foods.is_none_or(|foods| said(keys.foods.send(host, player, &foods)));
    if said(keys.rules.send(host, player, &rules())) && sent {
        with(|server| {
            let now = (server.generation, server.extras_read, settings);
            server.live.entry(uuid).or_default().told = Some(now);
        });
    }
}

fn said<T, E: std::fmt::Debug>(sent: Result<T, E>) -> bool {
    if let Err(why) = &sent {
        eprintln!("{ID}: a player could not be told what foods are worth: {why:?}");
    }
    sent.is_ok()
}

pub fn joined(player: u128) {
    with(|server| server.live.insert(player, Live::default()));
}

pub fn left(player: u128) {
    with(|server| server.live.remove(&player));
}

pub fn swung(player: u128) {
    with(|server| {
        let now = server.ticks;
        server.live.entry(player).or_default().swung = Some(now);
    });
}

/// A blow counts as fighting for whoever gave it and whoever took it.
pub fn hit(hurt: i32, source: &HurtSource<'_>) {
    if source.causing < 0 || source.causing == hurt {
        return;
    }
    with(|server| {
        let now = server.ticks;
        let sides = [hurt, source.causing].map(|id| id as u32);
        for live in server.live.values_mut().filter(|live| sides.contains(&live.entity)) {
            live.fought = Some(now);
        }
    });
}

/// What no diet softens: starving, the void and `/kill`, and what other mods and packs add.
const NOT_RESISTED: [&str; 2] = ["minecraft:bypasses_effects", "minecraft:bypasses_resistance"];

fn hard_damage(host: &dyn Host) -> HashSet<String> {
    let tags = host.tags();
    let keys = NOT_RESISTED.iter().filter_map(|tag| tags.key(&Identifier::parse(tag).ok()?));
    let keys: Vec<_> = keys.collect();
    let kinds = host.registry_entries("minecraft:damage_type").unwrap_or_default();
    let kinds = kinds.iter().map(ToString::to_string);
    kinds.filter(|kind| keys.iter().any(|tag| tags.damage_type_in_tag(kind, *tag) == Some(true))).collect()
}

/// The share of a hit that goes through.
pub fn let_through(hurt: i32, kind: &str) -> f32 {
    with(|server| {
        if server.hard_damage.contains(kind) {
            return 1.0;
        }
        let hit = server.live.values().find(|live| live.entity == hurt as u32);
        1.0 - hit.map_or(0.0, |live| live.resists)
    })
}

thread_local! {
    static OWN: Cell<bool> = const { Cell::new(false) };
}

/// Milk and `/effect clear` leave the two icons alone: the cure is food.
pub fn may_remove() -> bool {
    OWN.get()
}

pub fn removing_own<R>(remove: impl FnOnce() -> R) -> R {
    OWN.set(true);
    let done = remove();
    OWN.set(false);
    done
}

fn load(host: &mut dyn ServerHost, uuid: u128) -> Option<Nutrition> {
    NUTRITION.get(host.attachments(), Holder::Player(uuid)).map_err(complain).ok()
}

fn save(host: &mut dyn ServerHost, uuid: u128, nutrition: Nutrition) {
    let _ = NUTRITION.set(host.attachments(), Holder::Player(uuid), nutrition).map_err(complain);
}

fn complain(why: mod_api::AttachmentError) {
    eprintln!("{ID}: a player's nutrition could not be read or written: {why:?}");
}

/// Change a player's nutrition, for the commands.
pub fn change(host: &mut dyn ServerHost, player: PlayerRef, change: impl FnOnce(&mut Nutrition)) -> Option<Nutrition> {
    let mut nutrition = load(host, player.uuid())?;
    let before = nutrition.clone();
    change(&mut nutrition);
    if nutrition != before {
        save(host, player.uuid(), nutrition.clone());
    }
    Some(nutrition)
}

fn plays(host: &dyn Host, player: PlayerRef) -> bool {
    player.is_creative(host) == Some(false) && player.is_spectator(host) == Some(false)
}

fn award(host: &mut dyn ServerHost, player: PlayerRef, name: &str) {
    if let Ok(id) = Identifier::parse(&format!("{ID}:{name}")) {
        player.award_advancement(host, &id, Some("granted"));
    }
}

pub fn eaten(host: &mut dyn ServerHost, player: PlayerRef, item: &str) {
    if !plays(host, player) {
        return;
    }
    let (values, soup) = table(|table| {
        let Some(index) = table.index(item) else {
            return (NOTHING, false);
        };
        let soup = table.item(index).tags.iter().any(|tag| tag == "c:foods/soup");
        (table.worth(index).values, soup)
    });
    if values == NOTHING {
        return;
    }
    let variety = settings::variety();
    let after = change(host, player, |nutrition| {
        let multiplier = variety.multiplier(&nutrition.meals, item);
        nutrition.change(crate::nutrient::scaled(values, multiplier).map(|value| value as f32));
        nutrition.remember(item);
    });
    let factor = balance::satiety(&values, after.is_some_and(|after| after.ketosis));
    let factor = balance::satiety_at(factor, settings::SATIETY.get());
    with(|server| server.live.entry(player.uuid()).or_default().stomach.eat(factor));
    if soup && values.iter().all(|value| *value > 0) {
        award(host, player, "complete_meal");
    }
}

pub fn respawned(host: &mut dyn ServerHost, player: u128) {
    if let Some(mut nutrition) = load(host, player) {
        nutrition.die();
        save(host, player, nutrition);
    }
    if let Ok(mut notes) = NOTES.get(host.attachments(), Holder::Player(player)) {
        notes.food_points = 0.0;
        let _ = NOTES.set(host.attachments(), Holder::Player(player), notes).map_err(complain);
    }
    with(|server| server.live.entry(player).or_default().stomach = Stomach::default());
}

pub fn tick(host: &mut dyn ServerHost) {
    let (ticks, generation, read) = with(|server| {
        server.ticks += 1;
        (server.ticks, server.generation, server.hard_read)
    });
    // Damage tags are only bound once the data has loaded.
    if generation != read {
        let hard = hard_damage(host);
        with(|server| (server.hard_damage, server.hard_read) = (hard, generation));
    }
    for player in host.players().server_players() {
        digest(host, player);
        if ticks.is_multiple_of(SECOND) {
            second(host, player, ticks);
        }
    }
}

fn digest(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(food) = player.food(host) else {
        return;
    };
    let now = Hunger { level: food.level, saturation: food.saturation, exhaustion: food.exhaustion };
    let drain = settings::DRAIN.get();
    let next = with(|server| server.live.entry(player.uuid()).or_default().stomach.tick(now, drain));
    let Some(next) = next else {
        return;
    };
    if next.saturation != now.saturation {
        player.set_saturation(host, next.saturation);
    }
    if next.exhaustion != now.exhaustion {
        player.set_exhaustion(host, next.exhaustion);
    }
}

fn second(host: &mut dyn ServerHost, player: PlayerRef, ticks: u64) {
    tell(host, player);
    let uuid = player.uuid();
    let entity = player.entity().id();
    with(|server| server.live.entry(uuid).or_default().entity = entity);
    if !plays(host, player) {
        return;
    }
    let (Some(food), Some(mut nutrition)) = (player.food(host), load(host, uuid)) else {
        return;
    };
    let before = nutrition.clone();
    let mut notes = match NOTES.get(host.attachments(), Holder::Player(uuid)) {
        Ok(notes) => notes,
        Err(why) => return complain(why),
    };
    let noted = notes.clone();
    let burned = notes.burned(food.level as f32 + food.saturation);

    notes.ketosis_seconds =
        balance::ketosis(notes.ketosis_seconds, &nutrition.levels, settings::KETOSIS.on());
    nutrition.ketosis = notes.ketosis_seconds >= KETOSIS_SECONDS;
    let announce = settings::ANNOUNCE.on();
    if nutrition.ketosis != before.ketosis && announce {
        let which = if nutrition.ketosis { "enter" } else { "exit" };
        say(host, player, text::say(&format!("status.dynamicnutrition.ketosis.{which}")));
    }

    if burned > 0.0 {
        let mut doing = doing(host, player, food.level, ticks);
        if nutrition.ketosis {
            doing |= activity::KETOSIS;
        }
        let loss = balance::decay(&nutrition.levels, burned, doing, settings::ACTIVITY.get());
        nutrition.change(loss.map(|loss| -loss));
    }

    let status = nutrition.overall();
    notes.sustained_ticks =
        if status == Status::OnTarget { notes.sustained_ticks + SECOND as i32 } else { 0 };
    match status {
        Status::Malnourished => {
            award(host, player, "deficient");
            notes.was_malnourished = true;
        }
        Status::OnTarget => {
            award(host, player, "balanced");
            if std::mem::take(&mut notes.was_malnourished) {
                award(host, player, "recovered");
            }
            if notes.sustained_ticks >= SUSTAINED_TICKS {
                award(host, player, "sustained");
            }
        }
        Status::Safe => {}
    }

    affect(host, player, &mut nutrition);
    if status != nutrition.status {
        nutrition.status = status;
        if announce {
            say(host, player, announcement(&nutrition));
        }
    }
    if nutrition != before {
        save(host, uuid, nutrition);
    }
    if notes != noted {
        let _ = NOTES.set(host.attachments(), Holder::Player(uuid), notes).map_err(complain);
    }
}

/// Hold the effects these levels ask for, and run a second of them.
fn affect(host: &mut dyn ServerHost, player: PlayerRef, nutrition: &mut Nutrition) {
    let living = LivingRef::new(player.entity());
    nutrition.held = if settings::EFFECTS.on() { effects::hold(nutrition) } else { [None; COUNT] };
    let mut exhaustion = 0.0;
    effects::run(host, living, &nutrition.held, &mut exhaustion);
    if exhaustion > 0.0 {
        player.add_exhaustion(host, exhaustion);
    }
    let fractions = effects::fractions();
    let runs = |good: bool| {
        (0..COUNT).any(|n| nutrition.held[n] == Some(good) && fractions[effects::of(n, good)] > 0.0)
    };
    effects::present(host, living, true, runs(true));
    effects::present(host, living, false, runs(false));
    let resists = nutrition.held[effects::RESISTANCE / 2] == Some(true);
    let resists = if resists { effects::RESISTED * fractions[effects::RESISTANCE] } else { 0.0 };
    with(|server| server.live.entry(player.uuid()).or_default().resists = resists);
}

fn announcement(nutrition: &Nutrition) -> Text {
    let key = format!("status.dynamicnutrition.{}", nutrition.status.name());
    let low: Vec<usize> = nutrition.deficient().collect();
    if nutrition.status != Status::Malnourished || low.is_empty() {
        return text::say(&key);
    }
    let names = low.iter().enumerate().fold(Text::literal(""), |names, (index, n)| {
        let names = if index > 0 { names.append(Text::literal(", ")) } else { names };
        names.append(text::coloured(text::say(&ALL[*n].label()), ALL[*n].text_color))
    });
    Text::translate(format!("{key}.detail"), vec![names])
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, line: Text) {
    if let Err(why) = player.action_bar(host, line) {
        eprintln!("{ID}: the action bar refused a line: {why:?}");
    }
}

fn doing(host: &dyn Host, player: PlayerRef, food: i32, ticks: u64) -> u8 {
    let (swung, fought) = with(|server| {
        let live = server.live.entry(player.uuid()).or_default();
        let recent = |at: Option<u64>| at.is_some_and(|at| ticks - at < RECENT);
        (recent(live.swung), recent(live.fought))
    });
    let entity = player.entity();
    let living = LivingRef::new(entity);
    let mut doing = match (fought, swung) {
        (true, _) => activity::FIGHTING,
        (_, true) => activity::LABOUR,
        _ => 0,
    };
    if entity.is_in_water(host) == Some(true) {
        doing |= activity::SWIMMING;
    } else if entity.is_sprinting(host) == Some(true) {
        doing |= activity::RUNNING;
    }
    if let (Some(health), Some(most)) = (living.health(host), living.max_health(host))
        && health > 0.0
        && health < most
        && food >= HEALS_FROM
    {
        doing |= activity::HEALING;
    }
    doing | climate(host, player).unwrap_or(0)
}

/// Freezing, or outdoors in a cold or hot biome. Under a roof the weather does not matter, but the
/// Nether has no sky to shelter from.
fn climate(host: &dyn Host, player: PlayerRef) -> Option<u8> {
    let entity = player.entity();
    if entity.ticks_frozen(host)? > 0 {
        return Some(activity::COLD);
    }
    let level = player.level(host)?;
    let at = entity.block_position(host)?;
    if level.dimension_type(host)?.has_skylight && !level.can_see_sky(host, at)? {
        return Some(0);
    }
    let biome = level.biome_at(host, at)?;
    let temperature = level.biome_properties(host, &biome)?.temperature;
    Some(match temperature {
        t if t < COLD_BELOW => activity::COLD,
        t if t >= HOT_FROM => activity::HOT,
        _ => 0,
    })
}
