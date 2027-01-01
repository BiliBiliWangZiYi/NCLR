//! The server half: who may use which mode, the builds, paid for from the player's inventory,
//! and undo/redo. Everything runs in `server_tick` (no player's state swapped in), with the
//! helpers that reach any player by UUID, as progression's «Кресляр» does:
//! `server_players`, `held_stack`, `player_stacks`, `player_equipment`, `set_inventory_slot`,
//! `give_stack`, `level`, `level_block`, `level_block_state`, `run_command` (`setblock`).
//!
//! Who may use which mode: [`GrantStore`], filled by the `effortless modes` command (see
//! `core::grants`) and kept in `<config>/effortless/grants.txt`.
//!
//! The server never takes positions from the client: it gets the clicks, checks them against
//! the player's reach and the limits, and works the shape out with the same `core::shapes`.

use crate::core::grants::{Grant, Grants};
use crate::core::inventory::{self, Held};
use crate::core::modifiers;
use crate::core::orient;
use crate::core::protocol::{allowed_modes, Build, Limits, ToClient, ToServer};
use crate::core::shapes::{self, Mode, P};
use crate::core::undo::{block_of, replaceable, Batch, Change, History};
use crate::srv::{self, Player};
use mod_api::*;
use std::collections::{HashMap, VecDeque};

/// Blocks a tick, over all builds (a big build takes a few ticks, as "fill" would lag).
const BLOCKS_PER_TICK: usize = 256;

#[derive(Default)]
struct Seen {
    /// The modes, modifiers and limits last sent, to send again only on a change.
    sent: Option<(Vec<Mode>, bool, Limits)>,
}

/// The grants, read from the config folder the first time they are needed and written back on
/// each change, as progression keeps its players.
#[derive(Default)]
pub struct GrantStore {
    loaded: Option<Grants>,
    path: Option<std::path::PathBuf>,
}

impl GrantStore {
    fn load(&mut self, host: &dyn ServerHost) {
        if self.loaded.is_some() {
            return;
        }
        let path = Some(host.instance_dir().join("config").join("effortless").join("grants.txt"));
        let grants = match path.as_ref().map(std::fs::read_to_string) {
            Some(Ok(text)) => {
                let (g, bad) = Grants::parse(&text);
                for b in bad {
                    eprintln!("[Effortless] grants.txt: skipped {b}");
                }
                g
            }
            _ => Grants::default(),
        };
        self.loaded = Some(grants);
        self.path = path;
    }

    pub fn grants(&mut self, host: &dyn ServerHost) -> &Grants {
        self.load(host);
        self.loaded.get_or_insert_with(Grants::default)
    }

    /// Sets a player's grant and saves the file (the grant holds even when saving fails).
    pub fn set(&mut self, host: &dyn ServerHost, name: &str, grant: Grant) -> Result<(), String> {
        self.load(host);
        let changed = self.loaded.get_or_insert_with(Grants::default).set(name, grant);
        if !changed {
            return Ok(());
        }
        let Some(path) = &self.path else { return Err("no config folder".into()) };
        let text = self.loaded.as_ref().map(Grants::to_text).unwrap_or_default();
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("txt.tmp");
            std::fs::write(&tmp, text.as_bytes())?;
            std::fs::rename(&tmp, path)
        };
        write().map_err(|e| format!("{}: {e}", path.display()))
    }
}

enum Work {
    /// Place each (position, state, item) of `todo`, paid with that item in survival; the item's
    /// block alone when its state doesn't take.
    Place { creative: bool, todo: VecDeque<(P, String, String)> },
    /// Put back the changes of a batch (undo, or redo of an undo), paying or refunding.
    Restore { target: Batch, at: usize, redo: bool },
}

struct Job {
    uuid: u128,
    dimension: String,
    work: Work,
    /// What it did, for the history.
    done: Batch,
    placed: u32,
    missing: u32,
    /// A single block (the use key held in single-block mode): runs of them join one undo.
    single: bool,
}

/// Single blocks placed closer together than this join the last undo.
const SINGLE_RUN: std::time::Duration = std::time::Duration::from_secs(3);

#[derive(Default)]
pub struct Server {
    inbox: Vec<(u128, ToServer)>,
    seen: HashMap<u128, Seen>,
    history: HashMap<u128, History>,
    jobs: VecDeque<Job>,
    /// When each player last placed a single block (for joining runs into one undo).
    last_single: HashMap<u128, std::time::Instant>,
    /// Varies the randomizer from build to build.
    seed: u64,
}

/// Whether block `p` overlaps a player standing in `dimension` (the game never places a block
/// into someone; `setblock` would).
fn in_player(players: &[Player], dimension: &str, p: P) -> bool {
    players.iter().any(|o| {
        o.dimension == dimension
            && o.game_mode != 3
            && (p[0] as f64) < o.position[0] + 0.3
            && (p[0] as f64 + 1.0) > o.position[0] - 0.3
            && (p[2] as f64) < o.position[2] + 0.3
            && (p[2] as f64 + 1.0) > o.position[2] - 0.3
            && (p[1] as f64) < o.position[1] + 1.8
            && (p[1] as f64 + 1.0) > o.position[1]
    })
}

/// A line for the player, put into their language by their client (`words`).
fn say(host: &mut dyn ServerHost, uuid: u128, line: &str, values: &[String]) {
    let _ = srv::send(host, uuid, &ToClient::Say(line.to_owned(), values.to_vec()).encode());
}


impl Server {
    pub fn message(&mut self, player: u128, data: &[u8]) {
        match ToServer::decode(data) {
            Some(m) => {
                if self.inbox.len() < 256 {
                    self.inbox.push((player, m));
                }
            }
            None => {},
        }
    }

    pub fn logged_out(&mut self, player: u128) {
        self.last_single.remove(&player);
        self.seen.remove(&player);
        self.history.remove(&player);
        self.jobs.retain(|j| j.uuid != player);
    }

    pub fn tick(&mut self, host: &mut dyn ServerHost, grants: &Grants) {
        let players = srv::players(&*host);
        // Who may use what: sent when it changes (game mode, a grant) and on hello.
        for p in &players {
            let (modes, modifiers) = allowed_modes(p.game_mode, grants.get(&p.name));
            let limits = Limits::for_game_mode(p.game_mode);
            let now = (modes, modifiers, limits);
            let seen = self.seen.entry(p.uuid).or_default();
            if seen.sent.as_ref() != Some(&now) {
                let a = srv::send(host, p.uuid, &ToClient::Modes(now.0.clone(), modifiers).encode());
                let b = srv::send(host, p.uuid, &ToClient::Limits(limits).encode());
                if a && b {
                    seen.sent = Some(now);
                }
            }
        }
        for (uuid, message) in std::mem::take(&mut self.inbox) {
            let Some(me) = players.iter().find(|p| p.uuid == uuid) else { continue };
            match message {
                ToServer::Hello(_) => {
                    // A client (re)joined or restarted: tell it again.
                    if let Some(s) = self.seen.get_mut(&uuid) {
                        s.sent = None;
                    }
                }
                ToServer::Build(b) => self.start_build(host, me, b, grants.get(&me.name)),
                ToServer::Undo => self.start_restore(host, me, false),
                ToServer::Redo => self.start_restore(host, me, true),
            }
        }
        let mut budget = BLOCKS_PER_TICK;
        while budget > 0 {
            let Some(mut job) = self.jobs.pop_front() else { break };
            let finished = match players.iter().find(|p| p.uuid == job.uuid && p.dimension == job.dimension) {
                // The player left or changed dimension: what was placed stays, the rest is dropped.
                None => true,
                Some(me) => Self::run(host, me, &players, &mut job, &mut budget),
            };
            if finished {
                self.finish(host, job);
            } else {
                self.jobs.push_front(job);
            }
        }
    }

    fn start_build(&mut self, host: &mut dyn ServerHost, me: &Player, b: Build, granted: Option<&Grant>) {
        let game_mode = me.game_mode;
        let (modes, modifiers_open) = allowed_modes(game_mode, granted);
        if !modes.contains(&b.mode) {
            say(host, me.uuid, "«{}» ще не відкрито", &[b.mode.name_uk().to_owned()]);
            return;
        }
        if b.modifiers.any() && !modifiers_open {
            say(host, me.uuid, "Модифікатори (дзеркало, масив) вам ще не відкрито", &[]);
            return;
        }
        let single = b.mode == Mode::Single;
        if self.jobs.iter().any(|j| j.uuid == me.uuid) {
            // A single block while the last is still going: dropped quietly (the key is held).
            if !single {
                say(host, me.uuid, "Попередня побудова ще триває", &[]);
            }
            return;
        }
        let limits = Limits::for_game_mode(game_mode);
        let eye = me.eye;
        let reach = limits.reach as f64 + 1.0;
        let far = b.clicks.iter().any(|c| {
            let d = [c[0] as f64 + 0.5 - eye[0], c[1] as f64 + 0.5 - eye[1], c[2] as f64 + 0.5 - eye[2]];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > reach * reach
        });
        if far {
            say(host, me.uuid, "Задалеко", &[]);
            return;
        }
        let m = &b.modifiers;
        if m.uses_center() {
            let c = [m.center2[0] as f64 / 2.0, m.center2[1] as f64 / 2.0, m.center2[2] as f64 / 2.0];
            let d = [c[0] - eye[0], c[1] - eye[1], c[2] - eye[2]];
            let r = (limits.reach + modifiers::CENTER_SLACK) as f64;
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > r * r {
                say(host, me.uuid, "Центр дзеркала задалеко", &[]);
                return;
            }
        }
        if m.array > 1 && m.offset.iter().any(|o| o.abs() > limits.axis_limit + 8) {
            say(host, me.uuid, "Крок масиву завеликий", &[]);
            return;
        }
        let shape = shapes::blocks(b.mode, &b.options, &b.clicks, limits.axis_limit);
        let positions = modifiers::apply(&shape, m);
        if positions.len() as u32 > limits.max_blocks {
            say(host, me.uuid, "Забагато блоків: {} (можна {})", &[positions.len().to_string(), limits.max_blocks.to_string()]);
            return;
        }
        let is_block = |h: &dyn ServerHost, id: &str| srv::is_block(h, id);
        let create = |id: &str| id.starts_with("create:");
        // What to place: the held block, or with the randomizer every block of the hotbar,
        // weighted by how many there are.
        let choices: Vec<(String, u32)> = if b.random {
            let stacks = srv::slots(&*host, me.uuid);
            let mut c: Vec<(String, u32)> = Vec::new();
            for (_, s) in stacks.iter().filter(|(n, _)| *n < 9) {
                let id = s.item().id(&*host);
                if create(&id) || !srv::plain(&*host, s) || !is_block(&*host, &id) {
                    continue;
                }
                match c.iter_mut().find(|(i, _)| *i == id) {
                    Some(e) => e.1 += s.count(),
                    None => c.push((id, s.count())),
                }
            }
            if c.is_empty() {
                say(host, me.uuid, "У хотбарі немає блоків", &[]);
                return;
            }
            c
        } else {
            let Some(item) = srv::held(&*host, me.uuid) else { return };
            if create(&item) {
                // Machines of several blocks, and the perk that opens them: the game places those.
                say(host, me.uuid, "Блоки Create ставте вручну", &[]);
                return;
            }
            if !is_block(&*host, &item) {
                say(host, me.uuid, "У руці не блок", &[]);
                return;
            }
            vec![(item, 1)]
        };
        let creative = game_mode == 1;
        self.seed = self.seed.wrapping_add(0x5851_F42D_4C95_7F2D);
        let seed = self.seed;
        let todo: VecDeque<(P, String, String)> = positions
            .into_iter()
            .filter_map(|(p, xf)| {
                let item = orient::pick(&choices, p, seed)?.to_owned();
                let state = orient::transform(&orient::state_for(&item, me.yaw, b.face), &xf);
                Some((p, state, item))
            })
            .collect();
        // Undo gives back what each block is ("*") when the blocks are mixed.
        let paid_with = (!creative).then(|| if b.random { "*".to_owned() } else { choices[0].0.clone() });
        self.jobs.push_back(Job {
            uuid: me.uuid,
            dimension: me.dimension.clone(),
            done: Batch { dimension: me.dimension.clone(), paid_with, changes: Vec::new() },
            work: Work::Place { creative, todo },
            placed: 0,
            missing: 0,
            single,
        });
    }

    fn start_restore(&mut self, host: &mut dyn ServerHost, me: &Player, redo: bool) {
        if self.jobs.iter().any(|j| j.uuid == me.uuid) {
            return;
        }
        let h = self.history.entry(me.uuid).or_default();
        let Some(batch) = (if redo { h.take_redo() } else { h.take_undo() }) else {
            say(host, me.uuid, if redo { "Нічого повертати" } else { "Нічого скасовувати" }, &[]);
            return;
        };
        // Both stacks hold builds forwards (before → after): undo plays one backwards, redo
        // plays it again.
        let target = if redo { batch } else { batch.inverse() };
        self.jobs.push_back(Job {
            uuid: me.uuid,
            dimension: target.dimension.clone(),
            done: Batch { dimension: target.dimension.clone(), paid_with: target.paid_with.clone(), changes: Vec::new() },
            work: Work::Restore { target, at: 0, redo },
            placed: 0,
            missing: 0,
            single: false,
        });
    }

    /// Takes up to `need` plain `item` from the player; how many it took.
    fn pay(host: &mut dyn ServerHost, me: &Player, item: &str, need: u32) -> u32 {
        if need == 0 {
            return 0;
        }
        let stacks = srv::slots(&*host, me.uuid);
        let mut helds: Vec<Option<Held>> = vec![None; 36];
        let mut offhand = None;
        for (n, s) in &stacks {
            if s.item().id(&*host) != item {
                continue;
            }
            let h = Held { item: item.to_owned(), count: s.count(), plain: srv::plain(&*host, s) };
            if *n == inventory::OFFHAND { offhand = Some(h) } else { helds[*n] = Some(h) }
        }
        let mut paid = 0;
        for t in inventory::plan(&helds, offhand.as_ref(), me.selected_slot, item, need) {
            let Some((_, stack)) = stacks.iter().find(|(n, _)| *n == t.slot) else { continue };
            if srv::shrink(host, me.uuid, t.slot, stack.clone(), t.take) {
                paid += t.take;
            }
        }
        paid
    }

    /// Gives `count` of the item back; what doesn't fit drops at the player.
    fn refund(host: &mut dyn ServerHost, me: &Player, item: &str, count: u32) {
        srv::give(host, me.uuid, item, count);
    }

    fn set(host: &mut dyn ServerHost, dimension: &str, p: P, state: &str) -> bool {
        srv::set_block(host, dimension, p, state)
    }

    /// The item a batch's change was paid with: the batch's item, or with mixed blocks ("*")
    /// the block's own id.
    fn item_of<'a>(paid_with: &'a str, state: &'a str) -> &'a str {
        if paid_with == "*" { block_of(state) } else { paid_with }
    }

    /// A tick's share of a job; true when it is done.
    fn run(host: &mut dyn ServerHost, me: &Player, players: &[Player], job: &mut Job, budget: &mut usize) -> bool {
        if host.level(&job.dimension).is_none() {
            return true;
        }
        match &mut job.work {
            Work::Place { creative, todo } => {
                let n = todo.len().min(*budget);
                *budget -= n;
                let chunk: Vec<(P, String, String)> = todo.drain(..n).collect();
                let dimension = job.dimension.clone();
                let targets: Vec<(P, String, String, String)> = chunk
                    .into_iter()
                    .filter(|(p, _, _)| !in_player(players, &dimension, *p))
                    .filter_map(|(p, state, item)| {
                        let before = srv::block_state(&*host, &job.dimension, p)?;
                        replaceable(block_of(&before)).then_some((p, before, state, item))
                    })
                    .collect();
                // Pay for each item at once: how many of each the player gave.
                let mut paid: Vec<(String, u32)> = Vec::new();
                for (_, _, _, item) in &targets {
                    match paid.iter_mut().find(|(i, _)| i == item) {
                        Some(e) => e.1 += 1,
                        None => paid.push((item.clone(), 1)),
                    }
                }
                if !*creative {
                    for (item, need) in paid.iter_mut() {
                        *need = Self::pay(host, me, &item, *need);
                    }
                }
                let mut left = paid.clone();
                let mut placed = 0u32;
                let mut first: Option<(P, String)> = None;
                let mut unpaid = 0u32;
                for (p, before, state, item) in &targets {
                    let Some(budget_left) = left.iter_mut().find(|(i, _)| i == item) else { continue };
                    if budget_left.1 == 0 {
                        unpaid += 1;
                        continue;
                    }
                    let ok = Self::set(host, &job.dimension, *p, state) || (state != item && Self::set(host, &job.dimension, *p, item));
                    if ok {
                        budget_left.1 -= 1;
                        placed += 1;
                        first.get_or_insert_with(|| (*p, item.clone()));
                        let after = srv::block_state(&*host, &job.dimension, *p).unwrap_or_else(|| item.clone());
                        job.done.changes.push(Change { pos: *p, before: before.clone(), after });
                    }
                }
                if !*creative {
                    // Paid for but not placed (a state that didn't take): back to the player.
                    for (item, n) in &left {
                        Self::refund(host, me, &item, *n);
                    }
                }
                if let Some((p, item)) = first {
                    srv::sound(host, &job.dimension, p, orient::place_sound(&item));
                }
                job.placed += placed;
                if unpaid > 0 {
                    // Out of blocks: what is left of the shape stays unbuilt.
                    job.missing += unpaid + todo.len() as u32;
                    todo.clear();
                }
                todo.is_empty()
            }
            Work::Restore { target, at, redo } => {
                let end = (*at + *budget).min(target.changes.len());
                *budget -= end - *at;
                let paid_with = target.paid_with.clone();
                for c in &target.changes[*at..end] {
                    // Only where nobody changed the block since.
                    if srv::block_state(&*host, &job.dimension, c.pos).as_deref() != Some(c.before.as_str()) {
                        continue;
                    }
                    let adds = replaceable(block_of(&c.before)) && !replaceable(block_of(&c.after));
                    let removes = !replaceable(block_of(&c.before)) && replaceable(block_of(&c.after));
                    if adds && let Some(pw) = &paid_with {
                        // Redo in survival pays again, from anywhere in the inventory.
                        let id = Self::item_of(pw, &c.after);
                        if !orient::safe_id(id) || Self::pay(host, me, &id, 1) == 0 {
                            job.missing += 1;
                            continue;
                        }
                    }
                    if Self::set(host, &job.dimension, c.pos, &c.after) {
                        job.placed += 1;
                        job.done.changes.push(c.clone());
                        if removes && let Some(pw) = &paid_with {
                            let id = Self::item_of(pw, &c.before);
                            if orient::safe_id(id) && srv::is_block(&*host, id) {
                                Self::refund(host, me, &id, 1);
                            }
                        }
                    }
                }
                *at = end;
                let _ = redo;
                *at >= target.changes.len()
            }
        }
    }

    fn finish(&mut self, host: &mut dyn ServerHost, job: Job) {
        let h = self.history.entry(job.uuid).or_default();
        let (line, values): (&str, Vec<String>) = match &job.work {
            Work::Place { .. } => {
                let now = std::time::Instant::now();
                let run = job.single && self.last_single.get(&job.uuid).is_some_and(|t| now.duration_since(*t) < SINGLE_RUN);
                if job.single {
                    self.last_single.insert(job.uuid, now);
                }
                if !(run && h.extend_last(job.done.clone())) {
                    h.push(job.done);
                }
                if job.single && job.missing == 0 {
                    // Single blocks say nothing: one message a block would be noise.
                    return;
                }
                if job.missing > 0 {
                    ("Поставлено блоків: {}, не вистачило: {}", vec![job.placed.to_string(), job.missing.to_string()])
                } else {
                    ("Поставлено блоків: {}", vec![job.placed.to_string()])
                }
            }
            Work::Restore { redo, .. } => {
                // Both stacks keep builds forwards, as far as they were applied.
                if *redo {
                    h.redone(job.done);
                    ("Повернуто блоків: {}", vec![job.placed.to_string()])
                } else {
                    h.undone(job.done.inverse());
                    ("Скасовано блоків: {}", vec![job.placed.to_string()])
                }
            }
        };
        say(host, job.uuid, line, &values);
    }
}
