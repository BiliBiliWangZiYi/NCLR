//! The desktop's half of a server tick, and what players do on it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use mod_api::{ServerHost, VarInt};

use crate::computers::addon::{self, Place, Value};
use crate::desk::{self, Acts, Update};
use crate::ground::{self, Viewer};
use crate::{net, survey, wall, wire};

static TICK: AtomicU64 = AtomicU64::new(0);
/// This world's owners were read.
static LOADED: AtomicBool = AtomicBool::new(false);

/// A player with a computer's desktop before them.
type Viewers = Vec<(u128, u32)>;

/// Once per server tick, after the computers ran.
pub fn tick(host: &mut dyn ServerHost) {
    let tick = TICK.fetch_add(1, Ordering::Relaxed);
    if net::with(|n| n.due(tick)) || !LOADED.load(Ordering::Relaxed) {
        look_around(host);
    }
    if tick % 4 == 0 {
        find_people(host);
    }
    pass_on(host);
    let viewers = let_in(host);
    show_desks(host, &viewers);
    if tick.is_multiple_of(2) {
        show_maps(host, tick, &viewers);
    }
}

/// The world closes.
pub fn stop(host: &dyn ServerHost) {
    owners(host);
    LOADED.store(false, Ordering::Relaxed);
    *desk::DESKS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *wall::WALLS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *ground::GROUND.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *net::NET.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Which computers there are, what they reach, whose they are and which monitors show one.
fn look_around(host: &mut dyn ServerHost) {
    owners(host);
    let computers = addon::computers(host);
    let with_monitor: Vec<u32> = computers.iter().filter(|c| wall::has_monitor(c)).map(|c| c.id).collect();
    let monitors = if with_monitor.is_empty() { Vec::new() } else { addon::monitors(host) };
    let walls = wall::find(&monitors, &computers, |id| desk::with(|d| d.on_wall(id)));
    net::with(|n| n.update(computers));
    let viewers = addon::viewers(host);
    for (player, computer) in &viewers {
        net::with(|n| n.own(*computer, *player));
    }
    for computer in viewers.iter().map(|v| v.1).chain(walls.iter().map(|w| w.computer.0 as u32)) {
        let (gps, turtles) = net::with(|n| (n.station(computer), n.turtles(computer)));
        desk::with(|d| d.around(computer, gps, turtles, with_monitor.contains(&computer)));
    }
    show_walls(host, walls);
}

/// Where the players are, for the turtles that follow or come to one.
fn find_people(host: &dyn ServerHost) {
    let players = host.players().server_players();
    let people = players.iter().filter_map(|p| {
        let (at, level) = (p.entity().position(host)?, p.level(host)?);
        Some((p.uuid(), (level, at.map(|v| v.floor() as i32))))
    });
    let people: Vec<_> = people.collect();
    // The names of the dimensions that matter: those with a computer.
    let names: Vec<_> = net::with(|n| n.dimensions()).into_iter().filter_map(|d| Some((host.level(d)?, d))).collect();
    let named = people.into_iter().filter_map(|(id, (level, at))| Some((id, names.iter().find(|n| n.0 == level)?.1, at)));
    net::with(|n| n.people(named));
}

/// What computers asked of others over the network.
fn pass_on(host: &dyn ServerHost) {
    let (events, power) = net::with(net::Net::take);
    for (computer, args) in events {
        addon::queue_event(host, computer, "mainframe_net", args);
    }
    for (computer, to) in power {
        addon::power(host, computer, to);
    }
}

/// The players who may see the desktop before them, at a screen or a monitor. The others get the lock.
fn let_in(host: &mut dyn ServerHost) -> Viewers {
    let viewers = addon::viewers(host);
    let (viewers, locks) = net::with(|n| n.gate(&viewers));
    for (player, computer, locked) in locks {
        if locked > 0 {
            desk::with(|d| d.forget(player, computer));
        }
        let lock = Update { computer: VarInt(computer as i32), locked: VarInt(locked), to: VarInt(wall::SCREEN), ..Update::default() };
        wire::update(host, player, &lock);
    }
    let (viewers, fresh) = wall::with(|w| w.viewers(&viewers));
    for (player, computer) in fresh {
        desk::with(|d| d.forget(player, computer));
        ground::with(|g| g.forget(player, computer));
    }
    viewers
}

/// Send each desktop's changes.
fn show_desks(host: &mut dyn ServerHost, viewers: &Viewers) {
    let (updates, ask) = desk::with(|d| d.updates(viewers));
    for computer in ask {
        addon::queue_event(host, computer, "mainframe", vec![Value::str("sync")]);
    }
    for (player, mut update) in updates {
        wall::with(|w| w.address(player, &mut update));
        wire::update(host, player, &update);
    }
}

/// Tell each player which monitors around them show a desktop.
fn show_walls(host: &mut dyn ServerHost, walls: Vec<wall::Wall>) {
    const NEAR: f64 = 64.0;
    let players = host.players().server_players();
    let near: Vec<(u128, Vec<wall::Wall>)> = players
        .iter()
        .filter_map(|p| {
            let (at, level) = (p.entity().position(&*host)?, p.level(&*host)?);
            let sees = |w: &&wall::Wall| {
                let o = [w.x.0, w.y.0, w.z.0].map(f64::from);
                host.level(&w.dimension) == Some(level) && (0..3).map(|i| (at[i] - o[i]).powi(2)).sum::<f64>() < NEAR * NEAR
            };
            Some((p.uuid(), walls.iter().filter(sees).cloned().collect()))
        })
        .collect();
    let news = wall::with(|w| {
        w.all = walls;
        w.tell(&near)
    });
    for (player, shown) in news {
        wire::walls(host, player, &shown);
    }
}

/// Look at some of the land the open maps show, and send what's new.
fn show_maps(host: &mut dyn ServerHost, tick: u64, viewers: &[(u128, u32)]) {
    let open = viewers.iter().filter(|(_, computer)| desk::with(|d| d.has_map(*computer)));
    let open: Vec<Viewer> = open
        .filter_map(|&(player, computer)| {
            let (dimension, pos, discs) = net::with(|n| n.land(computer))?;
            let ceiling = host.level(dimension).and_then(|l| l.dimension_type(host)).is_some_and(|d| d.has_ceiling);
            Some(Viewer { player, computer, dimension, under: ceiling.then_some(pos[1]), discs })
        })
        .collect();
    let mut colours = HashMap::new();
    let news = ground::with(|g| g.step(tick, &open, |chunk| survey::sample(host, chunk, &mut colours)));
    for (player, tiles) in news {
        wire::tiles(host, player, &tiles);
    }
}

/// Whose the computers are, and their passwords, kept with the world.
fn owners(host: &dyn ServerHost) {
    let Some(folder) = host.world_dir().map(|d| d.join("mainframe")) else { return };
    let file = folder.join("owners.txt");
    if !LOADED.swap(true, Ordering::Relaxed)
        && let Ok(saved) = std::fs::read_to_string(&file)
    {
        net::with(|n| n.load(&saved));
    }
    let Some(all) = net::with(net::Net::save) else { return };
    let pending = file.with_extension("pending");
    let kept = std::fs::create_dir_all(&folder).and_then(|()| std::fs::write(&pending, all)).and_then(|()| std::fs::rename(&pending, &file));
    if let Err(err) = kept {
        eprintln!("mainframe: cannot save the computers' owners: {err}");
    }
}

/// A shape's `place`: 1 to 16 a turtle's slots, 17 its left, 18 its right, 19 its processor and 20 its anchor, and from 100 the player's inventory.
fn place(n: i32) -> Option<Place> {
    match n {
        1..=16 => Some(Place::Slot(n as usize - 1)),
        17 => Some(Place::Left),
        18 => Some(Place::Right),
        19 => Some(Place::Processor),
        20 => Some(Place::Anchor),
        100..=135 => Some(Place::Player(n as u32 - 100)),
        _ => None,
    }
}

/// A player dragged an item, on `computer`'s screen, to or from a turtle of its network.
fn move_item(host: &mut dyn ServerHost, player: u128, computer: u32, act: &desk::Act) -> Result<(), String> {
    let turtle = act.window.0 as u32;
    let touching = net::with(|n| n.items(computer, turtle))?;
    let (Some(from), Some(to), Some(player)) = (place(act.a.0), place(act.b.0), host.player(player)) else {
        return Err("It can't go there".into());
    };
    addon::move_item(host, turtle, player, from, to, act.c.0 == 1, !touching)
}

/// What a player did, if they have that computer open or are at a monitor that shows it.
pub fn acts(host: &mut dyn ServerHost, player: u128, acts: &Acts) {
    let computer = acts.computer.0 as u32;
    if !addon::viewers(host).contains(&(player, computer)) && !wall::with(|w| w.near(player, computer)) {
        return;
    }
    if !net::with(|n| n.may_use(player, computer)) {
        for act in acts.acts.iter().take(desk::MAX_ACTS) {
            match act.kind.0 {
                0 => net::with(|n| n.forget(player, computer)),
                desk::UNLOCK => net::with(|n| n.unlock(player, computer, &act.text)),
                _ => {}
            }
        }
        return;
    }
    net::with(|n| n.used(computer, player));
    for act in acts.acts.iter().take(desk::MAX_ACTS) {
        if act.kind.0 == desk::ITEM {
            let moved = move_item(host, player, computer, act);
            // Its Lua shows what there is now, or why nothing changed.
            let computers = addon::computers(host);
            net::with(|n| n.update(computers));
            let why = moved.err().map_or(Value::Nil, |why| Value::str(&why));
            addon::queue_event(host, computer, "mainframe_net", vec![Value::str("items"), Value::from(act.window.0), why]);
        } else if act.kind.0 == desk::UNLOCK {
        } else if act.kind.0 == 0 {
            desk::with(|d| d.forget(player, computer));
            ground::with(|g| g.forget(player, computer));
        } else if let Some(args) = desk::event(act) {
            addon::queue_event(host, computer, "mainframe", args);
        }
    }
}
