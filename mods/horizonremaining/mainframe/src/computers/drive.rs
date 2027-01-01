// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The disk drive's block.

use super::*;

/// A disk drive: right-click to put a disk in or take it out.
pub(super) struct DriveBlock;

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
pub(super) fn open_menu_at(host: &mut dyn ServerHost, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
    let level = host.level(host.dimension())?;
    let entity = host.block_entity(level, click.pos)?;
    let player = host.player(click.player)?;
    player.open_menu(host, entity).ok()?.then_some(InteractionResult::Success)
}

/// A disk drive's block entity: it gives new floppies an ID, and does what computers ask of the disk.
pub(super) struct DriveEntity;

#[mod_api::horizon_part]
impl BlockPart for DriveEntity {}

pub(super) const NBT_DISK_ID: &str = "DiskId";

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
        // The first write to a new drive doesn't reach a menu that's already open, and its disk seemed to vanish: write once
        // before anybody opens it.
        let first = event.entity.nbt.insert("Ready".into(), Tag::Int(1)).is_none();
        if first && event.entity.items.is_empty() {
            event.entity.items = vec![None];
        }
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
            if !first {
                *event.reply = BlockEntityTickReply::Unchanged;
            }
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

/// The block, its menu and its one slot.
pub(super) fn register(r: &mut dyn Registrar) {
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
            menu: Some("mainframe:disk_drive".into()),
            facing: None,
        },
    );
}
