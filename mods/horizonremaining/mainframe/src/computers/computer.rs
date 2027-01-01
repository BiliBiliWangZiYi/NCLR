// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The blocks of computers and turtles, and what they keep.

use super::*;

/// The computer block: right-click to use it.
pub(super) struct ComputerBlock;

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
        server::use_computer(host, event.click.pos, event.click.player, false).map(|_| InteractionResult::Success)
    }
}

/// A computer's or turtle's block entity: it keeps the computer's ID, and its tick runs the machine.
pub(super) struct ComputerEntity {
    pub(super) block: &'static str,
    pub(super) turtle: bool,
}

#[mod_api::horizon_part]
impl BlockPart for ComputerEntity {}

/// Open a turtle's menu (its terminal, its slots and yours) for the clicking player.
pub(super) fn open_turtle(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    if server::use_computer(host, click.pos, click.player, true) == Some(false) {
        return Some(InteractionResult::Success);
    }
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, click.pos)?;
    let player = host.player(click.player)?;
    player.open_menu(host, entity).ok()?.then_some(InteractionResult::Success)
}

/// The turtle block: right-click opens it.
pub(super) struct TurtleBlock;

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
pub(super) const NBT_ON: &str = "On";
/// The turtle that is moving to this block: see [`coming`].
pub(super) const NBT_COMING: &str = "Coming";
/// The block's custom name, as the game saves it (`Nameable`).
pub(super) const NBT_NAME: &str = "CustomName";

/// What the block a turtle moves to keeps until its first tick there.
pub(crate) fn coming(id: u32, on: bool, label: Option<&str>) -> mod_api::Compound {
    let mut nbt = mod_api::Compound::new();
    nbt.insert(NBT_COMING.into(), Tag::Int(id as i32));
    nbt.insert(NBT_ON.into(), Tag::Byte(i8::from(on)));
    if let Some(label) = label {
        nbt.insert(NBT_LABEL.into(), Tag::String(label.into()));
    }
    nbt
}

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
            coming: match nbt.get(&NBT_COMING.into()) {
                Some(Tag::Int(id)) if *id >= 0 => Some(*id as u32),
                _ => None,
            },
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
        nbt.remove(&NBT_COMING.into());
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
pub(super) static NAMES: Mutex<Vec<(String, [i32; 3], Option<String>)>> = Mutex::new(Vec::new());

/// Name each queued machine's block after its label (or clear the name), as in CC.
pub(super) fn sync_names(host: &mut dyn ServerHost) {
    let queued = std::mem::take(&mut *NAMES.lock().unwrap());
    for (dimension, pos, label) in queued {
        let Some(level) = host.level(&dimension) else { continue };
        let Some(entity) = host.block_entity(level, pos) else { continue };
        if entity.name(&*host) != label {
            let _ = entity.set_name(host, label.as_deref());
        }
    }
}

/// The computer and the turtle: their blocks, and what runs them.
pub(super) fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("computer").blocks(&[COMPUTER]).build();
    let _ = r.block_entity_part(&kind, ComputerEntity { block: COMPUTER, turtle: false });
    let block = r.block_key(COMPUTER);
    r.block_part(block, ComputerBlock);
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
            menu: Some("mainframe:turtle".into()),
            facing: None,
        },
    );
}
