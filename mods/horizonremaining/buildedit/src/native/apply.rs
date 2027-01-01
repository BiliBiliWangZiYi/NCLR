// For Horizon (a module of `game::block_edits`): edits written into the server's world, a section
// at a time, with nothing round them told (no updates, as the game's own bulk edit). What was
// there before comes back as the edit that undoes it.

use super::{Game, Tracked, prepare_block_entities, replace_block_entities};
use horizon_client::containers::BlockEntity;
use horizon_client::mod_chunk_tickets::TransientTicket;
use horizon_client::streaming::Streaming;
use horizon_core::nbt::{self, Tag};
use horizon_gameplay::dim::Dim;
use horizon_world::registry::BlockStateId;
use mod_buildedit::tuning::{FINISH_MS, WRITE_MS_PER_TICK};
use mod_buildedit::world::biomes::Biomes;
use mod_buildedit::world::clip::{Clip, Entity};
use mod_buildedit::world::edit::{BiomeEdit, Builder, Cells, Edit, EntityEdit, SectionEdit, Tile};
use mod_buildedit::world::nbt::Compound;
use mod_buildedit::world::history::{Act, Answer, Job, Kind, Stats, answer, hold, next, world};
use mod_buildedit::world::journal::{self, Journal, Ready};
use mod_buildedit::world::mask::{Mask, Selection};
use mod_buildedit::world::{P, S, block_at, section_of};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// An edit part of the way through.
struct Work {
    edit: Edit,
    kind: Kind,
    dimension: String,
    at: usize,
    tiles: HashMap<S, Vec<usize>>,
    inverse: Edit,
    stats: Stats,
    /// The next of the edit's biomes, sorted by column.
    biome: usize,
    /// Block entities the inverse has already.
    saved: std::collections::HashSet<P>,
    /// What could not be written: its chunk can't be loaded.
    left: Edit,
    /// A large edit's, to finish it or take it back should the game end in the middle.
    journal: Option<Journal>,
}
impl Work {
    fn new(edit: Edit, kind: Kind, dimension: String, journal: Option<Journal>) -> Box<Self> {
        let mut tiles: HashMap<S, Vec<usize>> = HashMap::new();
        for (i, t) in edit.tiles.iter().enumerate() {
            tiles.entry(section_of(t.pos)).or_default().push(i);
        }
        let empty = Edit { name: edit.name.clone(), ..Default::default() };
        Box::new(Self { edit, kind, dimension, at: 0, tiles, inverse: empty.clone(), stats: Stats::default(), biome: 0, saved: Default::default(), left: empty, journal })
    }
    /// Before the tick ends: until then the game writes none of it into the world's files.
    fn note(&mut self) {
        if let Some(j) = &mut self.journal
            && let Err(e) = j.note(&self.inverse)
        {
            // Half a journal would take back half of it.
            log::warn!("[buildedit] no journal of this edit any more: {e}");
            journal::forget(&j.path);
            self.journal = None;
        }
    }
}
enum Doing {
    /// Its journal is being begun; nothing is written before.
    Begun(Ready, Kind, String),
    Work(Box<Work>),
    Probe(Vec<S>, String),
    Copy(Selection, P, [bool; 3], String),
    Fix(Selection, String),
    Act(Selection, Act, String),
}
/// Chunks the edit loaded, held until their light is done: the ticket, and ticks still to go.
static HELD: Mutex<Vec<(String, TransientTicket, u32)>> = Mutex::new(Vec::new());
/// Ticks of any level a job has waited for its own to tick.
static WAITED: AtomicU32 = AtomicU32::new(0);
/// Chunks held to wake a level nobody is in, and its ticks still to go: an edit there starts them anew.
static WOKEN: Mutex<Vec<((String, [i32; 2]), u32)>> = Mutex::new(Vec::new());
/// Columns lit anew, sent whole to the client once that is done: it does not get such light by itself.
static RELIT: Mutex<Vec<(String, Vec<(i32, i32)>)>> = Mutex::new(Vec::new());
static DOING: Mutex<(u64, Option<Doing>)> = Mutex::new((0, None));
/// Journals of edits that are written, until their level is saved.
static WRITTEN: Mutex<Vec<(Dim, std::path::PathBuf)>> = Mutex::new(Vec::new());

/// Each level of the server, before its tick.
pub(crate) fn tick(game: &mut Game<'_>) {
    if !game.is_logical_server() {
        return;
    }
    let mut doing = DOING.lock().unwrap_or_else(|e| e.into_inner());
    // The player may be on the way out while the server still ticks: an edit half written goes on.
    // One of an earlier server cannot be here: `stopping` has taken it.
    if doing.0 != world() && !matches!(doing.1, Some(Doing::Work(_))) {
        if let Some(Doing::Begun(ready, ..)) = std::mem::replace(&mut *doing, (world(), None)).1 {
            not_begun(ready);
        }
        // The levels that held it are gone with the world.
        *WOKEN.lock().unwrap_or_else(|e| e.into_inner()) = Vec::new();
        RELIT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    release(game);
    WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).retain(|(dim, path)| {
        let waits = game.levels.save_pending(*dim);
        if !waits {
            journal::forget(path);
        }
        waits
    });
    let dimension = game.dim.id().to_owned();
    let unlisted = unlisted(game);
    mod_buildedit::entities::serve(game, &dimension, &unlisted);
    let slot = &mut doing.1;
    if slot.is_none() {
        WAITED.store(0, Relaxed);
        *slot = next().map(|j| match j {
            // An animation's pictures come and go too fast, and leave nothing behind.
            Job::Edit { edit, kind: Kind::Play, dimension } => Doing::Work(Work::new(edit, Kind::Play, dimension, None)),
            Job::Edit { edit, kind, dimension } => match journal::begin(edit, &dimension) {
                Ok(ready) => Doing::Begun(ready, kind, dimension),
                Err(edit) => Doing::Work(Work::new(edit, kind, dimension, None)),
            },
            Job::Copy { at, origin, air, entities, biomes, dimension } => Doing::Copy(at, origin, [air, entities, biomes], dimension),
            Job::Fix { at, dimension } => Doing::Fix(at, dimension),
            Job::Act { at, act, dimension } => Doing::Act(at, act, dimension),
            Job::Probe { sections, dimension } => Doing::Probe(sections, dimension),
        });
    }
    if let Some(Doing::Begun(ready, kind, dimension)) = slot {
        match ready.try_recv() {
            Ok((edit, journal)) => *slot = Some(Doing::Work(Work::new(edit, *kind, std::mem::take(dimension), journal))),
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => {
                answer(Answer::Refused { why: "the edit was lost".into(), kind: Some(*kind) });
                *slot = None;
                return;
            }
        }
    }
    let done = match slot {
        Some(Doing::Work(w)) if w.dimension == game.dim.id() => {
            WAITED.store(0, Relaxed);
            work(game, w, WRITE_MS_PER_TICK)
        }
        Some(Doing::Probe(sections, dimension)) if *dimension == game.dim.id() => {
            // Only light near its own: columns the game half let go of keep theirs waiting for good.
            let near = |k: &(i32, i32)| sections.iter().any(|s| (s[0] - k.0).abs() <= 1 && (s[2] - k.1).abs() <= 1);
            let idle = !game.streaming.busy() && !game.world.dirty_light.iter().any(near);
            if idle {
                answer(probe(game, sections));
            }
            idle
        }
        Some(Doing::Copy(at, origin, [air, with, biomes], dimension)) if *dimension == game.dim.id() => {
            let mut clip = copy(game, at, *origin, *air, *biomes);
            if *with {
                clip.entities = entities_in(game, at, *origin);
            }
            answer(Answer::Copied(clip));
            true
        }
        Some(Doing::Fix(at, dimension)) if *dimension == game.dim.id() => {
            answer(fix(game, at));
            true
        }
        Some(Doing::Act(at, act, dimension)) if *dimension == game.dim.id() => {
            let began = Instant::now();
            let mut inverse = acted(game, at, *act);
            inverse.name = act.name().into();
            let stats = Stats { changed: inverse.blocks(), sections: inverse.sections.len(), ms: began.elapsed().as_secs_f32() * 1e3, ticks: 1, ..Default::default() };
            answer(Answer::Done { inverse, left: Edit::default(), kind: Kind::Do, stats });
            true
        }
        // Its level is not ticking (nobody is there): one of its chunks is held for a while.
        // More ticks than other levels have between two of its own.
        Some(Doing::Work(w)) if WAITED.load(Relaxed) == WAKE => {
            WAITED.store(WAKE + 1, Relaxed);
            let first = w.edit.sections.get(w.at).map(|s| s.at).or(w.edit.biomes.get(w.biome).map(|b| b.at));
            let first = first.or(w.edit.entities.first().map(|e| section_of(e.at().map(|v| v.floor() as i32))));
            if let Some(s) = first {
                let mut woken = WOKEN.lock().unwrap_or_else(|e| e.into_inner());
                let at = (w.dimension.clone(), [s[0], s[2]]);
                hold(at.clone(), true);
                woken.push((at, 100));
            }
            false
        }
        // It cannot be woken: what is not written yet goes back to the history.
        Some(Doing::Work(w)) if WAITED.fetch_add(1, Relaxed) > PATIENCE => {
            give_up(w);
            true
        }
        // The player has left the dimension these were asked in. Nobody waits longer for them, and
        // later edits must not either.
        Some(Doing::Copy(..) | Doing::Fix(..) | Doing::Act(..) | Doing::Probe(..)) if WAITED.fetch_add(1, Relaxed) > PATIENCE => {
            let act = matches!(slot, Some(Doing::Act(..)));
            if matches!(slot, Some(Doing::Copy(..))) {
                mod_buildedit::placement::not_copied();
            }
            answer(Answer::Refused { why: "that dimension stands still while nobody is in it".into(), kind: act.then_some(Kind::Do) });
            true
        }
        _ => false,
    };
    if done && let Some(Doing::Work(w)) = slot.take() {
        if !w.left.is_empty() {
            log::warn!("[buildedit] {} blocks could not be written: their chunks can't be loaded", w.left.blocks());
        }
        if let Some(j) = w.journal {
            // On disk whole, or not at all: until then the journal stays.
            let dim = Dim::from_id(&w.dimension);
            game.levels.request_save(dim);
            WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).push((dim, j.path));
        }
        if doing.0 == world() {
            answer(Answer::Done { inverse: w.inverse, left: w.left, kind: w.kind, stats: w.stats });
        }
    }
}

/// The world was left before anything was written.
fn not_begun(ready: Ready) {
    if let Ok((_, Some(j))) = ready.recv() {
        journal::forget(&j.path);
    }
}
/// The world closes, and is saved after this: an edit in the middle is finished or taken back,
/// whichever is shorter.
pub(crate) fn stopping(game: &mut Game<'_>) {
    let slot = DOING.lock().unwrap_or_else(|e| e.into_inner()).1.take();
    // Tickets go with their levels.
    HELD.lock().unwrap_or_else(|e| e.into_inner()).clear();
    WOKEN.lock().unwrap_or_else(|e| e.into_inner()).clear();
    RELIT.lock().unwrap_or_else(|e| e.into_inner()).clear();
    WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).drain(..).for_each(|w| journal::settled(w.1));
    let mut w = match slot {
        Some(Doing::Work(w)) => w,
        Some(Doing::Begun(ready, ..)) => return not_begun(ready),
        _ => return,
    };
    let all = w.edit.sections.len() + w.edit.biomes.len();
    let through = w.at + w.biome;
    if through > 0 {
        let back = game.dim;
        if let Err(e) = game.enter_level(Dim::from_id(&w.dimension)) {
            // The journal stays, and the player is asked next time.
            log::error!("[buildedit] an edit is half written, its level can't be opened: {e}");
            return;
        }
        let rest = w.stats.ms * (all - through) as f32 / through as f32;
        let finish = rest <= FINISH_MS.max(w.stats.ms);
        if !finish {
            w = Work::new(w.inverse, Kind::Undo, w.dimension, w.journal);
            // It is this journal's own way back.
            w.stats.ms = 0.0;
        }
        let journal = w.journal.take();
        let began = Instant::now();
        while !work(game, &mut w, f32::INFINITY) {}
        log::info!("[buildedit] the world closes: \"{}\" was {} in {:?}", w.edit.name, if finish { "finished" } else { "taken back" }, began.elapsed());
        if let Err(e) = game.enter_level(back) {
            log::error!("[buildedit] {e}");
        }
        w.journal = journal;
    }
    if let Some(j) = w.journal {
        journal::settled(j.path);
    }
}

/// Ticks of any level before one that does not tick is woken, and before it is given up.
const WAKE: u32 = 8;
const PATIENCE: u32 = 300;
/// The part not written yet stays in the history.
fn give_up(w: &mut Work) {
    let mut edit = std::mem::take(&mut w.edit);
    w.left.sections.extend(edit.sections.drain(w.at..));
    w.left.biomes.extend(edit.biomes.drain(w.biome..));
    w.left.entities.append(&mut edit.entities);
    // Those of sections written before are used up, the rest is as it was.
    w.left.tiles.extend(std::mem::take(&mut w.tiles).into_values().flatten().map(|i| edit.tiles[i].clone()));
}
/// Lets the game itself work on the blocks; the edit that puts back what it changed in them.
fn acted(game: &mut Game<'_>, at: &Selection, act: Act) -> Edit {
    let before = copy(game, at, [0; 3], true, false);
    let mut cells: Vec<P> = before.edit.sections.iter().flat_map(|s| s.mask.iter().map(|i| block_at(s.at, i))).collect();
    // From below, so what stood on a block that dropped out goes in the same pass.
    cells.sort_unstable_by_key(|p| (p[1], p[0], p[2]));
    let dimension = game.dim.id().to_owned();
    let host: &mut dyn mod_api::ServerHost = game;
    let Some(level) = host.level(&dimension) else { return Edit::default() };
    let air = host.block_state_id("minecraft:air");
    for pos in cells {
        let Some(old) = level.block_state(host, pos) else { continue };
        let Some(new) = level.update_from_neighbour_shapes(host, pos) else { continue };
        if new != old {
            // As `Block.updateOrDestroy`: nothing left means it breaks and drops.
            if Some(new) == air {
                let _ = level.destroy_block(host, pos, true, None, false);
            } else {
                let _ = level.set_block(host, pos, new, mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS);
            }
        }
        if act == Act::Tick {
            level.block_tick(host, pos);
            level.block_random_tick(host, pos);
            level.fluid_tick(host, pos);
        }
    }
    let after = copy(game, at, [0; 3], true, false);
    before.edit.differing(&after.edit)
}

/// Entities the game's own search by place leaves out: markers and interaction entities.
fn unlisted(game: &Game<'_>) -> Vec<u32> {
    game.others.iter().filter(|e| e.id != 0 && e.display_bounds().is_none()).map(|e| e.id).collect()
}
/// Entities standing in the selected blocks, players aside, and what hangs on them.
fn entities_in(game: &mut Game<'_>, at: &Selection, origin: P) -> Vec<Entity> {
    let Some(b) = at.bounds() else { return Vec::new() };
    let dimension = game.dim.id().to_owned();
    let unlisted = unlisted(game);
    let host: &mut dyn mod_api::ServerHost = game;
    let Some(level) = host.level(&dimension) else { return Vec::new() };
    let mut out = Vec::new();
    let mut all = level.entities_in(host, b.min.map(f64::from), b.max.map(|v| f64::from(v) + 1.0)).unwrap_or_default();
    for n in unlisted {
        if let Some(e) = host.entity(n) && !all.contains(&e) {
            all.push(e);
        }
    }
    for e in all {
        // Riders come with what they ride.
        if e.vehicle(host).is_some() {
            continue;
        }
        let (Some(id), Some(pos)) = (e.kind(host).map(|k| k.id(host).to_string()), e.position(host)) else { continue };
        if id != "minecraft:player" && at.contains(pos.map(|v| v.floor() as i32)) && let Some(nbt) = entity(host, e, &id, pos) {
            out.push(Entity { at: std::array::from_fn(|i| pos[i] - f64::from(origin[i])), nbt });
        }
    }
    out
}
/// An entity's data as clips and edits keep it.
fn entity(host: &mut dyn mod_api::ServerHost, e: mod_api::EntityRef, id: &str, pos: [f64; 3]) -> Option<Vec<u8>> {
    let mut nbt = e.nbt(host)?;
    nbt.insert("id".into(), Tag::String(id.into()));
    let mut nbt = Compound::from_network(&nbt::write_network(&Tag::Compound(nbt), nbt::Limits::default()).ok()?)?;
    hang(&mut nbt, pos, -1.0);
    Some(nbt.network())
}
/// The block something hangs on counts from the entity's own in clips, from 0 in the world.
fn hang(nbt: &mut Compound, pos: [f64; 3], sign: f64) {
    if let Some(b) = nbt.numbers("block_pos").filter(|b| b.len() == 3) {
        nbt.put("block_pos", mod_buildedit::world::nbt::Tag::Ints((0..3).map(|i| (b[i] + sign * pos[i].floor()) as i32).collect()));
    }
}
/// The game remembers a removed entity's number until its next save. One that is back under it would
/// get another there, and the history could not find it again: undo would double it.
fn forget_dead(game: &mut Game<'_>, uuid: Option<u128>) {
    let host: &mut dyn mod_api::ServerHost = game;
    let Some(u) = uuid.filter(|u| host.entity_by_uuid(mod_api::EntityUuid(*u)).is_none()) else { return };
    let u: [i32; 4] = std::array::from_fn(|i| (u >> (96 - 32 * i)) as i32);
    game.persist.uuids.retain(|_, known| *known != u);
}
/// Entities that go and come with the edit, each in its loaded chunk.
fn change_entities(game: &mut Game<'_>, w: &mut Work) {
    let dimension = game.dim.id().to_owned();
    for e in std::mem::take(&mut w.edit.entities) {
        let at = e.at();
        if loaded(game, (at[0].floor() as i32 >> 4, at[2].floor() as i32 >> 4)).is_none() {
            w.left.entities.push(e);
            continue;
        }
        let inverse = match &e {
            EntityEdit::Remove { uuid, .. } => (game as &mut dyn mod_api::ServerHost).entity_by_uuid(mod_api::EntityUuid(*uuid)).and_then(|r| {
                let host: &mut dyn mod_api::ServerHost = game;
                let (id, pos) = (r.kind(host)?.id(host).to_string(), r.position(host)?);
                let nbt = entity(host, r, &id, pos)?;
                r.discard(host);
                Some(EntityEdit::Add { at: pos, nbt })
            }),
            EntityEdit::Add { nbt, .. } => Compound::from_network(nbt).and_then(|mut nbt| {
                hang(&mut nbt, at, 1.0);
                let id = nbt.text("id")?.to_owned();
                // Two entities cannot have one number.
                let known = nbt.numbers("UUID").filter(|u| u.len() == 4).map(|u| u.iter().fold(0u128, |all, v| all << 32 | u128::from(*v as i32 as u32)));
                if known.is_some_and(|u| (game as &mut dyn mod_api::ServerHost).entity_by_uuid(mod_api::EntityUuid(u)).is_some()) {
                    nbt.remove("UUID");
                }
                forget_dead(game, known);
                let host: &mut dyn mod_api::ServerHost = game;
                let Ok((Tag::Compound(data), _)) = nbt::read_network(&nbt.network(), nbt::Limits::default()) else { return None };
                let number = host.summon(&dimension, &id, at, data)?;
                let uuid = host.entity(number)?.uuid(host)?;
                Some(EntityEdit::Remove { at, uuid })
            }),
        };
        match inverse {
            Some(i) => {
                w.stats.entities += 1;
                w.inverse.entities.push(i);
            }
            None => log::warn!("[buildedit] an entity at {at:?} is gone or cannot be made"),
        }
    }
    // Undone in the other order.
    w.inverse.entities.reverse();
}

/// Light and block entities of the selected blocks put right, the blocks untouched.
fn fix(game: &mut Game<'_>, at: &Selection) -> Answer {
    game.ensure_stateful_entity_table();
    let (mut tiles, mut columns) = (0, std::collections::HashSet::new());
    let mut states = Box::new([0u32; 4096]);
    for (s, mask) in at.sections() {
        let Some(chunk) = loaded(game, (s[0], s[2])) else { continue };
        let Some(n) = chunk.section_index(s[1] * 16) else { continue };
        columns.insert((s[0], s[2]));
        chunk.sections[n].unpack(&mut states);
        let facts = game.res.facts();
        let wrong: Vec<Tracked> = mask
            .iter()
            .filter_map(|i| {
                let (p, f) = (block_at(s, i), facts.get(BlockStateId(states[i])));
                let pos = (p[0], p[1], p[2]);
                let there = game.world.block_entities.get(&pos);
                let right = if f.block_entity { there.is_some_and(|e| e.fits(&f.name)) } else { there.is_none_or(|e| e.fits(&f.name)) };
                (!right).then_some((pos, states[i], states[i]))
            })
            .collect();
        tiles += wrong.len();
        entities(game, &wrong);
    }
    game.world.revision = game.world.revision.wrapping_add(1);
    for &(x, z) in &columns {
        game.world.mark_dirty((x, z));
        for dz in -1..=1 {
            for dx in -1..=1 {
                game.world.dirty_light.insert((x + dx, z + dz));
            }
        }
    }
    let count = columns.len();
    RELIT.lock().unwrap_or_else(|e| e.into_inner()).push((game.dim.id().to_owned(), columns.into_iter().collect()));
    Answer::Fixed { columns: count, tiles }
}

fn copy(game: &mut Game<'_>, at: &Selection, origin: P, air: bool, biomes: bool) -> Clip {
    let size = at.bounds().map_or([0; 3], |b| std::array::from_fn(|i| b.max[i] - origin[i] + 1));
    let mut cells = biomes.then(|| Biomes::new(origin, size)).flatten();
    let (mut out, mut tiles) = (Builder::default(), Vec::new());
    let mut states = Box::new([0u32; 4096]);
    for (s, mask) in at.sections() {
        // Loaded if it is not: a cut must not lose what it could not see.
        let Some(chunk) = loaded(game, (s[0], s[2])) else { continue };
        let Some(n) = chunk.section_index(s[1] * 16) else { continue };
        chunk.sections[n].unpack(&mut states);
        if let Some(b) = &mut cells {
            (0..64).for_each(|i| b.set_cell(s, i, origin, cell_biome(&chunk, s, i)));
        }
        drop(chunk);
        for i in mask.iter().filter(|&i| air || states[i] != 0) {
            let p = block_at(s, i);
            let from: P = std::array::from_fn(|k| p[k] - origin[k]);
            out.set(from, states[i]);
            if let Some(nbt) = save(game, (p[0], p[1], p[2])) {
                tiles.push(Tile { pos: from, nbt });
            }
        }
    }
    let mut edit = out.finish("Paste");
    edit.tiles = tiles;
    Clip { edit, size, entities: Vec::new(), biomes: cells }
}

/// Writes chunks until `most` milliseconds are used up; true at the end.
fn work(game: &mut Game<'_>, w: &mut Work, most: f32) -> bool {
    let began = Instant::now();
    let spent = |b: Instant| b.elapsed().as_secs_f32() * 1e3;
    while w.at < w.edit.sections.len() {
        let key = (w.edit.sections[w.at].at[0], w.edit.sections[w.at].at[2]);
        let end = w.edit.sections[w.at..].iter().position(|s| (s.at[0], s.at[2]) != key).map_or(w.edit.sections.len(), |n| w.at + n);
        column(game, w, key, w.at..end);
        w.at = end;
        if spent(began) > most {
            break;
        }
    }
    while w.at == w.edit.sections.len() && w.biome < w.edit.biomes.len() && spent(began) <= most {
        biomes(game, w);
    }
    let over = w.at == w.edit.sections.len() && w.biome == w.edit.biomes.len();
    if over {
        // Block entities whose blocks stay: their sections hold no blocks of the edit.
        let left: Vec<usize> = std::mem::take(&mut w.tiles).into_values().flatten().collect();
        load(game, w, &left);
        change_entities(game, w);
    }
    w.note();
    let ms = spent(began);
    w.stats.ms += ms;
    w.stats.worst_ms = w.stats.worst_ms.max(ms);
    w.stats.ticks += 1;
    over
}

/// Holds or releases a ticket. Horizon for 26.4.1 also asks how far a ticket reaches (its default is
/// what 26.3 always did), so both forms of the function are taken.
trait Hold<Form> {
    fn hold(self, to: &mut Streaming, ticket: TransientTicket, on: bool);
}
impl<F: Fn(&mut Streaming, TransientTicket, bool) -> bool> Hold<()> for F {
    fn hold(self, to: &mut Streaming, ticket: TransientTicket, on: bool) {
        self(to, ticket, on);
    }
}
impl<F: Fn(&mut Streaming, TransientTicket, Reach, bool) -> bool, Reach: Default> Hold<(Reach,)> for F {
    fn hold(self, to: &mut Streaming, ticket: TransientTicket, on: bool) {
        self(to, ticket, Reach::default(), on);
    }
}

/// A chunk of this level, loaded (or made) if it is not: an edit never leaves blocks out only
/// because nobody is near them.
fn loaded(game: &mut Game<'_>, key: (i32, i32)) -> Option<Arc<horizon_client::chunk::Chunk>> {
    if let Some(c) = game.world.chunks.get(&key) {
        return Some(c.clone());
    }
    let dimension = game.dim.id().to_owned();
    // Held first: made for one tick only, it could go before its new light is worked out.
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let ticket = TransientTicket { controller: u32::MAX, operation: u128::from(NEXT.fetch_add(1, Relaxed)), chunk: key, natural_spawning: false };
    Streaming::set_transient_forced.hold(&mut game.streaming, ticket, true);
    if !game.load_full_chunk(&dimension, key) {
        Streaming::set_transient_forced.hold(&mut game.streaming, ticket, false);
        return None;
    }
    HELD.lock().unwrap_or_else(|e| e.into_inner()).push((dimension, ticket, 40));
    game.world.chunks.get(&key).cloned()
}
fn release(game: &mut Game<'_>) {
    let mut relit = RELIT.lock().unwrap_or_else(|e| e.into_inner());
    if !relit.is_empty() && !game.streaming.busy() {
        let ready = |(d, keys): &mut (String, Vec<(i32, i32)>)| d == game.dim.id() && !keys.iter().any(|k| game.world.dirty_light.contains(k));
        let keys: Vec<_> = relit.extract_if(.., ready).flat_map(|r| r.1).collect();
        if game.world.block_log.is_some() {
            game.world.bulk_log.extend(keys);
        }
    }
    drop(relit);
    let mut woken = WOKEN.lock().unwrap_or_else(|e| e.into_inner());
    if !woken.is_empty() {
        let id = game.dim.id();
        // Counted by the level's own ticks, all of them after the edit: that is made in the first.
        woken.iter_mut().filter(|w| w.0.0 == id).for_each(|w| w.1 = w.1.saturating_sub(1));
        let over: Vec<_> = woken.extract_if(.., |w| w.1 == 0).collect();
        for (at, _) in over {
            if !woken.iter().any(|w| w.0 == at) {
                hold(at, false);
            }
        }
    }
    drop(woken);
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if held.is_empty() {
        return;
    }
    let id = game.dim.id().to_owned();
    held.retain_mut(|(dimension, ticket, ticks)| {
        if *dimension != id {
            return true;
        }
        *ticks = ticks.saturating_sub(1);
        let done = *ticks == 0 && !game.world.dirty_light.contains(&ticket.chunk) && !game.streaming.busy();
        if done {
            Streaming::set_transient_forced.hold(&mut game.streaming, *ticket, false);
        }
        !done
    });
}

/// The biome of a section's cell of 4x4x4 blocks. Asked by a block in its middle: since 26.4 a section
/// can hold a biome for each block, and its list is no longer one of cells.
fn cell_biome(chunk: &horizon_client::chunk::Chunk, s: S, i: usize) -> u16 {
    let at = [i as i32 & 3, i as i32 >> 4, i as i32 >> 2 & 3];
    let [x, y, z]: P = ::std::array::from_fn(|k| s[k] * 16 + at[k] * 4 + 2);
    chunk.biome(x, y, z)
}
/// Since 26.4 a section can hold a biome for each block. Horizon for 26.3 has cells only: there these
/// stand in for the chunk's own functions of the same names, which win where it has them.
trait PerBlock {
    fn block_biomes_at_y(&self, _: i32) -> bool {
        false
    }
    fn set_biome_block(&mut self, _: i32, _: i32, _: i32, _: u16) {}
}
impl PerBlock for horizon_client::chunk::Chunk {}
/// The biomes of one column, sent once to who sees it.
fn biomes(game: &mut Game<'_>, w: &mut Work) {
    let column = |b: &BiomeEdit| (b.at[0], b.at[2]);
    let key = column(&w.edit.biomes[w.biome]);
    let end = w.edit.biomes[w.biome..].iter().position(|b| column(b) != key).map_or(w.edit.biomes.len(), |n| w.biome + n);
    let range = w.biome..end;
    w.biome = end;
    let Some(chunk) = loaded(game, key) else {
        w.left.biomes.extend_from_slice(&w.edit.biomes[range]);
        return;
    };
    let mut cells: Vec<(i32, i32, i32, u16)> = Vec::new();
    let mut blocks: Vec<(i32, i32, i32, u16)> = Vec::new();
    for b in &w.edit.biomes[range] {
        let Some(n) = chunk.section_index(b.at[1] * 16) else { continue };
        let mut old = BiomeEdit { at: b.at, mask: 0, ids: Box::new([0; 64]), fine: None };
        // Each block's own, where the game keeps them: a cell can lie across a border.
        let low = b.at.map(|v| v * 16);
        let each: Option<Box<[u16; 4096]>> = chunk.block_biomes_at_y(low[1]).then(|| Box::new(::std::array::from_fn(|i| chunk.biome(low[0] + (i as i32 & 15), low[1] + (i as i32 >> 8), low[2] + (i as i32 >> 4 & 15)))));
        let of = |i: usize| (0..64).map(move |k| ((i >> 4) * 4 + (k >> 4)) << 8 | ((i >> 2 & 3) * 4 + (k >> 2 & 3)) << 4 | ((i & 3) * 4 + (k & 3)));
        for i in (0..64).filter(|i| b.mask >> i & 1 != 0) {
            let was = cell_biome(&chunk, b.at, i);
            let mixed = each.as_ref().is_some_and(|e| of(i).any(|k| e[k] != was));
            if let (Some(new), Some(each)) = (&b.fine, &each) {
                if of(i).all(|k| each[k] == new[k]) {
                    continue;
                }
                blocks.extend(of(i).map(|k| (low[0] + (k as i32 & 15), low[1] + (k as i32 >> 8), low[2] + (k as i32 >> 4 & 15), new[k])));
            }
            if was != b.ids[i] || mixed || b.fine.is_some() {
                if mixed && old.fine.is_none() {
                    old.fine = each.clone();
                }
                old.mask |= 1 << i;
                old.ids[i] = was;
                cells.push((i as i32 & 3, n as i32 * 4 + (i >> 4) as i32, i as i32 >> 2 & 3, b.ids[i]));
            }
        }
        if old.mask != 0 {
            w.stats.biomes += u64::from(old.mask.count_ones());
            w.inverse.biomes.push(old);
        }
    }
    if cells.is_empty() {
        return;
    }
    drop(chunk);
    game.world.chunks.mutate_chunk(key, |chunk| {
        let chunk = Arc::make_mut(chunk);
        cells.iter().for_each(|&(x, y, z, id)| chunk.set_biome_cell(x, y, z, id));
        blocks.iter().for_each(|&(x, y, z, id)| chunk.set_biome_block(x & 15, y, z & 15, id));
    });
    game.world.revision = game.world.revision.wrapping_add(1);
    game.commit_biome_columns(&std::iter::once(key).collect(), &[key]);
}

pub(crate) fn save(game: &Game<'_>, pos: (i32, i32, i32)) -> Option<Vec<u8>> {
    let facts = game.res.facts().get(game.world.block(pos.0, pos.1, pos.2));
    // Horizon keeps the data of decorated pots elsewhere.
    if &*facts.name == "minecraft:decorated_pot" {
        return nbt::write_network(&game.pot_data([pos.0, pos.1, pos.2])?, nbt::Limits::default()).ok();
    }
    let entity = game.world.block_entities.get(&pos)?;
    let name = &facts.name;
    let data = crate::game::native_block_entity_refs::save_with_metadata(&game.world, pos, entity, name)?;
    nbt::write_network(&Tag::Compound(data), nbt::Limits::default()).ok()
}
fn load(game: &mut Game<'_>, w: &mut Work, tiles: &[usize]) {
    for &i in tiles {
        let Tile { pos, nbt: bytes } = &w.edit.tiles[i];
        let key = (pos[0], pos[1], pos[2]);
        let data = nbt::read_network(bytes, nbt::Limits::default());
        if w.saved.insert(*pos)
            && let Some(nbt) = save(game, key)
        {
            w.inverse.tiles.push(Tile { pos: *pos, nbt });
        }
        if let Ok((data, _)) = data
            && (game.set_pot_data(*pos, &data).is_some() || game.load_block_entity_data(key, &data))
        {
            game.block_entity_updated(key);
            game.container_changed(key);
        }
    }
}

/// The sections `range` of the edit, all in chunk `key`.
fn column(game: &mut Game<'_>, w: &mut Work, key: (i32, i32), range: std::ops::Range<usize>) {
    game.ensure_stateful_entity_table();
    let Some(chunk) = loaded(game, key) else {
        for s in &w.edit.sections[range] {
            let tiles = w.tiles.remove(&s.at).unwrap_or_default();
            w.left.tiles.extend(tiles.into_iter().map(|i| w.edit.tiles[i].clone()));
            w.left.sections.push(s.clone());
        }
        return;
    };
    let facts = game.res.facts();
    let stateful = game.world.block_entities.stateful_entities();
    let mut memo: HashMap<u32, bool> = HashMap::new();
    // The same four conditions as Horizon's own `block_edits.rs`. Copyright (C) the Horizon authors;
    // LGPL-3.0-or-later, see LICENSE and NOTICE.
    let mut kept = |s: u32| {
        *memo.entry(s).or_insert_with(|| {
            let f = facts.get(BlockStateId(s));
            game.world.watched.get(s as usize).copied().unwrap_or(false) || f.block_entity || stateful.get(s as usize).copied().unwrap_or(false) || BlockEntity::for_block(&f.name).is_some()
        })
    };
    let mut tracked: Vec<Tracked> = Vec::new();
    let mut written: Vec<(usize, Box<[u32; 4096]>)> = Vec::new();
    let mut tiles: Vec<usize> = Vec::new();
    for s in &w.edit.sections[range] {
        tiles.extend(w.tiles.remove(&s.at).unwrap_or_default());
        let Some(n) = chunk.section_index(s.at[1] * 16) else { continue };
        let mut old = Box::new([0u32; 4096]);
        chunk.sections[n].unpack(&mut old);
        let mut new = old.clone();
        let mut mask = Mask::EMPTY;
        // The question whether a block has data is asked once a run of equal blocks.
        let mut last = (u32::MAX, u32::MAX, false);
        for i in s.mask.iter() {
            let (was, now) = (old[i], s.states.get(i));
            if was == now {
                continue;
            }
            new[i] = now;
            mask.set(i, true);
            if (last.0, last.1) != (was, now) {
                last = (was, now, kept(was) || kept(now));
            }
            if last.2 {
                let p = block_at(s.at, i);
                tracked.push(((p[0], p[1], p[2]), was, now));
            }
        }
        if mask.is_empty() {
            continue;
        }
        w.stats.changed += u64::from(mask.count());
        w.stats.sections += 1;
        w.inverse.sections.push(SectionEdit { at: s.at, states: Cells::pack(&old, &mask), mask });
        written.push((n, new));
    }
    for &(pos, ..) in &tracked {
        // Also where there was none: what stands there after the edit is not what was before.
        w.saved.insert([pos.0, pos.1, pos.2]);
        if let Some(nbt) = save(game, pos) {
            w.inverse.tiles.push(Tile { pos: [pos.0, pos.1, pos.2], nbt });
        }
    }
    if !written.is_empty() {
        drop(chunk);
        let world = &mut game.world;
        world.chunks.mutate_chunk(key, |chunk| {
            let chunk = Arc::make_mut(chunk);
            written.iter().for_each(|(n, v)| chunk.replace_blocks(*n, v));
        });
        world.revision = world.revision.wrapping_add(1);
        world.mark_dirty(key);
        if world.block_log.is_some() {
            world.bulk_log.insert(key);
        }
        let count = world.layout().sections() as i32;
        for dz in -1..=1 {
            for dx in -1..=1 {
                for (n, _) in &written {
                    for y in (*n as i32 - 1).max(0)..=(*n as i32 + 1).min(count - 1) {
                        world.dirty_sections.insert((key.0 + dx, y, key.1 + dz));
                    }
                }
                world.dirty_light.insert((key.0 + dx, key.1 + dz));
            }
        }
        entities(game, &tracked);
    }
    load(game, w, &tiles);
}

/// The block entities of changed blocks, as `Game::apply_block_edit` makes and removes them.
fn entities(game: &mut Game<'_>, tracked: &[Tracked]) {
    let names: HashMap<u32, Arc<str>> = tracked.iter().flat_map(|&(_, a, b)| [a, b]).map(|s| (s, game.res.facts().get(BlockStateId(s)).name.clone())).collect();
    let fits: Vec<bool> = tracked.iter().map(|&(pos, _, new)| game.world.block_entities.get(&pos).is_some_and(|e| e.fits(&names[&new]))).collect();
    let mut made = prepare_block_entities(tracked, |s| names[&s].clone(), |i| fits[i], |s| game.new_block_entity_for_state(BlockStateId(s)));
    let removed = replace_block_entities(&mut game.world, tracked, |s| names[&s].clone(), |i, _| made.get_mut(i).and_then(Option::take), |_, _, _, _, _| {});
    for pos in removed {
        game.jukebox_removed(pos);
    }
}

/// The last probes' blocks and block entities, to name what differs from the one before the last.
type Seen = (Vec<(S, Box<[u32; 4096]>)>, Vec<([i32; 3], Vec<u8>)>);
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
fn compare(game: &Game<'_>, now: Seen) {
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() == 2 {
        let old = seen.remove(0);
        if old.0.len() == now.0.len() && old.0.iter().zip(&now.0).all(|(a, b)| a.0 == b.0) {
            let name = |s: u32| game.res.facts().get(BlockStateId(s)).name.to_string();
            let differ: Vec<_> = old.0.iter().zip(&now.0).flat_map(|(a, b)| (0..4096).filter(|&i| a.1[i] != b.1[i]).map(|i| (block_at(a.0, i), name(a.1[i]), name(b.1[i])))).collect();
            log::info!("[buildedit] bench: {} blocks differ from the probe before the last: {:?}", differ.len(), &differ[..differ.len().min(6)]);
            let text = |b: &[u8]| nbt::read_network(b, nbt::Limits::default()).map(|t| format!("{:?}", t.0)).unwrap_or_default();
            for (a, b) in old.1.iter().filter_map(|a| now.1.iter().find(|b| b.0 == a.0).filter(|b| b.1 != a.1).map(|b| (a, b))).take(3) {
                log::info!("[buildedit] bench: block entity {:?} was {} and is {}", a.0, text(&a.1), text(&b.1));
            }
        }
    }
    seen.push(now);
}

fn probe(game: &mut Game<'_>, sections: &[S]) -> Answer {
    let _ = sections.iter().filter(|s| loaded(game, (s[0], s[2])).is_none()).count();
    let mut now: Seen = (Vec::new(), Vec::new());
    let mut sorted = sections.to_vec();
    sorted.sort_unstable();
    let [mut blocks, mut light, mut tiles] = std::array::from_fn(|_| std::hash::DefaultHasher::new());
    let mut tile_count = 0;
    let mut states = Box::new([0u32; 4096]);
    for s in sorted {
        let Some(chunk) = game.world.chunks.get(&(s[0], s[2])) else { continue };
        let Some(n) = chunk.section_index(s[1] * 16) else { continue };
        chunk.sections[n].unpack(&mut states);
        states.hash(&mut blocks);
        (0..4096).for_each(|i| chunk.sections[n].light(i).hash(&mut light));
        (0..64).for_each(|i| cell_biome(chunk, s, i).hash(&mut blocks));
        now.0.push((s, states.clone()));
        for i in 0..4096 {
            let p = block_at(s, i);
            if let Some(data) = save(game, (p[0], p[1], p[2])) {
                (p, &data).hash(&mut tiles);
                now.1.push((p, data));
                tile_count += 1;
            }
        }
    }
    compare(game, now);
    Answer::Probe { blocks: blocks.finish(), light: light.finish(), tiles: tiles.finish(), tile_count }
}
