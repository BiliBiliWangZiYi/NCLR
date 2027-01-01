//! Horizon port of Macaw's Bridges (`mcwbridges`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Generated block/item catalog lives in `catalog.rs` (kept in sync by `tools/build_content.py`).
//! Horizon host glue and `BlockPart` implementations live here and in `game.rs`.

pub mod catalog;
mod game;
pub mod rules;

use mod_api::*;
use rules::{
    BlockKind, BridgeConnection, Dir, RailAction, RopeConnection, StairConnection,
};

const COMMANDS: &[&str] = &[
    "mcwbridges status",
    "mcwbridges count",
];

#[inline]
fn bp(p: BlockPos) -> [i32; 3] {
    [p.x, p.y, p.z]
}

// ---------------------------------------------------------------------------
// Bridge_Block / Log_Bridge / Iron_Bridge
// ---------------------------------------------------------------------------

struct BridgePart {
    kind: BlockKind,
}

#[mod_api::horizon_part]
impl BlockPart for BridgePart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let pos = bp(event.context.pos);
        // Upstream Bridge_Block.getStateForPlacement refuses stacking directly on another Bridge_Block
        let below_kind = game::block_id_at(level, [pos[0], pos[1] - 1, pos[2]])
            .and_then(catalog::find_block)
            .map(|b| b.kind);
        if rules::placement_blocked_by_below(self.kind, below_kind) {
            return Some(None);
        }
        let block_id = level.state_block(event.state)?;
        let (n, e, s, w) = game::same_block_neighbors(level, pos, block_id);
        let conn = BridgeConnection::from_neighbors(n, e, s, w);
        level
            .state_with_property(event.state, "connection", conn.as_str())
            .map(Some)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        // Upstream Bridge_Block.updateShape only recalculates on horizontal Bridge_Block neighbors,
        // preserving pliers-customized shapes when unrelated blocks change next to them.
        let neighbor_kind = level
            .state_block(event.neighbour)
            .and_then(catalog::find_block)
            .map(|b| b.kind);
        if !rules::bridge_should_update(game::is_horizontal_dir(event.direction), neighbor_kind) {
            return None;
        }
        let block_id = level.state_block(event.state)?;
        let (n, e, s, w) = game::same_block_neighbors(level, bp(event.pos), block_id);
        let conn = BridgeConnection::from_neighbors(n, e, s, w);
        level.state_with_property(event.state, "connection", conn.as_str())
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        let held_id = game::item_id(host, stack);
        let pos = event.click.pos;
        let dim = host.dimension();
        let level = host.level(dim)?;

        // Pliers or shears cycle connection state
        if rules::is_pliers_or_shears(&held_id) {
            let cur = host
                .block_state_string(event.state)
                .and_then(|s| parse_prop(&s, "connection"))
                .and_then(|v| BridgeConnection::parse(&v))
                .unwrap_or(BridgeConnection::Base);
            let next = cur.cycle();
            if host.set_block_property(pos, "connection", next.as_str()) {
                return Some(InteractionResult::Success);
            }
            return Some(InteractionResult::Fail);
        }

        // Right-click with the same bridge item auto-extends forward 1 block
        let cur_block = block_name_from_state(host, event.state)?;
        if held_id == cur_block {
            let pdir = game::player_dir(host, event.click.player);
            let target = rules::bridge_extension_pos(pos, pdir);
            if game::is_air(host, level, target) {
                let (n, e, s, w) =
                    game::same_block_neighbors_server(host, level, target, &cur_block);
                let conn = BridgeConnection::from_neighbors(n, e, s, w);
                let state_str = format!("{}[connection={}]", cur_block, conn.as_str());
                if game::set_block(host, level, target, &state_str) {
                    game::consume_one(host, event.click.player, event.click.hand);
                    game::play_block_sound(host, level, pos, self.kind.extension_sound());
                    return Some(InteractionResult::Success);
                }
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Bridge_Block_Rope / Bamboo_Bridge
// ---------------------------------------------------------------------------

struct RopePart {
    kind: BlockKind,
}

#[mod_api::horizon_part]
impl BlockPart for RopePart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let pos = bp(event.context.pos);
        // Upstream refuses placing a rope bridge directly on top of another rope bridge
        let below_id = game::block_id_at(level, [pos[0], pos[1] - 1, pos[2]]);
        if below_id
            .and_then(catalog::find_block)
            .is_some_and(|b| b.kind.is_rope_family())
        {
            return Some(None);
        }
        let block_id = level.state_block(event.state)?;
        let (n, e, s, w) = game::same_block_neighbors(level, pos, block_id);
        let conn = RopeConnection::from_neighbors(n, e, s, w);
        let facing = Dir::from_yaw(event.context.yaw).to_axis_td();
        let st = level.state_with_property(event.state, "connection", conn.as_str())?;
        level
            .state_with_property(st, "facing", facing.as_str())
            .map(Some)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let cur = level
            .state_property(event.state, "connection")
            .and_then(RopeConnection::parse)
            .unwrap_or(RopeConnection::Base);
        if cur.is_locked() {
            return Some(event.state);
        }
        let block_id = level.state_block(event.state)?;
        let (n, e, s, w) = game::same_block_neighbors(level, bp(event.pos), block_id);
        let conn = RopeConnection::from_neighbors(n, e, s, w);
        level.state_with_property(event.state, "connection", conn.as_str())
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        let held_id = game::item_id(host, stack);
        let pos = event.click.pos;
        let dim = host.dimension();
        let level = host.level(dim)?;

        // Pliers or shears step through the rope bridge's exact toggle table
        if rules::is_pliers_or_shears(&held_id) {
            let cur = host
                .block_state_string(event.state)
                .and_then(|s| parse_prop(&s, "connection"))
                .and_then(|v| RopeConnection::parse(&v))
                .unwrap_or(RopeConnection::Base);
            let next = cur.pliers_toggle();
            if host.set_block_property(pos, "connection", next.as_str()) {
                return Some(InteractionResult::Success);
            }
            return Some(InteractionResult::Fail);
        }

        // Right-click with same rope bridge extends forward 1 block
        let cur_block = block_name_from_state(host, event.state)?;
        if held_id == cur_block {
            let pdir = game::player_dir(host, event.click.player);
            let facing_td = pdir.to_axis_td();
            let target = rules::bridge_extension_pos(pos, pdir);
            if game::is_air(host, level, target) {
                let (n, e, s, w) =
                    game::same_block_neighbors_server(host, level, target, &cur_block);
                let conn = RopeConnection::from_neighbors(n, e, s, w);
                let state_str = format!(
                    "{}[connection={},facing={}]",
                    cur_block,
                    conn.as_str(),
                    facing_td.as_str()
                );
                if game::set_block(host, level, target, &state_str) {
                    game::consume_one(host, event.click.player, event.click.hand);
                    game::play_block_sound(host, level, pos, self.kind.extension_sound());
                    return Some(InteractionResult::Success);
                }
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Bridge_Stairs
// ---------------------------------------------------------------------------

struct StairPart;

#[mod_api::horizon_part]
impl BlockPart for StairPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let pos = bp(event.context.pos);
        // Upstream refuses placing bridge stairs directly on top of another bridge stair
        let below_id = game::block_id_at(level, [pos[0], pos[1] - 1, pos[2]]);
        if below_id
            .and_then(catalog::find_block)
            .is_some_and(|b| b.kind == BlockKind::Stair)
        {
            return Some(None);
        }
        let block_id = level.state_block(event.state)?;
        let facing = rules::clockwise_placement_facing(Dir::from_yaw(event.context.yaw));
        let (n, e, s, w) = game::same_block_neighbors(level, pos, block_id);
        let conn = StairConnection::from_neighbors(facing, n, e, s, w);
        let st = level.state_with_property(event.state, "facing", facing.as_str())?;
        level
            .state_with_property(st, "connection", conn.as_str())
            .map(Some)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let block_id = level.state_block(event.state)?;
        let facing = level
            .state_property(event.state, "facing")
            .and_then(Dir::parse)
            .unwrap_or(Dir::North);
        let (n, e, s, w) = game::same_block_neighbors(level, bp(event.pos), block_id);
        let conn = StairConnection::from_neighbors(facing, n, e, s, w);
        level.state_with_property(event.state, "connection", conn.as_str())
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        let held_id = game::item_id(host, stack);
        let cur_block = block_name_from_state(host, event.state)?;
        if held_id != cur_block {
            return None;
        }
        let pos = event.click.pos;
        let dim = host.dimension();
        let level = host.level(dim)?;
        let pdir = game::player_dir(host, event.click.player);
        let stair_facing = host
            .block_state_string(event.state)
            .and_then(|s| parse_prop(&s, "facing"))
            .and_then(|v| Dir::parse(&v))
            .unwrap_or(Dir::North);
        let target = rules::stair_extension_pos(pos, pdir);
        if game::is_air(host, level, target) {
            let (n, e, s, w) =
                game::same_block_neighbors_server(host, level, target, &cur_block);
            let conn = StairConnection::from_neighbors(stair_facing, n, e, s, w);
            let state_str = format!(
                "{}[connection={},facing={}]",
                cur_block,
                conn.as_str(),
                stair_facing.as_str()
            );
            if game::set_block(host, level, target, &state_str) {
                game::consume_one(host, event.click.player, event.click.hand);
                game::play_block_sound(host, level, pos, BlockKind::Stair.extension_sound());
                return Some(InteractionResult::Success);
            }
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Rail_Bridge
// ---------------------------------------------------------------------------

struct RailPart;

#[mod_api::horizon_part]
impl BlockPart for RailPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = rules::clockwise_placement_facing(Dir::from_yaw(event.context.yaw));
        level
            .state_with_property(event.state, "facing", facing.as_str())
            .map(Some)
    }

    fn is_signal_source(&self, level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        if level.state_property(event.state, "powered") == Some("true") {
            event.source = true;
        }
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let powered = level.state_property(event.state, "powered") == Some("true");
        let sig = rules::rail_signal(powered);
        if sig > 0 {
            event.signal = sig;
        }
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let powered = host
            .block_state_string(event.state)
            .and_then(|s| parse_prop(&s, "powered"))
            .is_some_and(|v| v == "true");
        let held = event.click.stack.map(|s| game::item_id(host, s));
        match rules::rail_interact(powered, held.as_deref()) {
            RailAction::PowerOn => {
                if host.set_block_property(event.click.pos, "powered", "true") {
                    game::consume_one(host, event.click.player, event.click.hand);
                    return Some(InteractionResult::Consume);
                }
                None
            }
            RailAction::PowerOffDropTorch => {
                if host.set_block_property(event.click.pos, "powered", "false") {
                    let dim = host.dimension();
                    game::drop_item_at(host, dim, event.click.pos, rules::REDSTONE_TORCH_ITEM_ID);
                    return Some(InteractionResult::Consume);
                }
                None
            }
            RailAction::Pass => None,
        }
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let powered = host
            .block_state_string(event.state)
            .and_then(|s| parse_prop(&s, "powered"))
            .is_some_and(|v| v == "true");
        if rules::rail_interact(powered, None) == RailAction::PowerOffDropTorch
            && host.set_block_property(event.click.pos, "powered", "false")
        {
            let dim = host.dimension();
            game::drop_item_at(host, dim, event.click.pos, rules::REDSTONE_TORCH_ITEM_ID);
            return Some(InteractionResult::Consume);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Bridge_Support (Piers)
// ---------------------------------------------------------------------------

struct PierPart;

#[mod_api::horizon_part]
impl BlockPart for PierPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let water = game::is_water_fluid(level, &event.fluid);
        level
            .state_with_property(event.state, "waterlogged", if water { "true" } else { "false" })
            .map(Some)
    }

    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let stack = event.click.stack?;
        let held_id = game::item_id(host, stack);
        let cur_block = block_name_from_state(host, event.state)?;
        if held_id != cur_block {
            return None;
        }
        let pos = event.click.pos;
        let dim = host.dimension();
        let level = host.level(dim)?;
        let (min_y, height) = level.height(host).unwrap_or((-64, 384));
        let max_y = min_y + height;
        let target_y = rules::next_pier_y(pos[1], max_y, |y| {
            let Some(st) = level.block_state(host, [pos[0], y, pos[2]]) else {
                return false;
            };
            block_name_from_state(host, st).as_deref() == Some(cur_block.as_str())
        })?;
        let target = [pos[0], target_y, pos[2]];
        if game::is_air(host, level, target) && game::set_block(host, level, target, &cur_block) {
            game::consume_one(host, event.click.player, event.click.hand);
            game::play_block_sound(host, level, pos, BlockKind::Pier.extension_sound());
            return Some(InteractionResult::Success);
        }
        None
    }
}

// ---------------------------------------------------------------------------
// Bridge_Torch / Bridge_Lantern
// ---------------------------------------------------------------------------

struct LightPart;

#[mod_api::horizon_part]
impl BlockPart for LightPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let pos = bp(event.context.pos);
        let below_pos = [pos[0], pos[1] - 1, pos[2]];
        let below_state = level.block_state(below_pos);
        let below_id = below_state.and_then(|st| level.state_block(st));
        let below_kind = below_id.and_then(catalog::find_block).map(|b| b.kind);

        let (facing, light_state) = match (below_kind, below_state) {
            (Some(k), Some(bs)) if k.is_bridge_family() => {
                let conn = level
                    .state_property(bs, "connection")
                    .and_then(BridgeConnection::parse)
                    .unwrap_or(BridgeConnection::Base);
                let f = rules::light_facing_for_bridge(conn)?;
                (f, rules::light_state_for_support(k))
            }
            (Some(k), Some(bs)) if k.is_rope_family() => {
                let conn = level
                    .state_property(bs, "connection")
                    .and_then(RopeConnection::parse)
                    .unwrap_or(RopeConnection::Base);
                let f = rules::light_facing_for_rope(conn)?;
                (f, rules::light_state_for_support(k))
            }
            (Some(BlockKind::Stair), Some(bs)) => {
                let conn = level
                    .state_property(bs, "connection")
                    .and_then(StairConnection::parse)
                    .unwrap_or(StairConnection::Base);
                let sf = level
                    .state_property(bs, "facing")
                    .and_then(Dir::parse)
                    .unwrap_or(Dir::North);
                let f = rules::light_facing_for_stair(conn, sf)?;
                (f, rules::light_state_for_support(BlockKind::Stair))
            }
            _ => {
                let f = rules::clockwise_placement_facing(Dir::from_yaw(event.context.yaw));
                (f, rules::LightState::Bridge)
            }
        };

        let st = level.state_with_property(event.state, "facing", facing.as_str())?;
        level
            .state_with_property(st, "lightstate", light_state.as_str())
            .map(Some)
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        if event.direction != Direction::Down {
            return None;
        }
        let below_is_air = level.state_block(event.neighbour) == Some("minecraft:air");
        let below_kind = level
            .state_block(event.neighbour)
            .and_then(catalog::find_block)
            .map(|b| b.kind);
        match rules::light_update_down(below_is_air, below_kind) {
            rules::LightUpdateAction::Break => level.block_state_id("minecraft:air"),
            rules::LightUpdateAction::SetLightState(ls) => {
                level.state_with_property(event.state, "lightstate", ls.as_str())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Small pure-string helpers for ServerHost state strings
// ---------------------------------------------------------------------------

fn block_name_from_state(host: &dyn Host, state: BlockState) -> Option<String> {
    let full = host.block_state_string(state)?;
    Some(full.split('[').next().unwrap_or(&full).to_string())
}

fn parse_prop(state_str: &str, key: &str) -> Option<String> {
    let props = state_str.split_once('[')?.1.strip_suffix(']')?;
    for kv in props.split(',') {
        if let Some((k, v)) = kv.split_once('=') {
            if k == key {
                return Some(v.to_string());
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Mod Entry Point
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct Mcwbridges;

#[mod_api::horizon_mod]
impl Hooks for Mcwbridges {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        for entry in catalog::ALL_BLOCKS {
            let full_id = format!("{}:{}", rules::MOD_ID, entry.id);
            let key = r.block_key(&full_id);
            match entry.kind {
                BlockKind::Bridge | BlockKind::LogBridge | BlockKind::IronBridge => {
                    r.block_part(key, BridgePart { kind: entry.kind });
                }
                BlockKind::RopeBridge | BlockKind::BambooBridge => {
                    r.block_part(key, RopePart { kind: entry.kind });
                }
                BlockKind::Stair => {
                    r.block_part(key, StairPart);
                }
                BlockKind::Rail => {
                    r.block_part(key, RailPart);
                }
                BlockKind::Pier => {
                    r.block_part(key, PierPart);
                }
                BlockKind::Light => {
                    r.block_part(key, LightPart);
                }
            }
        }
    }

    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        // Powered rail bridge drops its attached redstone torch when broken
        let Some(full) = host.block_state_string(event.state) else {
            return Flow::Continue;
        };
        let block_id = full.split('[').next().unwrap_or(&full);
        if catalog::find_block(block_id).is_some_and(|b| b.kind == BlockKind::Rail)
            && parse_prop(&full, "powered").as_deref() == Some("true")
        {
            let dim = host.dimension();
            game::drop_item_at(host, dim, event.pos, rules::REDSTONE_TORCH_ITEM_ID);
        }
        Flow::Continue
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        let fuel_count = catalog::ALL_BLOCKS.iter().filter(|b| b.is_fuel).count();
        match words.as_slice() {
            ["mcwbridges", "status"] => {
                let msg = rules::status_summary(catalog::ALL_BLOCKS.len(), fuel_count);
                let _ = host.commands().feedback(Text::literal(msg));
                Flow::Cancel
            }
            ["mcwbridges", "count"] => {
                let msg = format!(
                    "mcwbridges: {} blocks, 1 tool ({}), {} furnace-fuel items",
                    catalog::ALL_BLOCKS.len(),
                    catalog::PLIERS_ID,
                    fuel_count
                );
                let _ = host.commands().feedback(Text::literal(msg));
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        let id = game::item_id(host, event.stack);
        let Some(bare) = id.strip_prefix("mcwbridges:") else {
            return;
        };
        if bare == catalog::PLIERS_ID {
            event.lines.push((
                Text::literal("Right-click bridges to toggle railing and end shapes"),
                0xAAAAAA,
            ));
        } else if let Some(entry) = catalog::find_block(bare) {
            match entry.kind {
                BlockKind::Light => {
                    event.lines.push((
                        Text::literal("Place on bridge or stair railings for light (level 15)"),
                        0xAAAAAA,
                    ));
                }
                BlockKind::Bridge
                | BlockKind::LogBridge
                | BlockKind::IronBridge
                | BlockKind::RopeBridge
                | BlockKind::BambooBridge => {
                    event.lines.push((
                        Text::literal("Right-click with same bridge to extend forward"),
                        0xAAAAAA,
                    ));
                }
                BlockKind::Rail => {
                    event.lines.push((
                        Text::literal("Right-click with a redstone torch to power (signal 10)"),
                        0xAAAAAA,
                    ));
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_all_145_blocks_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("mcwbridges", Box::new(Mcwbridges))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert_eq!(catalog::ALL_BLOCKS.len(), 145);
            assert_eq!(catalog::ALL_BLOCKS.iter().filter(|b| b.is_fuel).count(), 69);
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert!(catalog::find_block("mcwbridges:iron_bridge").is_some());
            assert!(catalog::find_block("rope_oak_bridge").is_some());
            assert!(catalog::find_block("bridge_torch").is_some());
            assert!(catalog::find_block("bridge_lantern").is_some());
            assert!(catalog::find_block("oak_rail_bridge").is_some());
            assert!(catalog::find_block("stone_bridge_pier").is_some());
            assert!(catalog::find_block("oak_log_bridge_stair").is_some());
            assert!(catalog::find_block("does_not_exist").is_none());
        });
    }

    #[test]
    fn parse_prop_handles_horizon_state_strings() {
        let s = "mcwbridges:oak_rail_bridge[facing=east,powered=true]";
        assert_eq!(parse_prop(s, "facing").as_deref(), Some("east"));
        assert_eq!(parse_prop(s, "powered").as_deref(), Some("true"));
        assert_eq!(parse_prop(s, "missing"), None);
        assert_eq!(parse_prop("mcwbridges:iron_bridge_pier", "waterlogged"), None);
    }

    #[test]
    fn mod_commands_register_and_execute_on_fake_host() {
        let m = Mcwbridges;
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mut reg = RegisterCommandsEvent { commands: &mut cmds };
        m.register_commands(&mut host, &mut reg);
        assert_eq!(cmds.len(), 2);

        let src = CommandSource::Console {
            permission: PermissionLevel::Owners,
        };
        let dim = DimensionKey::OVERWORLD;

        let cmd_status = CommandInvocation::new(
            vec!["mcwbridges".into(), "status".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let mut ev = RunModCommandEvent {
            source: &src,
            command: &cmd_status,
            cancelled: false,
        };
        assert_eq!(m.run_mod_command(&mut host, &mut ev), Flow::Cancel);

        let cmd_count = CommandInvocation::new(
            vec!["mcwbridges".into(), "count".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let mut ev_count = RunModCommandEvent {
            source: &src,
            command: &cmd_count,
            cancelled: false,
        };
        assert_eq!(m.run_mod_command(&mut host, &mut ev_count), Flow::Cancel);

        let cmd_other = CommandInvocation::new(
            vec!["other".into(), "status".into()],
            vec![],
            dim,
            [0.0, 64.0, 0.0],
        );
        let mut ev_other = RunModCommandEvent {
            source: &src,
            command: &cmd_other,
            cancelled: false,
        };
        assert_eq!(m.run_mod_command(&mut host, &mut ev_other), Flow::Continue);
    }

    #[test]
    fn fake_host_verifies_catalog_kinds_and_counts() {
        let entries = vec![ModEntry::new("mcwbridges", Box::new(Mcwbridges))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            let mut counts = std::collections::BTreeMap::new();
            let mut seen = std::collections::BTreeSet::new();
            for b in catalog::ALL_BLOCKS {
                assert!(rules::is_valid_id(b.id), "invalid id {}", b.id);
                assert!(seen.insert(b.id), "duplicate id {}", b.id);
                *counts.entry(format!("{:?}", b.kind)).or_insert(0usize) += 1;
            }
            assert_eq!(counts["Bridge"], 34);
            assert_eq!(counts["LogBridge"], 12);
            assert_eq!(counts["IronBridge"], 1);
            assert_eq!(counts["RopeBridge"], 10);
            assert_eq!(counts["BambooBridge"], 2);
            assert_eq!(counts["Stair"], 42);
            assert_eq!(counts["Rail"], 10);
            assert_eq!(counts["Pier"], 32);
            assert_eq!(counts["Light"], 2);
            assert_eq!(seen.len(), 145);
        });
    }

    #[test]
    fn converted_recipes_and_advancements_are_26_4_1_valid() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let recipe_dir = manifest_dir.join("data/mcwbridges/recipe");
        let adv_dir = manifest_dir.join("data/mcwbridges/advancement/recipes");

        let mut recipe_count = 0usize;
        for entry in std::fs::read_dir(&recipe_dir).expect("recipe dir exists") {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("read recipe");
            assert!(
                !text.contains("\"item\":"),
                "1.21.1 item ingredient object leaked in {}",
                path.display()
            );
            assert!(
                !text.contains("\"tag\":"),
                "1.21.1 tag ingredient object leaked in {}",
                path.display()
            );
            recipe_count += 1;
        }
        assert_eq!(recipe_count, 254);

        let mut adv_count = 0usize;
        for entry in std::fs::read_dir(&adv_dir).expect("advancement dir exists") {
            let path = entry.expect("dir entry").path();
            if path.extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("read advancement");
            assert!(
                !text.contains("\"recipe\":"),
                "1.21.1 singular recipe key in {}",
                path.display()
            );
            assert!(
                text.contains("\"recipes\":"),
                "missing 26.4.1 plural recipes key in {}",
                path.display()
            );
            adv_count += 1;
        }
        assert_eq!(adv_count, 146);

        let iron_adv = std::fs::read_to_string(adv_dir.join("iron_bridge.json"))
            .expect("iron_bridge advancement exists");
        assert!(iron_adv.contains("mcwbridges:iron_bridge_middle"));
        assert!(!iron_adv.contains("\"mcwbridges:iron_bridge\""));
    }

    #[test]
    fn declared_block_files_match_catalog_and_items() {
        let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let block_dir = manifest_dir.join("data/mcwbridges/horizon/block");
        let items_dir = manifest_dir.join("assets/mcwbridges/items");
        let mut block_count = 0usize;
        for b in catalog::ALL_BLOCKS {
            let bp = block_dir.join(format!("{}.json", b.id));
            assert!(bp.is_file(), "missing block json {}", bp.display());
            let ip = items_dir.join(format!("{}.json", b.id));
            assert!(ip.is_file(), "missing item pointer {}", ip.display());
            block_count += 1;
        }
        assert_eq!(block_count, 145);
        assert!(items_dir.join(format!("{}.json", catalog::PLIERS_ID)).is_file());
        assert!(manifest_dir.join("data/mcwbridges/horizon/item/pliers.json").is_file());
    }
}
