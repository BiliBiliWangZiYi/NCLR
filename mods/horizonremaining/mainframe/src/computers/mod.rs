// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The computers themselves, from wasmCraft: each a sandboxed WebAssembly machine.
//!
//! The machine itself (`machine`) knows nothing of the game; this crate is the glue: the
//! computer block and its block entity, the server's registry of running machines, and the terminal
//! screen on the client.

pub mod abi;
pub mod addon;
mod client;
mod computer;
mod drive;
mod items;
mod keys;
mod monitor;
mod monitor_block;
mod peripheral;
pub mod machine;
mod protocol;
mod server;
mod turtle_world;
mod wire;

use std::sync::{Mutex, OnceLock};

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockSignalEvent, IsSignalSourceEvent, LevelHost, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart,
    BlocksEvent, BlockDropsEvent, ClientHost, UseItemOnEvent, ScreenEvent, ScreenDrawEvent, ClientTickPreEvent, RenderFramePreEvent, Flow, Host, InteractionResult, PayloadId,
    Registrar, RegistrationContext, ScreenCharTypedPreEvent, ScreenClosingEvent, ScreenKeyPressedPreEvent,
    ScreenKeyReleasedPreEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseButtonReleasedPreEvent,
    ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, ServerHost, ServerStoppingEvent, ServerTickEvent,
    Tag, ToClient, ToServer, UseWithoutItemEvent,
};

use computer::sync_names;
use protocol::{Frame, Input, Open};
use wire::flush_input;

pub(crate) use computer::coming;
pub(crate) use wire::{send_frame, send_monitor, send_open, send_turtle};

pub const COMPUTER: &str = "mainframe:computer";
pub const WIRELESS_MODEM: &str = "mainframe:wireless_modem";
pub const TURTLE: &str = "mainframe:turtle";
pub const MONITOR: &str = "mainframe:monitor";
pub const DISK_DRIVE: &str = "mainframe:disk_drive";
pub const FLOPPY: &str = "mainframe:floppy_disk";

/// Our items, to recognise them in drops: (computer, turtle).
static ITEM_KEYS: OnceLock<(mod_api::ItemKey, mod_api::ItemKey)> = OnceLock::new();
static FLOPPY_KEY: OnceLock<mod_api::ItemKey> = OnceLock::new();

const NBT_ID: &str = "ComputerId";
const NBT_LABEL: &str = "Label";

/// Holds the chunks of turtles with a chunk anchor.
pub(crate) static ANCHORS: std::sync::OnceLock<mod_api::TicketController> = std::sync::OnceLock::new();

#[derive(Default)]
pub struct Computers;

// Called by the mod's own hooks, in src/lib.rs.
impl Computers {
    pub fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let _ = ITEM_KEYS.set((r.item_key(COMPUTER), r.item_key(TURTLE)));
        let _ = FLOPPY_KEY.set(r.item_key(FLOPPY));
        let _ = ANCHORS.set(r.register_ticket_controller("anchors", true));
        drive::register(r);
        computer::register(r);
        monitor_block::register(r);
        wire::register(r);
    }

    pub fn items(&self, _: &RegistrationContext, event: &mut mod_api::ItemsEvent<'_>) {
        // A floppy disk: put it in a disk drive and its files are on every computer beside the drive.
        let mut floppy = mod_api::Item::new(FLOPPY, "minecraft:paper");
        floppy.max_stack_size = Some(1);
        event.items.push(floppy);
        // What goes inside a turtle: a processor makes it faster, and an anchor keeps its chunk loaded.
        for id in [machine::turtle::DIAMOND_PROCESSOR, machine::turtle::NETHERITE_PROCESSOR, machine::turtle::CHUNK_ANCHOR] {
            let mut upgrade = mod_api::Item::new(id, "minecraft:paper");
            upgrade.max_stack_size = Some(16);
            event.items.push(upgrade);
        }
    }

    pub fn blocks(&self, _: &RegistrationContext, event: &mut BlocksEvent<'_>) {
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
    pub fn block_drops(&self, host: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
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
    pub fn use_item_on_block(&self, host: mod_api::HostSide, event: &mut mod_api::UseItemOnBlockEvent<'_>) -> Flow {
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

    pub fn player_logged_in(&self, _: &mut dyn ServerHost, event: &mut mod_api::PlayerLoggedInEvent<'_>) {
        server::player_joined(event.player);
    }

    pub fn validate_tickets(&self, host: &mut dyn ServerHost, event: &mut mod_api::ValidateTicketsEvent<'_>) {
        if ANCHORS.get() == Some(&event.controller) {
            server::validate_tickets(&*host, event.dimension, event.validation);
        }
    }

    pub fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        // The hook runs at both ends of a tick; count each tick once, after the computers have run.
        if !matches!(event.phase, mod_api::ServerTickPhase::ServerTickEnd { .. }) {
            return;
        }
        server::server_tick(host);
        sync_names(host);
    }

    pub fn server_stopping(&self, _: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        server::stop();
    }

    pub fn client_resources_reloaded(&self, _: &mut dyn ClientHost, _: &mut mod_api::ClientResourcesReloadedEvent) {
        client::TERMINAL.lock().unwrap().uploaded = None;
    }

    /// Every frame: show the newest image a computer drew.
    pub fn render_frame_pre(&self, host: &mut dyn ClientHost, _: &mut RenderFramePreEvent) {
        client::turtles_frame();
        client::upload_graphics(host);
    }

    pub fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        client::tick_hold(&*host);
        flush_input(host);
        let open = std::mem::take(&mut client::TERMINAL.lock().unwrap().pending_open);
        if open {
            host.mod_screen_open(client::SCREEN);
        }
    }

    pub fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() == Some(client::SCREEN) {
            client::draw(host, &mut *event.draw);
        }
    }

    pub fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        client::mouse(host, addon::Mouse::Down { at: event.screen.mouse, button: event.button })
    }

    pub fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        client::mouse(host, addon::Mouse::Up { at: event.screen.mouse, button: event.button })
    }

    pub fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        client::mouse(host, addon::Mouse::Drag { at: event.screen.mouse, button: event.button })
    }

    pub fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        client::mouse(host, addon::Mouse::Scroll { at: event.screen.mouse, by: event.scroll[1] })
    }

    pub fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if client::active(host) && client::key_pressed(host, event.key, event.repeat, event.modifiers) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    pub fn screen_key_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyReleasedPreEvent<'_>) -> Flow {
        if client::active(host) && client::key_released(host, event.key) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    pub fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if client::active(host) && client::char_typed(host, event.c, event.modifiers) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    pub fn screen_closing(&self, host: &dyn ClientHost, _: &mut ScreenClosingEvent<'_>) {
        if client::active(host) {
            client::closed(host);
        }
    }
}
