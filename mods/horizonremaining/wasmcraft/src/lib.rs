//! wasmCraft for Horizon: programmable computers, each a sandboxed WebAssembly machine.
//!
//! The machine itself (`machine`) knows nothing of the game; this crate is the glue: the
//! computer block and its block entity, the server's registry of running machines, and the terminal
//! screen on the client.

pub mod abi;
mod client;
mod keys;
mod monitor;
pub mod machine;
mod protocol;
mod server;
mod turtle_world;

use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockSignalEvent, IsSignalSourceEvent, LevelHost, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    BlocksEvent, BlockDropsEvent, ClientHost, UseItemOnEvent, ScreenEvent, ScreenDrawEvent, ClientTickPreEvent, RenderFramePreEvent, Flow, Hooks, Host, InteractionResult, PayloadId,
    Registrar, RegistrationContext, ScreenCharTypedPreEvent, ScreenClosingEvent, ScreenKeyPressedPreEvent,
    ScreenKeyReleasedPreEvent, ScreenRenderPostEvent, ServerHost, ServerStoppingEvent, ServerTickEvent,
    Tag, ToClient, ToServer, UseWithoutItemEvent,
};

use protocol::{Frame, Input, Open};

pub const COMPUTER: &str = "wasmcraft:computer";
pub const WIRELESS_MODEM: &str = "wasmcraft:wireless_modem";
pub const TURTLE: &str = "wasmcraft:turtle";
pub const MONITOR: &str = "wasmcraft:monitor";
pub const DISK_DRIVE: &str = "wasmcraft:disk_drive";
pub const FLOPPY: &str = "wasmcraft:floppy_disk";

/// Our items, to recognise them in drops: (computer, turtle).
static ITEM_KEYS: OnceLock<(mod_api::ItemKey, mod_api::ItemKey)> = OnceLock::new();
static FLOPPY_KEY: OnceLock<mod_api::ItemKey> = OnceLock::new();
static OPEN: OnceLock<ToClient<Open>> = OnceLock::new();
static FRAME: OnceLock<ToClient<Frame>> = OnceLock::new();
static MONITOR_FRAME: OnceLock<ToClient<protocol::MonitorFrame>> = OnceLock::new();
static TURTLE_VIEW: OnceLock<ToClient<protocol::TurtleView>> = OnceLock::new();
static INPUT: OnceLock<ToServer<protocol::Inputs>> = OnceLock::new();

pub(crate) fn send_open(host: &mut dyn ServerHost, player: u128, open: &Open) {
    if let (Some(token), Some(p)) = (OPEN.get(), host.player(player)) {
        let _ = token.send(host, p, open);
    }
}
pub(crate) fn send_frame(host: &mut dyn ServerHost, player: u128, frame: &Frame) {
    if let (Some(token), Some(p)) = (FRAME.get(), host.player(player)) {
        let _ = token.send(host, p, frame);
    }
}
pub(crate) fn send_monitor(host: &mut dyn ServerHost, player: mod_api::PlayerRef, frame: &protocol::MonitorFrame) {
    if let Some(token) = MONITOR_FRAME.get() {
        let _ = token.send(host, player, frame);
    }
}
pub(crate) fn send_turtle(host: &mut dyn ServerHost, player: mod_api::PlayerRef, view: &protocol::TurtleView) {
    if let Some(token) = TURTLE_VIEW.get() {
        let _ = token.send(host, player, view);
    }
}
/// Send what the player typed since the last tick, as one payload: the game delivers a mod's payloads
/// about one a tick, so a payload per key fell behind anyone typing at speed.
fn flush_input(host: &mut dyn ClientHost) {
    let Some(token) = INPUT.get() else { return };
    let batch: Vec<Input> = {
        let mut outbox = client::OUTBOX.lock().unwrap();
        let n = outbox.len().min(protocol::MAX_INPUTS);
        outbox.drain(..n).collect()
    };
    if !batch.is_empty() {
        let _ = token.send(host, &protocol::Inputs { inputs: batch });
    }
}

/// The computer block: right-click to use it.
struct ComputerBlock;

#[mod_api::horizon_part]
impl BlockPart for ComputerBlock {
    fn is_signal_source(&self, _: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    /// Strong and weak power alike: a computer's output powers the block it faces, as in CC.
    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let _ = level;
        event.signal = server::output_signal(event.dimension.key().id(), [event.pos.x, event.pos.y, event.pos.z], event.face);
    }

    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        server::use_computer(host, event.click.pos, event.click.player, false).then_some(InteractionResult::Success)
    }
}

/// A computer's or turtle's block entity: it keeps the computer's ID, and its tick runs the machine.
struct ComputerEntity {
    block: &'static str,
    turtle: bool,
}

#[mod_api::horizon_part]
impl BlockPart for ComputerEntity {}

/// Open a turtle's menu (its terminal, its slots and yours) for the clicking player.
fn open_turtle(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    server::use_computer(host, click.pos, click.player, true);
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, click.pos)?;
    let player = host.player(click.player)?;
    player.open_menu(host, entity).ok()?.then_some(InteractionResult::Success)
}

/// A disk drive: right-click to put a disk in or take it out.
struct DriveBlock;

#[mod_api::horizon_part]
impl BlockPart for DriveBlock {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        open_menu_at(host, event.click)
    }
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        open_menu_at(host, event.click)
    }
}

/// Open the menu of the block entity a player clicked.
fn open_menu_at(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, click.pos)?;
    let player = host.player(click.player)?;
    player.open_menu(host, entity).ok()?.then_some(InteractionResult::Success)
}

/// A disk drive's block entity: it gives new floppies an ID, and does what computers ask of the disk.
struct DriveEntity;

#[mod_api::horizon_part]
impl BlockPart for DriveEntity {}

const NBT_DISK_ID: &str = "DiskId";

#[mod_api::horizon_part]
impl BlockEntityPart for DriveEntity {
    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<mod_api::Screen> {
        (event.block == DISK_DRIVE).then(|| mod_api::Screen {
            width: 176.0,
            height: 166.0,
            slots: vec![Some(mod_api::ScreenSlot {
                position: [80.0, 35.0],
                no_item_icon: None,
            })],
            inventory_y: 84.0,
            inventory_x: 8.0,
            ..Default::default()
        })
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == DISK_DRIVE {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let stack = event.entity.items.first().cloned().flatten();
        let floppy = stack.as_ref().filter(|s| Some(&s.item()) == FLOPPY_KEY.get());
        let disk = floppy.map(|s| {
            let data = s.components().and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()).cloned());
            let field = |k: &str| match &data {
                Some(Tag::Compound(d)) => d.get(&k.into()).cloned(),
                _ => None,
            };
            let id = match field(NBT_DISK_ID) {
                Some(Tag::Int(i)) if i >= 0 => Some(i as u32),
                _ => None,
            };
            let label = match field(NBT_LABEL) {
                Some(Tag::String(l)) => Some(l.to_string_lossy()),
                _ => None,
            };
            (id, label)
        });
        let update = server::tick_drive(&*host, event.pos, disk);
        let (Some(mut stack), true) = (floppy.cloned(), update.write.is_some() || update.eject) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        if let Some((id, label)) = update.write {
            let mut data = mod_api::Compound::new();
            data.insert(NBT_DISK_ID.into(), Tag::Int(id as i32));
            let mut patch = mod_api::Compound::new();
            if let Some(l) = &label {
                data.insert(NBT_LABEL.into(), Tag::String(l.as_str().into()));
                patch.insert("minecraft:custom_name".into(), Tag::String(l.as_str().into()));
            }
            patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
            let _ = stack.set_components(patch);
        }
        let entity = &mut event.entity;
        if update.eject {
            entity.items = vec![None];
            // Out in front of the drive.
            if let Some(level) = host.level(host.dimension()) {
                let [x, y, z] = event.pos.map(|c| f64::from(c) + 0.5);
                let _ = level.spawn_item(host, x, y + 0.6, z, stack, 10);
            }
        } else {
            entity.items = vec![Some(stack)];
        }
    }
}

/// A monitor: right-click to touch its screen.
struct MonitorBlock;

#[mod_api::horizon_part]
impl BlockPart for MonitorBlock {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        server::touch_monitor(&*host, event.click.pos, event.click.hit.point).then_some(InteractionResult::Success)
    }
}

/// A monitor's block entity: it says where the monitor is each tick, and draws its screen.
struct MonitorEntity;

#[mod_api::horizon_part]
impl BlockPart for MonitorEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for MonitorEntity {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == MONITOR {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        server::tick_monitor(&*host, event.pos);
        *event.reply = BlockEntityTickReply::Unchanged;
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        client::draw_monitor(host.dimension(), &mut *event.draw, event.pos);
    }
}

/// The turtle block: right-click opens it.
struct TurtleBlock;

#[mod_api::horizon_part]
impl BlockPart for TurtleBlock {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        open_turtle(host, event.click)
    }

    /// Right-click opens the turtle whatever you hold, as in CC; items go in through its menu.
    fn use_item_on(&self, host: &mut dyn ServerHost, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        open_turtle(host, event.click)
    }
}

const NBT_ID: &str = "ComputerId";
const NBT_ON: &str = "On";
const NBT_LABEL: &str = "Label";
/// The block's custom name, as the game saves it (`Nameable`).
const NBT_NAME: &str = "CustomName";

#[mod_api::horizon_part]
impl BlockEntityPart for ComputerEntity {
    fn screen(&self, _: &dyn Host, event: &mut ScreenEvent<'_>) -> Option<mod_api::Screen> {
        (self.turtle && event.block == TURTLE).then(client::turtle_screen)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
        if self.turtle && !client::draw_turtle(host, &mut *event.draw, event.pos) {
            // No view yet: the model as its block says.
            let facing = host.block_state_string(event.state).and_then(|s| s.split("facing=").nth(1).map(|r| r.trim_end_matches(']').to_string()));
            if let Some(block) = host.block_key(TURTLE) {
                event.draw.block(block, &[("facing", facing.as_deref().unwrap_or("south"))]);
            }
        }
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        if self.turtle && event.block == TURTLE {
            client::draw_in_menu(&mut *event.draw, event.origin);
        }
    }

    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        if event.block == self.block {
            event.ticks = true;
        }
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let nbt = &event.entity.nbt;
        let saved = server::Saved {
            id: match nbt.get(&NBT_ID.into()) {
                Some(Tag::Int(id)) if *id >= 0 => Some(*id as u32),
                _ => None,
            },
            on: matches!(nbt.get(&NBT_ON.into()), Some(Tag::Byte(1))),
            label: match nbt.get(&NBT_LABEL.into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            },
            moved: false,
            slots: self.turtle.then(|| {
                (0..16)
                    .map(|i| event.entity.items.get(i).cloned().flatten().and_then(|st| turtle_world::to_stack(&*host, &st)))
                    .collect()
            }),
        };
        // A turtle's items live in its body during the tick; its container is emptied first, so a turtle
        // that moves away doesn't spill them where it was (they go with it to its new block).
        if self.turtle {
            let entity = &mut event.entity;
            entity.items = vec![None; 16];
        }
        let Some(now) = server::tick_machine(host, event.pos, &saved, self.turtle) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        // The label is the block's name too (a turtle's menu title). Set or cleared, or a labelled block
        // named otherwise (labelled before 0.1.2, or just moved): name it, live after this tick
        // (`sync_names`) and in its saved data, which is where the name comes back from on load.
        let saved_name = match event.entity.nbt.get(&NBT_NAME.into()) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        };
        let rename = !now.moved && (now.label != saved.label || (now.label.is_some() && saved_name != now.label));
        if rename {
            NAMES.lock().unwrap().push((host.dimension().to_string(), event.pos, now.label.clone()));
        }
        if !rename && !now.moved && now.id == saved.id && now.on == saved.on && now.label == saved.label && now.slots == saved.slots {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        if let (Some(slots), false) = (&now.slots, now.moved) {
            let host: &dyn ServerHost = host;
            let items: Vec<_> = slots.iter().map(|s| s.as_ref().and_then(|s| turtle_world::from_stack(host, s))).collect();
            let entity = &mut event.entity;
            entity.items = items;
        }
        let nbt = &mut event.entity.nbt;
        if let Some(id) = now.id {
            nbt.insert(NBT_ID.into(), Tag::Int(id as i32));
        }
        nbt.insert(NBT_ON.into(), Tag::Byte(i8::from(now.on)));
        if rename {
            match &now.label {
                Some(l) => nbt.insert(NBT_NAME.into(), Tag::String(l.as_str().into())),
                None => nbt.remove(&NBT_NAME.into()),
            };
        }
        match now.label {
            Some(l) => nbt.insert(NBT_LABEL.into(), Tag::String(l.as_str().into())),
            None => nbt.remove(&NBT_LABEL.into()),
        };
    }
}

/// Labels to show as block names, queued by machines' ticks: a block entity can't be named during its
/// own tick (the host has it out), so `server_tick` names them after: (dimension, position, label).
static NAMES: Mutex<Vec<(String, [i32; 3], Option<String>)>> = Mutex::new(Vec::new());

/// Name each queued machine's block after its label (or clear the name), as in CC.
fn sync_names(host: &mut dyn ServerHost) {
    let queued = std::mem::take(&mut *NAMES.lock().unwrap());
    for (dimension, pos, label) in queued {
        let Some(level) = host.level(&dimension) else { continue };
        let Some(entity) = host.block_entity(level, pos) else { continue };
        if entity.name(&*host) != label {
            let _ = entity.set_name(host, label.as_deref());
        }
    }
}

#[derive(Default)]
struct WasmCraft;

#[mod_api::horizon_mod]
impl Hooks for WasmCraft {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = ITEM_KEYS.set((r.item_key(COMPUTER), r.item_key(TURTLE)));
        let _ = FLOPPY_KEY.set(r.item_key(FLOPPY));
        let kind = r.block_entity_type("disk_drive").blocks(&[DISK_DRIVE]).build();
        let _ = r.block_entity_part(&kind, DriveEntity);
        let block = r.block_key(DISK_DRIVE);
        r.block_part(block, DriveBlock);
        r.block_container(
            &block,
            mod_api::ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![0],
                menu: Some("wasmcraft:disk_drive".into()),
                facing: None,
            },
        );
        let kind = r.block_entity_type("computer").blocks(&[COMPUTER]).build();
        let _ = r.block_entity_part(&kind, ComputerEntity { block: COMPUTER, turtle: false });
        let block = r.block_key(COMPUTER);
        r.block_part(block, ComputerBlock);
        let kind = r.block_entity_type("monitor").blocks(&[MONITOR]).build();
        let _ = r.block_entity_part(&kind, MonitorEntity);
        let block = r.block_key(MONITOR);
        r.block_part(block, MonitorBlock);
        let kind = r.block_entity_type("turtle").blocks(&[TURTLE]).build();
        let _ = r.block_entity_part(&kind, ComputerEntity { block: TURTLE, turtle: true });
        let block = r.block_key(TURTLE);
        r.block_part(block, TurtleBlock);
        // A real container: menus, hoppers and other mods' item handling all reach its 16 slots.
        let all: Vec<usize> = (0..16).collect();
        r.block_container(
            &block,
            mod_api::ModContainer {
                slots: 16,
                faces: std::array::from_fn(|_| all.clone()),
                inputs: all.clone(),
                outputs: all,
                menu: Some("wasmcraft:turtle".into()),
                facing: None,
            },
        );

        let mut payloads = r.payload_handlers();
        let mut view = payloads.registrar("1");
        let open = view.play_to_client_typed::<Open>(PayloadId("wasmcraft:open".into()), |open, _| {
            let mut t = client::TERMINAL.lock().unwrap();
            t.computer = Some(open.computer.0 as u32);
            t.title = open.title;
            t.frame = None;
            t.uploaded = None;
            t.in_menu = open.menu.0 == 1;
            t.pending_open = !t.in_menu;
            Ok(())
        });
        let frame = view.play_to_client_typed::<Frame>(PayloadId("wasmcraft:frame".into()), |frame, _| {
            let mut t = client::TERMINAL.lock().unwrap();
            if t.computer == Some(frame.computer.0 as u32) {
                t.frame = Some(frame);
            }
            Ok(())
        });
        let input = view.play_to_server_typed::<protocol::Inputs>(PayloadId("wasmcraft:inputs".into()), |batch, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let uuid = player.uuid();
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            for input in batch.inputs.iter().take(protocol::MAX_INPUTS) {
                server::input(host, uuid, input);
            }
            Ok(())
        });
        let monitor = view.play_to_client_typed::<protocol::MonitorFrame>(PayloadId("wasmcraft:monitor".into()), |frame, _| {
            client::monitor_frame(frame);
            Ok(())
        });
        let _ = MONITOR_FRAME.set(monitor);
        let turtle = view.play_to_client_typed::<protocol::TurtleView>(PayloadId("wasmcraft:turtle".into()), |v, _| {
            client::turtle_view(v);
            Ok(())
        });
        let _ = TURTLE_VIEW.set(turtle);
        let _ = OPEN.set(open);
        let _ = FRAME.set(frame);
        let _ = INPUT.set(input);
    }

    fn items(&self, _: &RegistrationContext, event: &mut mod_api::ItemsEvent<'_>) {
        // A floppy disk: put it in a disk drive and its files are on every computer beside the drive.
        let mut floppy = mod_api::Item::new(FLOPPY, "minecraft:paper");
        floppy.max_stack_size = Some(1);
        event.items.push(floppy);
    }

    fn blocks(&self, _: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        let mut drive = mod_api::Block::new(DISK_DRIVE, "minecraft:white_glazed_terracotta");
        drive.properties.hardness = Some(2.0);
        drive.properties.sounds = Some("minecraft:stone".into());
        event.blocks.push(drive);
        // Glazed terracotta: a plain block that faces the player when placed, with no side effects.
        let mut computer = mod_api::Block::new(COMPUTER, "minecraft:white_glazed_terracotta");
        computer.properties.hardness = Some(2.0);
        computer.properties.explosion_resistance = Some(6.0);
        computer.properties.sounds = Some("minecraft:stone".into());
        computer.properties.push_reaction = Some(mod_api::PushReaction::Immoveable);
        event.blocks.push(computer);
        // A wireless modem: put it beside a computer and it's a `modem` peripheral on that side.
        let mut modem = mod_api::Block::new(WIRELESS_MODEM, "minecraft:white_glazed_terracotta");
        modem.properties.hardness = Some(1.5);
        modem.properties.sounds = Some("minecraft:stone".into());
        modem.properties.light = Some(3);
        event.blocks.push(modem);
        // A monitor: beside a computer it's a screen; several together make a bigger one.
        let mut monitor = mod_api::Block::new(MONITOR, "minecraft:white_glazed_terracotta");
        monitor.properties.hardness = Some(2.0);
        monitor.properties.sounds = Some("minecraft:stone".into());
        monitor.properties.push_reaction = Some(mod_api::PushReaction::Immoveable);
        event.blocks.push(monitor);
        // A turtle: a computer that moves, digs and builds.
        let mut turtle = mod_api::Block::new(TURTLE, "minecraft:white_glazed_terracotta");
        turtle.properties.hardness = Some(2.5);
        turtle.properties.sounds = Some("minecraft:stone".into());
        turtle.properties.push_reaction = Some(mod_api::PushReaction::Immoveable);
        // Drawn by its block entity, so it can slide and turn; and smaller than a block.
        turtle.properties.render_shape = Some(mod_api::RenderShape::EntityblockAnimated);
        turtle.properties.occludes = Some(false);
        event.blocks.push(turtle);
    }

    /// A broken computer or turtle drops as an item that remembers it: placing it again brings back
    /// the same computer (its files, label, and a turtle's fuel and tools).
    fn block_drops(&self, host: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let saved = event.block_entity.and_then(|entity| host.block_entity_data(entity)).and_then(|nbt| {
            let Some(Tag::Int(id)) = nbt.get(&NBT_ID.into()) else { return None };
            let label = match nbt.get(&NBT_LABEL.into()) {
                Some(Tag::String(label)) => Some(label.to_string_lossy()),
                _ => None,
            };
            (*id >= 0).then_some((*id as u32, label))
        });
        server::broken(event.dimension.key().id(), pos);
        let Some((id, label)) = saved.or_else(|| server::drop_data(event.dimension.key().id(), pos)) else {
            return Flow::Continue;
        };
        for drop in event.drops.iter_mut() {
            let Some(&(computer, turtle)) = ITEM_KEYS.get() else { break };
            let key = drop.stack.item();
            if key != turtle && (key != computer || label.is_none()) {
                continue;
            }
            // custom_data, which every client reads; placing it again hands it back (use_item_on_block).
            let mut data = mod_api::Compound::new();
            data.insert(NBT_ID.into(), Tag::Int(id as i32));
            if let Some(l) = &label {
                data.insert(NBT_LABEL.into(), Tag::String(l.as_str().into()));
            }
            let mut patch = mod_api::Compound::new();
            patch.insert("minecraft:custom_data".into(), Tag::Compound(data));
            if let Some(l) = &label {
                patch.insert("minecraft:custom_name".into(), Tag::String(l.as_str().into()));
            }
            let _ = drop.stack.set_components(patch);
        }
        Flow::Continue
    }

    /// A player about to place a computer or turtle that remembers one: the block that appears takes its
    /// ID and label on its first tick.
    fn use_item_on_block(&self, host: mod_api::HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
        let mod_api::HostSide::Server(host) = host else { return Flow::Continue };
        let click = event.click;
        let (Some(stack), Some(&(computer, turtle))) = (click.stack, ITEM_KEYS.get()) else {
            return Flow::Continue;
        };
        if stack.item() != computer && stack.item() != turtle {
            return Flow::Continue;
        }
        let Some(Tag::Compound(data)) = stack.components().and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into())).cloned() else {
            return Flow::Continue;
        };
        // An ID to come back as (a broken one), or only tools (a crafted Mining Turtle and the like).
        let id = match data.get(&NBT_ID.into()) {
            Some(Tag::Int(id)) => Some(*id as u32),
            _ => None,
        };
        let text = |key: &str| match data.get(&key.into()) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        };
        let label = text(NBT_LABEL);
        let tools = (text("Left"), text("Right"));
        if id.is_none() && tools == (None, None) {
            return Flow::Continue;
        }
        let [x, y, z] = click.pos;
        let [fx, fy, fz] = click.hit.face;
        // It lands on the clicked block's face, or in the clicked spot when that's replaceable (grass).
        server::expect_placed(
            host,
            click.dimension.key().id(),
            [[x + fx, y + fy, z + fz], click.pos],
            server::Handover { id, label, tools, carrying: false },
        );
        Flow::Continue
    }

    fn player_logged_in(&self, _: &mut dyn ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {
        server::player_joined(event.player);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        // The hook runs at both ends of a tick; count each tick once, after the computers have run.
        if !matches!(event.phase, mod_api::ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        server::server_tick(host);
        sync_names(host);
    }

    fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        server::stop();
    }

    fn client_resources_reloaded(&self, _: &mut dyn ClientHost, _: &mut mod_api::ClientResourcesReloadedEvent) {
        client::TERMINAL.lock().unwrap().uploaded = None;
    }

    /// Every frame: show the newest image a computer drew.
    fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        client::upload_graphics(host);
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        client::tick_hold(&*host);
        flush_input(host);
        let open = std::mem::take(&mut client::TERMINAL.lock().unwrap().pending_open);
        if open {
            host.mod_screen_open(client::SCREEN);
        }
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(client::SCREEN) {
            client::draw(&mut *event.draw);
        }
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if client::active(host) && client::key_pressed(host, event.key, event.repeat, event.modifiers) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_key_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        if client::active(host) && client::key_released(host, event.key) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if client::active(host) && client::char_typed(host, event.c, event.modifiers) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_closing(&self, host: &dyn ClientHost, _: &mut ScreenClosingEvent<'_>) {
        if client::active(host) {
            client::closed(host);
        }
    }
}
