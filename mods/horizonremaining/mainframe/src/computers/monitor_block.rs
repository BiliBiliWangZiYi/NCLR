// From wasmCraft 0.3.1 (Copyright 2026 botbehavior, Apache-2.0), changed for Mainframe: see NOTICE.
//! The monitor's block.

use super::*;

/// A monitor: right-click to touch its screen.
pub(super) struct MonitorBlock;

#[mod_api::horizon_part]
impl BlockPart for MonitorBlock {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        server::touch_monitor(host, event.click.player, event.click.pos, event.click.hit.point).then_some(InteractionResult::Success)
    }
}

/// A monitor's block entity: it says where the monitor is each tick, and draws its screen.
pub(super) struct MonitorEntity;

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
        client::draw_monitor(host, &mut *event.draw, event.pos);
    }
}

/// The block, and what it shows.
pub(super) fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("monitor").blocks(&[MONITOR]).build();
    let _ = r.block_entity_part(&kind, MonitorEntity);
    let block = r.block_key(MONITOR);
    r.block_part(block, MonitorBlock);
}
