// Workstation Showcase: items placed in vanilla crafting tables, anvils and
// enchanting tables stay inside the block, come back when the screen is opened
// again, are shown on top of the block in the world, and drop when the block is
// gone.
//
// Injected as `crate::game::lan_stations::workshow` (built from src/server.rs).
// The client-side render reading is also here; a mixin helper at the
// `block_item_display_geometry` call path calls `render_geometry`.
use super::*;
use horizon_core::nbt::{Compound, Tag};
use mod_api::{AttachmentCodec, AttachmentError, AttachmentType, Holder};

pub(crate) const KIND_CRAFTING: i32 = 0;
pub(crate) const KIND_ANVIL: i32 = 1;
pub(crate) const KIND_ENCHANTING: i32 = 2;

/// The input stacks a workstation holds while its screen is closed, in menu
/// slot order: crafting 0..9 (3x3 row-major), anvil 0..2 (left, right),
/// enchanting 0..2 (item, lapis).
#[derive(Clone, Debug, Default)]
pub(crate) struct Entry {
    pub kind: i32,
    // The dimension the block is in (chunk holders carry no dimension on the
    // client, where synced values of all dimensions share one map). Empty for
    // entries written by an early prototype before this field existed: such
    // an entry belongs to whichever dimension holds it (see `in_dim`), and is
    // filled in with the current dimension on the next natural rewrite.
    pub dim: String,
    pub items: Vec<Option<ItemStack>>,
    // The derived result (crafting result slot / anvil result slot) as it was
    // when the screen closed: displayed on the block while it is closed, never
    // restored into the menu (the game recomputes it) and never dropped.
    pub result: Option<ItemStack>,
}

impl Entry {
    fn slots(kind: i32) -> usize {
        if kind == KIND_CRAFTING { 9 } else { 2 }
    }
}

/// The entries of one chunk, by block position. A chunk attachment so the
/// value is saved with its chunk, sent to every client that sees the chunk,
/// and synced again on every change (`sync: true`).
#[derive(Clone, Debug, Default)]
pub(crate) struct ChunkData(pub Vec<([i32; 3], Entry)>);

fn encode(t: &ChunkData) -> std::result::Result<Compound, AttachmentError> {
    let mut list = Vec::with_capacity(t.0.len());
    for (pos, entry) in &t.0 {
        let mut c = Compound::new();
        c.insert("pos".into(), Tag::IntArray(pos.to_vec()));
        c.insert("kind".into(), Tag::Int(entry.kind));
        // Keep a legacy entry's missing `dim` missing until it is stored again
        // (`store_entry` fills in the current dimension); an empty dimension is
        // equivalent to the absent field.
        if !entry.dim.is_empty() {
            c.insert("dim".into(), Tag::String(entry.dim.as_str().into()));
        }
        let mut items = Vec::new();
        for (slot, stack) in entry.items.iter().enumerate() {
            if let Some(stack) = stack {
                let mut it = Compound::new();
                it.insert("slot".into(), Tag::Int(slot as i32));
                it.insert("item".into(), horizon_client::save::item_to_nbt(stack));
                items.push(Tag::Compound(it));
            }
        }
        c.insert("items".into(), Tag::List(items));
        if let Some(result) = &entry.result {
            c.insert("result".into(), horizon_client::save::item_to_nbt(result));
        }
        list.push(Tag::Compound(c));
    }
    let mut c = Compound::new();
    c.insert("entries".into(), Tag::List(list));
    Ok(c)
}

fn decode(c: &Compound) -> std::result::Result<ChunkData, AttachmentError> {
    let mut out = Vec::new();
    if let Some(Tag::List(list)) = c.get(&"entries".into()) {
        for item in list {
            let Tag::Compound(e) = item else { continue };
            let (Some(Tag::IntArray(pos)), Some(Tag::Int(kind))) =
                (e.get(&"pos".into()), e.get(&"kind".into()))
            else {
                continue;
            };
            if pos.len() != 3 || !(KIND_CRAFTING..=KIND_ENCHANTING).contains(kind) {
                continue;
            }
            let dim = match e.get(&"dim".into()) {
                Some(Tag::String(s)) => s.to_string_lossy(),
                _ => String::new(),
            };
            let mut items: Vec<Option<ItemStack>> = vec![None; Entry::slots(*kind)];
            if let Some(Tag::List(list)) = e.get(&"items".into()) {
                for it in list {
                    let Tag::Compound(it) = it else { continue };
                    let (Some(Tag::Int(slot)), Some(tag)) =
                        (it.get(&"slot".into()), it.get(&"item".into()))
                    else {
                        continue;
                    };
                    if let Ok(slot) = usize::try_from(*slot)
                        && slot < items.len()
                    {
                        items[slot] = horizon_client::save::item_from_nbt(tag);
                    }
                }
            }
            let result = e
                .get(&"result".into())
                .and_then(horizon_client::save::item_from_nbt);
            out.push((
                [pos[0], pos[1], pos[2]],
                Entry {
                    kind: *kind,
                    dim,
                    items,
                    result,
                },
            ));
        }
    }
    Ok(ChunkData(out))
}

fn none() -> ChunkData {
    ChunkData::default()
}

/// Whether an entry's recorded dimension is the current one. Entries from the
/// early prototype have no `dim` (decoded as empty) and are treated as part of
/// the current dimension, so they render and behave like any other entry there;
/// entries that do carry a dimension stay in their own dimension.
fn in_dim(entry_dim: &str, current_dim: &str) -> bool {
    entry_dim.is_empty() || entry_dim == current_dim
}

static SHOWCASE: AttachmentType<ChunkData> = AttachmentType {
    namespace: "workstation_showcase",
    name: "showcase",
    default: none,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: false,
    sync: true,
};

fn holder(pos: [i32; 3]) -> Holder {
    Holder::Chunk([pos[0] >> 4, pos[2] >> 4])
}

fn block_name(game: &Game<'_>, pos: [i32; 3]) -> String {
    game.res
        .facts()
        .get(game.world.block(pos[0], pos[1], pos[2]))
        .name
        .to_string()
}

fn block_matches(name: &str, kind: i32) -> bool {
    match kind {
        KIND_CRAFTING => name == "minecraft:crafting_table",
        KIND_ANVIL => matches!(
            name,
            "minecraft:anvil" | "minecraft:chipped_anvil" | "minecraft:damaged_anvil"
        ),
        KIND_ENCHANTING => name == "minecraft:enchanting_table",
        _ => false,
    }
}

/// Store `entry` for `pos` (replacing an old one) in its chunk attachment.
fn store_entry(game: &mut Game<'_>, pos: [i32; 3], mut entry: Entry) {
    entry.dim = game.dim.id().to_string();
    let holder = holder(pos);
    let mut data = SHOWCASE
        .get_existing(game, holder)
        .ok()
        .flatten()
        .unwrap_or_default();
    data.0.retain(|(p, _)| *p != pos);
    data.0.push((pos, entry));
    let _ = SHOWCASE.set(game, holder, data);
}

/// Take the entry at `pos` when it is still `kind` and its block still matches
/// (an entry whose block is gone stays for `watch` to drop).
fn take_entry(game: &mut Game<'_>, pos: [i32; 3], kind: i32) -> Option<Entry> {
    let holder = holder(pos);
    if !block_matches(&block_name(game, pos), kind) {
        return None;
    }
    let mut data = SHOWCASE.get_existing(game, holder).ok().flatten()?;
    let index = data
        .0
        .iter()
        .position(|(p, e)| *p == pos && e.kind == kind)?;
    let (_, entry) = data.0.remove(index);
    if data.0.is_empty() {
        let _ = SHOWCASE.remove(game, holder);
    } else {
        let _ = SHOWCASE.set(game, holder, data);
    }
    Some(entry)
}

fn put_station(game: &mut Game<'_>, conn: u32, gs: GuestStation) {
    if let Some(p) = game
        .lan
        .as_mut()
        .and_then(|host| host.menus.get_mut(&conn))
    {
        *p.station = Some(gs);
    }
}

// ---------------------------------------------------------------------------
// Stations: enchanting table and anvil (`lan_station_closed` / `lan_send_station_as`).
// ---------------------------------------------------------------------------

/// Keep the enchanting table's item + lapis, or the anvil's two inputs, when
/// the station closes; they stay in the block instead of going back to the
/// player. `keep` runs at the start of `lan_station_closed`; clearing the menu
/// slots makes the original close hand nothing back.
pub(crate) fn keep_station(game: &mut Game<'_>, conn: u32, window: Option<i32>) {
    let taken = game
        .lan
        .as_mut()
        .and_then(|host| host.menus.get_mut(&conn))
        .and_then(|p| {
            p.station
                .take_if(|s| window.is_none_or(|w| w == s.window))
        });
    let Some(mut gs) = taken else {
        return;
    };
    let kind = match gs.kind {
        StationKind::Anvil => KIND_ANVIL,
        StationKind::Enchanting => KIND_ENCHANTING,
        _ => {
            put_station(game, conn, gs);
            return;
        }
    };
    let pos = gs.pos;
    let slots = Entry::slots(kind);
    let items: Vec<Option<ItemStack>> = (0..slots).map(|i| gs.menu.slot(i).cloned()).collect();
    // The anvil's result (slot 2) is derived, but kept for the tabletop
    // display while the screen is closed; the enchanting table has none.
    let result = if kind == KIND_ANVIL {
        gs.menu.slot(2).cloned()
    } else {
        None
    };
    if !items.iter().any(Option::is_some)
        || !block_matches(&block_name(game, pos), kind)
    {
        put_station(game, conn, gs);
        return;
    }
    let env = game.menu_env();
    for i in 0..slots {
        gs.menu.set_slot(&env, i, None);
    }
    put_station(game, conn, gs);
    store_entry(
        game,
        pos,
        Entry {
            kind,
            dim: String::new(),
            items,
            result,
        },
    );
}

/// Put the kept inputs back on the first send of a freshly opened station
/// (`state == 0` and no data slot sent yet): 7da7e25c opens a station through
/// `lan_open_station_at` -> `lan_send_station_as` (not `lan_send_station`).
/// The original send then carries the restored slots and re-computed data.
pub(crate) fn restore_station(game: &mut Game<'_>, conn: u32) {
    let Some((kind, pos)) = game
        .lan
        .as_ref()
        .and_then(|host| host.menus.get(&conn))
        .and_then(|p| p.station.as_ref())
        .filter(|s| {
            matches!(s.kind, StationKind::Anvil | StationKind::Enchanting)
                && s.state == 0
                && s.sent_data.is_empty()
        })
        .map(|s| {
            (
                match s.kind {
                    StationKind::Anvil => KIND_ANVIL,
                    _ => KIND_ENCHANTING,
                },
                s.pos,
            )
        })
    else {
        return;
    };
    let Some(entry) = take_entry(game, pos, kind) else {
        return;
    };
    let guest = game
        .lan
        .as_ref()
        .and_then(|host| host.hub.guests.iter().position(|g| g.conn == conn));
    let Some(gi) = guest else {
        store_entry(game, pos, entry);
        return;
    };
    let Some(mut gs) = game
        .lan
        .as_mut()
        .and_then(|host| host.menus.get_mut(&conn))
        .and_then(|p| p.station.take())
    else {
        store_entry(game, pos, entry);
        return;
    };
    let env = game.menu_env();
    for (i, stack) in entry.items.into_iter().enumerate() {
        gs.menu.set_slot(&env, i, stack);
    }
    if kind == KIND_ANVIL {
        // AnvilMenu.slotsChanged recomputed the result and cost; let the same
        // creation hooks the game asks after restoring inputs have their say.
        game.lan_station_created(gi, gs.kind, gs.pos, &mut gs.menu, true, false);
    } else {
        gs.menu.enchant_changed = false;
        game.lan_enchant_offers(gi, &mut gs);
    }
    put_station(game, conn, gs);
}

// ---------------------------------------------------------------------------
// Enchanting table: the re-roll button (menu button 4).
// ---------------------------------------------------------------------------

/// The menu button the re-roll sends (a vanilla client sends 0..=2).
pub(crate) const REROLL: i32 = 4;

/// The level and bar left after paying `points` (`Player.giveExperiencePoints`
/// with a negative amount, which can go down levels).
fn pay_points(level: i32, progress: f32, points: i32) -> (i32, f32) {
    let needed = horizon_client::entities::Experience::needed;
    let mut level = level;
    let mut have = (progress * needed(level) as f32).round() as i32 - points;
    while have < 0 && level > 0 {
        level -= 1;
        have += needed(level);
    }
    let have = have.max(0);
    (level, have as f32 / needed(level) as f32)
}

/// `PlayerExperienceHelper.getTotalExperience`: the points of the levels plus
/// the bar (`Player.getXpNeededForNextLevel` sum).
fn total_xp(level: i32, progress: f32) -> i32 {
    let levels = if level < 17 {
        level * level + 6 * level
    } else if level < 32 {
        (2.5 * (level * level) as f32 - 40.5 * level as f32 + 360.0) as i32
    } else {
        (4.5 * (level * level) as f32 - 162.5 * level as f32 + 2220.0) as i32
    };
    levels + (horizon_client::entities::Experience::needed(level) as f32 * progress) as i32
}

/// `clickMenuButton(4)`: with an item that has offers, and the lapis and points
/// (or creative), the player gets a new enchantment seed, pays, and the offers
/// are made again. True when `id` was the re-roll on this player's open
/// enchanting menu; any other menu's button 4 (a stonecutter recipe, a loom
/// pattern, a lectern's, a mod menu's) goes back to the game's dispatcher.
pub(crate) fn reroll(game: &mut Game<'_>, conn: u32, window: i32, id: i32) -> bool {
    if id != REROLL {
        return false;
    }
    let Some(host) = game.lan.as_mut() else {
        return false;
    };
    let Some(gi) = host.hub.guests.iter().position(|g| g.conn == conn) else {
        return false;
    };
    let Some(mut gs) = host
        .menus
        .get_mut(&conn)
        .and_then(|p| p.station.take_if(|s| s.window == window && s.kind == StationKind::Enchanting))
    else {
        return false;
    };
    let em = mod_workstation_showcase::easy_magic();
    if !em.reroll_enchantments {
        // The re-roll is disabled: consume the button on this enchanting menu
        // and resync, without changing the seed, lapis, levels or offers.
        if let Some(p) = game.lan.as_mut().and_then(|host| host.menus.get_mut(&conn)) {
            *p.station = Some(gs);
        }
        game.lan_send_station(conn);
        return true;
    }
    let g = &host.hub.guests[gi];
    let creative = g.creative();
    let spectator = g.spectator();
    let lapis = gs.menu.slot(1).map_or(0, |l| l.count);
    let usable = gs.menu.slot(0).is_some() && gs.menu.data[0..3].iter().any(|c| *c > 0);
    let afford = em.reroll_affordable(creative, lapis, total_xp(g.xp_level, g.xp_progress));
    if usable && afford && !spectator {
        let seed = game.world.random.next_int();
        if let Some(host) = game.lan.as_mut() {
            host.hub.guests.update(gi, |g| g.xp_seed = seed);
        }
        if !creative {
            if em.reroll_catalyst_cost > 0 {
                let env = game.menu_env();
                let left = gs.menu.slot(1).cloned().map(|mut l| {
                    l.count -= em.reroll_catalyst_cost;
                    l
                });
                gs.menu.set_slot(&env, 1, left.filter(|l| l.count > 0));
            }
            if em.reroll_experience_points_cost > 0 {
                game.as_guest(conn, |game| {
                    let (level, progress) = pay_points(
                        game.experience.level,
                        game.experience.progress,
                        em.reroll_experience_points_cost,
                    );
                    let old = game.experience.level;
                    game.experience.level = level;
                    game.experience.progress = progress;
                    game.experience.total =
                        (game.experience.total - em.reroll_experience_points_cost).max(0);
                    if level != old {
                        game.native_player_level_changed(old);
                    }
                });
            }
        }
        gs.menu.enchant_changed = false;
        game.lan_enchant_offers(gi, &mut gs);
    }
    if let Some(p) = game.lan.as_mut().and_then(|host| host.menus.get_mut(&conn)) {
        *p.station = Some(gs);
    }
    game.lan_send_station(conn);
    true
}

// ---------------------------------------------------------------------------
// Crafting table: keep the 3x3 grid on close, put it back on open.
// ---------------------------------------------------------------------------

pub(crate) fn keep_crafting(game: &mut Game<'_>, conn: u32, window: Option<i32>) {
    if window == Some(0) {
        return;
    }
    let taken = game.lan.as_mut().and_then(|host| {
        host.menus.get_mut(&conn).and_then(|p| {
            p.crafting
                .table
                .take_if(|(w, ..)| window.is_none_or(|window| *w == window))
        })
    });
    let Some((tw, state, mut menu, pos)) = taken else {
        return;
    };
    let grid: Vec<Option<ItemStack>> = (1..10).map(|s| menu.slot(s).cloned()).collect();
    let result = menu.slot(0).cloned();
    if !grid.iter().any(Option::is_some)
        || !block_matches(&block_name(game, pos), KIND_CRAFTING)
    {
        if let Some(p) = game
            .lan
            .as_mut()
            .and_then(|host| host.menus.get_mut(&conn))
        {
            *p.crafting.table = Some((tw, state, menu, pos));
        }
        return;
    }
    let env = game.menu_env();
    for s in 1..10 {
        menu.set_slot(&env, s, None);
    }
    if let Some(p) = game
        .lan
        .as_mut()
        .and_then(|host| host.menus.get_mut(&conn))
    {
        *p.crafting.table = Some((tw, state, menu, pos));
    }
    store_entry(
        game,
        pos,
        Entry {
            kind: KIND_CRAFTING,
            dim: String::new(),
            items: grid,
            result,
        },
    );
}

/// `lan_open_crafting` opens a real crafting table: pass the kept grid to
/// `lan_open_crafting_with` (the original result/recompute path follows),
/// and put it back if the menu did not open.
pub(crate) fn open_crafting(game: &mut Game<'_>, conn: u32, pos: [i32; 3]) {
    let kept = take_entry(game, pos, KIND_CRAFTING);
    let grid = kept
        .as_ref()
        .map(|e| e.items.clone())
        .unwrap_or_default();
    if game.lan_open_crafting_with(conn, pos, grid).is_none()
        && let Some(entry) = kept
    {
        store_entry(game, pos, entry);
    }
}

// ---------------------------------------------------------------------------
// Watch: a kept block that is no longer its block drops its contents.
// ---------------------------------------------------------------------------

/// Once a tick (from the guests' tick): for every loaded chunk that holds
/// showcase entries, a block that is gone, replaced or of another kind drops
/// its stacks at the block position and is removed from the attachment.
pub(crate) fn watch(game: &mut Game<'_>) {
    static LAST: std::sync::Mutex<Vec<(&'static str, i64)>> = std::sync::Mutex::new(Vec::new());
    let now = game.world.game_time;
    let dim = game.dim.id();
    {
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        match last.iter_mut().find(|(d, _)| *d == dim) {
            Some((_, t)) if *t == now => return,
            Some((_, t)) => *t = now,
            None => last.push((dim, now)),
        }
    }
    let chunks: Vec<(i32, i32)> = game.world.chunks.keys().copied().collect();
    for chunk in chunks {
        let Ok(Some(data)) = SHOWCASE.get_existing(game, Holder::Chunk([chunk.0, chunk.1])) else {
            continue;
        };
        if data.0.is_empty() {
            continue;
        }
        let mut keep = Vec::with_capacity(data.0.len());
        let mut gone = Vec::new();
        for (pos, entry) in data.0 {
            // An entry recorded for another dimension is left alone here: only
            // the current dimension's entries are checked against this
            // dimension's blocks and dropped.
            if !in_dim(&entry.dim, dim) || block_matches(&block_name(game, pos), entry.kind) {
                keep.push((pos, entry));
            } else {
                gone.push((pos, entry));
            }
        }
        if gone.is_empty() {
            continue;
        }
        if keep.is_empty() {
            let _ = SHOWCASE.remove(game, Holder::Chunk([chunk.0, chunk.1]));
        } else {
            let _ = SHOWCASE.set(
                game,
                Holder::Chunk([chunk.0, chunk.1]),
                ChunkData(keep),
            );
        }
        for (pos, entry) in gone {
            for stack in entry.items.into_iter().flatten() {
                game.pop_resource(pos, stack);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// World rendering of kept items, called from `block_item_display_geometry`.
// ---------------------------------------------------------------------------

/// One item's animated transform on the block: where its model origin sits
/// (`x`, `z`, and the "floor" height it would rest on), the extra scale over
/// the Ground context's own display transform, its spin and bob.
struct Placement {
    x: f64,
    z: f64,
    floor_y: f64,
    scale: f32,
    spin: f32,
    bob: f32,
}

/// A deterministic per-item phase in [0, 2π), the equivalent of the random
/// `bobOffs` a dropped item gets (`ItemEntity`), so the grid does not bob and
/// spin in lockstep.
fn item_phase(pos: [i32; 3], slot: usize, salt: i32) -> f32 {
    let mut h = (pos[0] as u32).wrapping_mul(0x9E37_79B1)
        ^ (pos[1] as u32).wrapping_mul(0x85EB_CA6B)
        ^ (pos[2] as u32).wrapping_mul(0xC2B2_AE35)
        ^ (slot as u32).wrapping_mul(0x27D4_EB2F)
        ^ (salt as u32).wrapping_mul(0x1656_67B1);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h as f32 / u32::MAX as f32) * std::f32::consts::TAU
}

/// Placement and dropped-item animation for one kept stack. `age` is world
/// time plus the partial tick; the motion follows the vanilla dropped item:
/// `bob = sin(age/10 + phase) * amp + amp`, `spin = age/20 + phase` radians
/// about Y (`item_draw.rs::item_entity_geometry`), with a smaller bob on the
/// tabletop and the enchanting table's two items orbiting the table centre.
fn placement(kind: i32, slot: usize, result: bool, pos: [i32; 3], age: f32) -> Placement {
    let x0 = f64::from(pos[0]) + 0.5;
    let z0 = f64::from(pos[2]) + 0.5;
    let y0 = f64::from(pos[1]);
    match kind {
        KIND_CRAFTING if result => {
            let phase = item_phase(pos, 9, 11);
            Placement {
                x: x0,
                z: z0,
                floor_y: y0 + 1.30,
                scale: 0.50,
                spin: age / 20.0 + phase,
                bob: (age / 10.0 + phase).sin() * 0.04 + 0.04,
            }
        }
        KIND_CRAFTING => {
            // 3x3 on the full-height table top (y 1.0), spacing 0.26: Ground
            // flat items are 0.5 * 0.40 = 0.20 wide, 3D block items 0.10.
            let col = (slot % 3) as f64 - 1.0;
            let row = (slot / 3) as f64 - 1.0;
            let phase = item_phase(pos, slot, 1);
            Placement {
                x: x0 + col * 0.26,
                z: z0 + row * 0.26,
                floor_y: y0 + 1.0,
                scale: 0.40,
                spin: age / 20.0 + phase,
                bob: (age / 10.0 + phase).sin() * 0.04 + 0.04,
            }
        }
        KIND_ANVIL if result => {
            let phase = item_phase(pos, 9, 13);
            Placement {
                x: x0,
                z: z0,
                floor_y: y0 + 1.30,
                scale: 0.52,
                spin: age / 20.0 + phase,
                bob: (age / 10.0 + phase).sin() * 0.04 + 0.04,
            }
        }
        KIND_ANVIL => {
            // Left / right on the anvil face (y 1.0), close enough to stay on
            // the top plate and clear of each other while they spin.
            let dx = if slot == 0 { -0.16 } else { 0.16 };
            let phase = item_phase(pos, slot, 2);
            Placement {
                x: x0 + dx,
                z: z0,
                floor_y: y0 + 1.0,
                scale: 0.48,
                spin: age / 20.0 + phase,
                bob: (age / 10.0 + phase).sin() * 0.04 + 0.04,
            }
        }
        _ => {
            // Enchanting table: the item and the lapis float above the open
            // book (top ~0.75, book up to ~1.25) on opposite sides of a circle
            // around the table centre and orbit it, self-spinning as they go.
            let base = if slot == 0 {
                0.0
            } else {
                std::f32::consts::PI
            };
            let orbit = age * 0.035 + base;
            let radius = 0.40;
            Placement {
                x: x0 + radius * f64::from(orbit.cos()),
                z: z0 + radius * f64::from(orbit.sin()),
                floor_y: y0 + 1.14,
                scale: 0.56,
                spin: age / 20.0 + base,
                bob: (age / 10.0 + base).sin() * 0.05 + 0.05,
            }
        }
    }
}

/// Draw the items of every loaded chunk's showcase attachment with the world
/// item pipeline (`resolve_item` + `submit_item_world`, as the item display
/// path in `block_item_display_geometry`), animated like dropped items.
pub(crate) fn render_geometry(
    game: &mut Game<'_>,
    camera: glam::DVec3,
    partial: f64,
    out: &mut Vec<horizon_client::mesher::Vertex>,
) {
    let cam_cx = camera.x.floor() as i32 >> 4;
    let cam_cz = camera.z.floor() as i32 >> 4;
    let chunks: Vec<(i32, i32)> = game.world.chunks.keys().copied().collect();
    let mut entries: Vec<([i32; 3], Entry)> = Vec::new();
    for (cx, cz) in chunks {
        // Only chunks that can be seen (64 blocks, 4 chunks) reach the
        // attachment store; the rest are skipped before any lookup.
        if (cx - cam_cx).abs() > 4 || (cz - cam_cz).abs() > 4 {
            continue;
        }
        if let Ok(Some(data)) = SHOWCASE.get_existing(game, Holder::Chunk([cx, cz])) {
            entries.extend(data.0);
        }
    }
    let dim = game.dim.id();
    entries.retain(|(_, e)| in_dim(&e.dim, dim));
    if entries.is_empty() {
        return;
    }
    // World time + partial tick drives every item's bob and spin, as a dropped
    // item's age does; wrapped so the float keeps its precision on long days.
    let age = (game.world.game_time % 72_000) as f32 + partial as f32;
    // One run of item geometry, as the display entities and dropped items mark
    // theirs; the text display pass that follows resets to "" too.
    game.mark_entity(out.len(), "minecraft:item_display");
    for (pos, entry) in entries {
        let center = glam::DVec3::new(
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 1.5,
            f64::from(pos[2]) + 0.5,
        );
        if (center - camera).length_squared() > 64.0 * 64.0 {
            continue;
        }
        for (slot, stack) in entry.items.iter().enumerate() {
            if let Some(stack) = stack {
                draw_kept_item(game, camera, out, pos, entry.kind, slot, false, stack, age);
            }
        }
        if let Some(result) = &entry.result {
            draw_kept_item(game, camera, out, pos, entry.kind, 9, true, result, age);
        }
    }
    // Close the run so the text-display pass starts from the default kind.
    game.mark_entity(out.len(), "");
}

/// Draw one kept stack. The Ground context carries the vanilla dropped-item
/// display transform; the item's bounding box puts its lowest point 0.0625
/// above the surface plus the bob, like an item resting on the ground, and the
/// spin turns it about Y (`R_y(spin)`), never toward the camera.
fn draw_kept_item(
    game: &mut Game<'_>,
    camera: glam::DVec3,
    out: &mut Vec<horizon_client::mesher::Vertex>,
    pos: [i32; 3],
    kind: i32,
    slot: usize,
    result: bool,
    stack: &ItemStack,
    age: f32,
) {
    let place = placement(kind, slot, result, pos, age);
    let seed = pos[0].wrapping_mul(31)
        ^ pos[2].wrapping_mul(17)
        ^ (slot as i32).wrapping_mul(7)
        ^ if result { 0x51 } else { 0 };
    let state = game.resolve_item(
        stack,
        horizon_assets::item_model::DisplayContext::Ground,
        None,
        seed,
    );
    if state.is_empty() {
        return;
    }
    // `min_offset_y = -lo.y + 0.0625` of the dropped item, scaled with the
    // model; the bob is in world blocks.
    let (lo, _hi) = state.bounding_box();
    let bottom = place.floor_y + 0.0625 + f64::from(place.bob);
    let at_y = bottom - f64::from(place.scale) * f64::from(lo.y);
    let pose = glam::Mat4::from_translation(glam::Vec3::new(
        (place.x - camera.x) as f32,
        (at_y - camera.y) as f32,
        (place.z - camera.z) as f32,
    )) * glam::Mat4::from_rotation_y(place.spin)
        * glam::Mat4::from_scale(glam::Vec3::splat(place.scale));
    let light = horizon_client::block_entity_render::vertex_light(
        game.world.light(pos[0], pos[1] + 1, pos[2]),
    );
    let start = out.len();
    game.mark_material(
        start,
        &stack.item,
        horizon_client::gfx::native_entity::EntityKind::Item,
    );
    game.submit_item_world(&state, pose, light, out);
    game.lit_item(start..out.len(), game.posed_vertices());
}
