// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! A computer block's tick, step by step: whose block it is, its body, what is at its sides, its machine, and what to save.

use super::*;

/// The saved state a computer block entity keeps.
pub struct Saved {
    pub id: Option<u32>,
    pub on: bool,
    pub label: Option<String>,
    /// A turtle's 16 slots, as its block entity's container holds them.
    pub slots: Option<Vec<Option<Stack>>>,
    /// The turtle left this block this tick.
    pub moved: bool,
    /// The turtle that was moving to this block when the world closed, before the block's first tick.
    pub coming: Option<u32>,
}

/// The block that ticks.
struct Spot {
    dimension: &'static str,
    level: LevelRef,
    pos: [i32; 3],
    /// Which way the block faces.
    facing: Direction,
    turtle: bool,
}

/// Whose block it is, and how that computer came to it.
struct Owner {
    id: u32,
    /// It took over from another block or an item: a turtle that moved, or a computer placed again.
    adopted: bool,
    /// Its items are still in its body, and not in this block.
    carrying: bool,
    /// The label it comes with.
    label: Option<String>,
    /// The world closed as it moved here.
    recovered: bool,
}

/// What is at a computer's sides this tick.
struct Around {
    /// Other mods' peripherals.
    theirs: peripheral::Beside,
    /// Disks and turtles whose files it has.
    mounts: Vec<crate::computers::machine::fs::Mount>,
    /// The disk in each drive, by side.
    disks: HashMap<&'static str, u32>,
}

/// A computer or turtle block entity's tick: make sure it has an ID and a machine, run the machine one
/// tick, and say what to save.
pub fn tick_machine(host: &mut dyn ServerHost, pos: [i32; 3], saved: &Saved, turtle: bool) -> Option<Saved> {
    let dimension = host.dimension();
    let level = host.level(dimension)?;
    let spot = Spot { dimension, level, pos, facing: facing(host, level, pos), turtle };
    let inputs = read_inputs(host, level, pos);
    let world_dir = host.world_dir();
    let (saved, outputs, destination) = with_world(world_dir, |s| s.tick_computer(host, &spot, saved, inputs)).flatten()?;
    if destination != pos {
        set_outputs(dimension, pos, [0; 6]);
        // Its new block says whose it is before its first tick, or a world that closes now would forget the turtle.
        if let Some(id) = saved.id
            && let Some(entity) = host.block_entity(level, destination)
        {
            let _ = entity.merge_data(host, crate::computers::coming(id, saved.on, saved.label.as_deref()));
        }
    }
    if set_outputs(dimension, destination, outputs)
        && let Some(state) = level.block_state(&*host, destination)
    {
        let _ = level.update_neighbors(host, destination, state, NeighbourUpdate::Neighbours);
    }
    Some(saved)
}

/// Redstone by the computer's own sides, which turn with a turtle: where each is in [`DIRS`].
fn by_side(front: Direction) -> [usize; 6] {
    SIDES.map(|side| side_dir(side, front).map_or(0, dir_index))
}

impl Server {
    /// [`tick_machine`] with the computers at hand: what to save, the power it gives out, and where the computer is now.
    fn tick_computer(&mut self, host: &mut dyn ServerHost, spot: &Spot, saved: &Saved, inputs: [u8; 6]) -> Option<(Saved, [u8; 6], [i32; 3])> {
        let owner = self.owner(spot, saved)?;
        let id = owner.id;
        let body = self.body(spot, &owner);
        let (front, worn) = body.as_ref().map_or_else(|| (spot.facing, Vec::new()), |b| place_body(&mut b.lock().unwrap(), spot, &owner, saved));

        let mut found = scan_peripherals(&*host, spot.level, spot.pos, front);
        // What a turtle wears is a peripheral on its side, in place of any block there.
        found.retain(|(side, _)| worn.iter().all(|(on, _)| on != side));
        let blocks = found.len();
        found.extend(worn);
        let mut around = self.attach(spot, id, front, &found, blocks);
        if !spot.turtle {
            self.mount_turtles(spot, id, front, &mut around);
        }
        self.join_network(spot, id, &found);

        let side_inputs = by_side(front).map(|d| inputs[d]);
        self.boot(spot, &owner, saved, front, side_inputs, &body);
        let entry = self.computers.get_mut(&id)?;
        entry.last_seen = self.tick;
        entry.follow(spot, &owner, saved, front, side_inputs, &body);
        entry.show_disks(around.mounts, around.disks);
        {
            let mut guard = body.as_ref().map(|b| b.lock().unwrap());
            let mut world = BlockWorld { host: &mut *host, level: spot.level, turtle: guard.as_deref_mut(), theirs: &around.theirs };
            entry.machine.tick(&mut world);
        }

        let mut front_after = front;
        let mut slots = None;
        if let Some(body) = &body {
            let body = body.lock().unwrap();
            if spot.turtle {
                front_after = to_direction(body.facing);
            }
            self.after_action(host, spot, id, &body);
            slots = Some(body.slots.to_vec());
        }
        let entry = self.computers.get_mut(&id)?;
        // A computer that's off gives no power, as in CC.
        let mut outputs = [0u8; 6];
        for (side, level) in by_side(front_after).into_iter().zip(entry.machine.redstone_outputs()) {
            outputs[side] = level;
        }
        let on = entry.machine.is_on();
        entry.last_saved_on = Some(on);
        let saved = Saved { id: Some(id), on, label: entry.machine.label(), slots, moved: entry.pos != spot.pos, coming: None };
        Some((saved, outputs, entry.pos))
    }

    /// Whose block it is: the computer it remembers, one that moved or was placed here, or a new one.
    fn owner(&mut self, spot: &Spot, saved: &Saved) -> Option<Owner> {
        let here = (spot.dimension, spot.pos);
        let known = |id| Owner { id, adopted: false, carrying: false, label: None, recovered: false };
        let handover = self.moved.get(&here).map(|(handover, _)| Arc::clone(handover));
        let owner = match (saved.id, handover.as_deref()) {
            (Some(id), _) => known(id),
            // A turtle's new block after a move carries on as the same computer, power and all.
            (None, Some(Handover { id: Some(id), label, carrying, .. })) => {
                Owner { adopted: true, carrying: *carrying, label: label.clone(), ..known(*id) }
            }
            // A crafted turtle that comes with tools: a new computer, already equipped.
            (None, Some(Handover { id: None, tools, .. })) => {
                let id = allocate_id(&self.root, "next_id", &mut self.next_id)?;
                let mut body = Turtle::new(spot.pos, placed_facing(spot.facing));
                let tool = |t: Option<String>| t.map(|item| Stack::new(item, 1, 1));
                body.left = tool(tools.0.clone());
                body.right = tool(tools.1.clone());
                self.turtles.insert(id, Arc::new(Mutex::new(body)));
                known(id)
            }
            // The world closed as it moved here: its body, items and program are in its files.
            (None, None) => match saved.coming.filter(|id| spot.turtle && !self.computers.contains_key(id)) {
                Some(id) => Owner { recovered: true, carrying: true, ..known(id) },
                None => known(allocate_id(&self.root, "next_id", &mut self.next_id)?),
            },
        };
        if let Some(handover) = handover {
            if saved.id.is_none() {
                self.moved.retain(|_, (candidate, _)| !Arc::ptr_eq(candidate, &handover));
            } else {
                self.moved.remove(&here);
            }
        }
        if self.computers.get(&owner.id).is_none_or(|entry| entry.dimension != spot.dimension || entry.pos != spot.pos)
            && let Some(displaced) = self.id_at(spot.dimension, spot.pos).filter(|old| *old != owner.id)
        {
            self.forget_computer(displaced);
        }
        Some(owner)
    }

    /// A turtle's body, read from its file the first time.
    fn body(&mut self, spot: &Spot, owner: &Owner) -> Option<Arc<Mutex<Turtle>>> {
        if spot.turtle && !self.turtles.contains_key(&owner.id) {
            let body = load_turtle(&self.root, owner.id, spot.pos, placed_facing(spot.facing));
            self.turtles.insert(owner.id, Arc::new(Mutex::new(body)));
        }
        self.turtles.get(&owner.id).cloned()
    }

    /// What it reaches from its own thread: monitors (which hear its touches and resizes), drives (their disks mounted as disk, disk2...:
    /// in side order, as CC names them), modems and other mods' peripherals. The first `blocks` of `found` are blocks, the rest is worn.
    fn attach(&mut self, spot: &Spot, id: u32, front: Direction, found: &[(&'static str, Found)], blocks: usize) -> Around {
        let (dimension, tick) = (spot.dimension, self.tick);
        let theirs = peripheral::Beside { dimension, front, pos: spot.pos, all: Vec::new() };
        let mut around = Around { theirs, mounts: Vec::new(), disks: HashMap::new() };
        let mut peripherals = Vec::new();
        let mut live = self.devices.live.lock().unwrap();
        for (n, (side, kind)) in found.iter().enumerate() {
            let Some(dir) = side_dir(side, front) else { continue };
            let at = offset(spot.pos, dir);
            let block = (n < blocks).then_some(at);
            let kind = match kind {
                Found::Theirs(p) => {
                    around.theirs.all.push((*side, Arc::clone(p), block));
                    Kind::Theirs(Arc::clone(p))
                }
                Found::Ours("modem") => Kind::Modem,
                Found::Ours("monitor") => {
                    let group = live.monitors.group(dimension, at);
                    if let Some(group) = group {
                        live.monitors.links.entry((dimension, group.origin)).or_default().insert(id, (side, tick));
                    }
                    Kind::Monitor(group)
                }
                Found::Ours("drive") => {
                    let disk = live.drives.get(&(dimension, at)).and_then(|drive| drive.disk.as_ref()).map(|(disk, _)| *disk);
                    Kind::Drive { at, mount: disk.map(|disk| around.mount_disk(&self.root, side, disk)) }
                }
                Found::Ours(_) => continue,
            };
            peripherals.push(Peripheral { side, kind, pos: block });
        }
        live.attached.insert(id, ComputerPeripherals { dimension, peripherals });
        around
    }

    /// A turtle against a computer is one of its drives, to put programs in it.
    fn mount_turtles(&self, spot: &Spot, id: u32, front: Direction, around: &mut Around) {
        for side in SIDES {
            let beside = side_dir(side, front).and_then(|dir| self.id_at(spot.dimension, offset(spot.pos, dir)));
            let may = |other: &u32| self.turtles.contains_key(other) && crate::computers::addon::all().iter().all(|a| a.may_mount(id, *other));
            if let Some(other) = beside.filter(may) {
                around.mounts.push(crate::computers::machine::fs::Mount {
                    name: format!("turtle{other}"),
                    root: self.root.join("computer").join(other.to_string()),
                    capacity: crate::computers::machine::fs::DEFAULT_CAPACITY,
                });
            }
        }
    }

    /// Modems attach where they are this tick and leave when they're gone.
    fn join_network(&self, spot: &Spot, id: u32, found: &[(&'static str, Found)]) {
        let centre = spot.pos.map(|c| f64::from(c) + 0.5);
        self.devices.hub.with_network(|network| {
            for side in SIDES {
                let key = ModemKey { computer: id, side: side.to_string() };
                if found.iter().any(|(s, k)| *s == side && matches!(k, Found::Ours("modem"))) {
                    network.attach(key, spot.dimension, centre, Reach::Range(WIRELESS_RANGE));
                } else if network.has(&key) {
                    network.detach(&key);
                }
            }
        });
    }

    /// Make its machine, the first time. Everything it reaches is in place before it starts.
    fn boot(&mut self, spot: &Spot, owner: &Owner, saved: &Saved, front: Direction, inputs: [u8; 6], body: &Option<Arc<Mutex<Turtle>>>) {
        let id = owner.id;
        if self.computers.contains_key(&id) {
            return;
        }
        let mut config = MachineConfig::new(id, self.root.join("computer").join(id.to_string()));
        config.label = saved.label.clone();
        config.turtle = spot.turtle;
        if spot.turtle {
            config.term_size = crate::computers::machine::terminal::TURTLE_SIZE;
        }
        let mut machine = Machine::new(&self.host, config);
        machine.set_devices(self.devices.clone());
        machine.set_turtle(body.clone());
        machine.set_redstone_inputs(inputs);
        self.devices.hub.connect(id, machine.events());
        // A computer that was running when its chunk unloaded (or the server stopped) carries on.
        // One placed again from its item was broken, which shuts a computer down, as in CC.
        let snapshot = take_snapshot(&self.root, id, self.host.stamp());
        if let Some(snapshot) = snapshot.filter(|_| saved.on && (saved.id.is_some() && !owner.adopted || owner.recovered)) {
            self.devices.hub.with_network(|n| n.park(id, &snapshot.channels));
            machine.set_resume(snapshot);
        }
        if saved.on {
            machine.turn_on();
        }
        self.computers.insert(
            id,
            Entry {
                machine,
                pos: spot.pos,
                front,
                dimension: spot.dimension,
                last_seen: self.tick,
                last_saved_on: Some(saved.on),
                last_inputs: inputs,
                last_disks: HashMap::new(),
                checkpoint: None,
                addons_know: None,
            },
        );
    }

    /// What a turtle did this tick shows in the world: where it is now, which way it faces and what it wears; and its body is saved.
    fn after_action(&mut self, host: &mut dyn ServerHost, spot: &Spot, id: u32, body: &Turtle) {
        // One that moved: its new block takes this ID, and it's at its new place from now on.
        if body.pos != spot.pos {
            let handover = Handover { id: Some(id), carrying: true, ..Handover::default() };
            self.moved.insert((spot.dimension, body.pos), (Arc::new(handover), self.tick));
            if let Some(entry) = self.computers.get_mut(&id) {
                entry.pos = body.pos;
            }
        }
        // Its block shows the way it faces.
        let want = format!("{}[facing={}]", crate::computers::TURTLE, body.facing.name());
        let shown = spot.level.block_state(&*host, body.pos).and_then(|st| host.block_state_string(st));
        if shown.as_deref().is_some_and(|s| s.starts_with(crate::computers::TURTLE) && s != want)
            && let Some(state) = host.block_state_id(&want)
        {
            let _ = spot.level.set_block(host, body.pos, state, mod_api::BlockUpdateFlags::CLIENTS);
        }
        self.keep_turtle(id, body);
        self.show_turtle(spot.dimension, id, body);
    }

    /// Give players the turtle's new view, if it changed.
    fn show_turtle(&mut self, dimension: &'static str, id: u32, body: &Turtle) {
        let name = |t: &Option<Stack>| t.as_ref().map(|t| t.item.clone()).unwrap_or_default();
        let facing = dir_index(to_direction(body.facing)) as i32;
        let (left, right) = (name(&body.left), name(&body.right));
        let same = |v: &protocol::TurtleView| {
            v.dimension == dimension && v.pos.iter().map(|c| c.0).eq(body.pos) && v.facing.0 == facing && v.left == left && v.right == right
        };
        if self.turtle_views.get(&id).is_some_and(|(v, _)| same(v)) {
            return;
        }
        let view = protocol::TurtleView {
            computer: VarInt(id as i32),
            dimension: dimension.to_string(),
            pos: body.pos.iter().map(|c| VarInt(*c)).collect(),
            facing: VarInt(facing),
            left,
            right,
            ticks: VarInt(body.busy as i32),
        };
        let version = self.turtle_views.get(&id).map_or(1, |(_, n)| n + 1);
        self.turtle_views.insert(id, (view, version));
    }
}

/// Bring a body to its block. Which way its front looks, and the peripherals it wears.
fn place_body(body: &mut Turtle, spot: &Spot, owner: &Owner, saved: &Saved) -> (Direction, Vec<(&'static str, Found)>) {
    body.pos = spot.pos;
    // A turtle a player just placed again (from its item) faces away from them.
    if spot.turtle && owner.adopted && !owner.carrying {
        body.facing = placed_facing(spot.facing);
    }
    // The container is where the turtle's items live (players and hoppers change it); a turtle
    // that just moved brings its items to its new, empty block.
    if let (Some(slots), false) = (saved.slots.as_ref(), owner.carrying) {
        for (i, slot) in body.slots.iter_mut().enumerate() {
            *slot = slots.get(i).cloned().flatten();
        }
    }
    let worn = ["left", "right"].into_iter().filter_map(|side| {
        let item = &body.equipped(side)?.item;
        if item == crate::computers::WIRELESS_MODEM {
            return Some((side, Found::Ours("modem")));
        }
        peripheral::upgrade(item).map(|p| (side, Found::Theirs(p)))
    });
    (if spot.turtle { to_direction(body.facing) } else { spot.facing }, worn.collect())
}

impl Around {
    /// Mount the disk in the drive on `side`. The name it's under.
    fn mount_disk(&mut self, root: &std::path::Path, side: &'static str, disk: u32) -> String {
        let name = if self.mounts.is_empty() { "disk".to_string() } else { format!("disk{}", self.mounts.len() + 1) };
        self.mounts.push(crate::computers::machine::fs::Mount {
            name: name.clone(),
            root: root.join("disk").join(disk.to_string()),
            capacity: crate::computers::machine::fs::DISK_CAPACITY,
        });
        self.disks.insert(side, disk);
        name
    }
}

impl Entry {
    /// Tell the machine what changed outside since its last tick: its place, label, power and redstone.
    fn follow(&mut self, spot: &Spot, owner: &Owner, saved: &Saved, front: Direction, inputs: [u8; 6], body: &Option<Arc<Mutex<Turtle>>>) {
        self.pos = spot.pos;
        self.front = front;
        self.dimension = spot.dimension;
        self.machine.set_turtle(body.clone());
        if owner.label.is_some() {
            self.machine.set_label(owner.label.clone());
        }
        if !owner.adopted && self.last_saved_on.is_some_and(|was| was != saved.on) {
            if saved.on {
                self.machine.turn_on();
            } else {
                self.machine.shutdown();
            }
        }
        self.machine.set_redstone_inputs(inputs);
        if inputs != self.last_inputs {
            self.last_inputs = inputs;
            self.machine.queue_event("redstone", []);
        }
    }

    /// The disks and turtles whose files it has now, and an event for each disk that came or went.
    fn show_disks(&mut self, mounts: Vec<crate::computers::machine::fs::Mount>, disks: HashMap<&'static str, u32>) {
        self.machine.set_mounts(mounts);
        for (side, disk) in &disks {
            if self.last_disks.get(side) != Some(disk) {
                self.machine.queue_event("disk", [Value::str(side)]);
            }
        }
        for side in self.last_disks.keys() {
            if !disks.contains_key(side) {
                self.machine.queue_event("disk_eject", [Value::str(side)]);
            }
        }
        self.last_disks = disks;
    }
}
