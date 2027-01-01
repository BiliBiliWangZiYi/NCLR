
use std::{cell::Cell, collections::HashMap, sync::Mutex};

use mod_api::{BreakBlockEvent, Flow, GameMode, ItemStack, LeftClickBlockEvent, LevelRef,
    PlayerDestroyedBlockEvent, ServerHost, ServerTickEvent, ServerTickPhase};

use crate::items::{hammer_tier, held, wear_available};
use crate::logic::{Pos, direction, face_direction, positions};

thread_local! {
    static AREA_BREAK: Cell<bool> = const { Cell::new(false) };
}

struct AreaBreak;

impl Drop for AreaBreak {
    fn drop(&mut self) {
        AREA_BREAK.set(false);
    }
}

struct Swing {
    level: LevelRef,
    slot: usize,
    tool: ItemStack,
    origin: Pos,
    positions: Vec<Pos>,
}

#[derive(Default)]
pub(crate) struct Mining {
    pending: Mutex<HashMap<u128, Swing>>,
    faces: Mutex<HashMap<u128, (LevelRef, Pos, Pos)>>,
    completed: Mutex<Vec<(u128, Swing)>>,
}

impl Mining {
    pub(crate) fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        if let Some(player) = host.players().acting_player()
            && let Some(level) = player.level(host)
        {
            self.faces.lock().unwrap().insert(player.uuid(), (level, event.pos, event.face));
        }
        Flow::Continue
    }

    pub(crate) fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>, allow_breaking: bool) -> Flow {
        if AREA_BREAK.get() {
            return Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else { return Flow::Continue };
        self.pending.lock().unwrap().remove(&player.uuid());
        let face = self.faces.lock().unwrap().remove(&player.uuid());
        if player.game_mode(host) != Some(GameMode::Survival) {
            return Flow::Continue;
        }
        let Some(slot) = player.selected_slot(host) else { return Flow::Continue };
        let Some(tool) = held(host, player, slot) else { return Flow::Continue };
        let Some((radius, depth)) = hammer_tier(&tool.item().id(host)) else { return Flow::Continue };
        if wear_available(host, &tool, allow_breaking) == 0 {
            return Flow::Cancel;
        }
        if player.entity().is_crouching(host) != Some(false)
            || host.block_in_tag(event.state.block(), "minecraft:mineable/pickaxe") != Some(true)
            || player.has_correct_tool_for_drops(host, event.state) != Some(true)
        {
            return Flow::Continue;
        }
        let Some(level) = player.level(host) else { return Flow::Continue };
        let approach = face
            .filter(|(clicked_level, pos, _)| *clicked_level == level && *pos == event.pos)
            .and_then(|(_, _, face)| face_direction(face))
            .or_else(|| player.entity().rotation(host).map(direction));
        let Some((axis, sign)) = approach else { return Flow::Continue };
        let swing = Swing {
            level, slot, tool, origin: event.pos,
            positions: positions(event.pos, axis, sign, radius, depth),
        };
        self.pending.lock().unwrap().insert(player.uuid(), swing);
        Flow::Continue
    }

    pub(crate) fn player_destroyed_block(&self, host: &mut dyn ServerHost, event: &mut PlayerDestroyedBlockEvent) {
        if AREA_BREAK.get() {
            return;
        }
        let Some(player) = host.players().acting_player() else { return };
        let swing = self.pending.lock().unwrap().remove(&player.uuid());
        if let Some(swing) = swing
            && swing.origin == event.pos
        {
            self.completed.lock().unwrap().push((player.uuid(), swing));
        }
    }

    pub(crate) fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>, allow_breaking: bool) {
        if !matches!(event.phase, ServerTickPhase::ServerTickEnd { world_running: true }) {
            return;
        }
        self.pending.lock().unwrap().clear();
        let completed = std::mem::take(&mut *self.completed.lock().unwrap());
        for (uuid, swing) in completed {
            let Some(player) = host.player(uuid) else { continue };
            if player.level(host) != Some(swing.level)
                || player.game_mode(host) != Some(GameMode::Survival)
                || player.selected_slot(host) != Some(swing.slot)
                || player.entity().is_crouching(host) != Some(false)
            {
                continue;
            }
            AREA_BREAK.set(true);
            let _guard = AreaBreak;
            for pos in swing.positions {
                let Some(tool) = held(host, player, swing.slot) else { break };
                let mut expected = swing.tool.clone();
                expected.copy_component_from(&tool, "minecraft:damage");
                if player.selected_slot(host) != Some(swing.slot)
                    || expected != tool || wear_available(host, &tool, allow_breaking) == 0
                {
                    break;
                }
                let Some(state) = swing.level.block_state(host, pos) else { continue };
                if host.block_in_tag(state.block(), "minecraft:mineable/pickaxe") == Some(true)
                    && host.state_fluid_state(state).is_some_and(|fluid| fluid.is_empty())
                    && host.block_entity(swing.level, pos).is_none()
                    && player.has_correct_tool_for_drops(host, state) == Some(true)
                {
                    player.destroy_block(host, pos, false);
                }
            }
        }
    }

    pub(crate) fn clear(&self) {
        self.faces.lock().unwrap().clear();
        self.pending.lock().unwrap().clear();
        self.completed.lock().unwrap().clear();
    }
}
