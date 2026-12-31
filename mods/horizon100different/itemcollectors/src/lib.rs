//! Horizon port of Item Collectors (`itemcollectors`).
//!
//! Pure rules live in `rules.rs` (zero Horizon types, unit-tested in `tests/logic`).
//! Horizon host glue lives in `game.rs`, clean-room UI in `ui.rs`, and hook/part
//! wiring lives here.

pub mod rules;
mod game;
mod ui;

use game::PreviewCache;
use mod_api::*;
use rules::{
    CollectorAction, CollectorConfig, CollectorKind, FilterEntry, ADVANCED_COLLECTOR,
    BASIC_COLLECTOR, FILTER_SLOTS,
};
use std::sync::Arc;

/// Commands registered under `/itemcollectors`.
const COMMANDS: &[&str] = &[
    "itemcollectors info <x:integer> <y:integer> <z:integer>",
    "itemcollectors range <x:integer> <y:integer> <z:integer> <rx:integer> <ry:integer> <rz:integer>",
    "itemcollectors whitelist <x:integer> <y:integer> <z:integer> <enabled:word>",
    "itemcollectors durability <x:integer> <y:integer> <z:integer> <enabled:word>",
    "itemcollectors showarea <x:integer> <y:integer> <z:integer> <enabled:word>",
    "itemcollectors filter <x:integer> <y:integer> <z:integer> <slot:integer> <item:id>",
    "itemcollectors clearfilter <x:integer> <y:integer> <z:integer> <slot:integer>",
];

/// Shared mod state across hooks and Parts.
#[derive(Default)]
pub struct State {
    config: CollectorConfig,
    previews: PreviewCache,
}

/// Top-level Horizon mod handle.
#[derive(Default)]
pub struct Itemcollectors {
    state: Arc<State>,
}

/// Container declaration for the basic collector (config menu only; zero item slots).
pub fn basic_container() -> ModContainer {
    ModContainer { facing: None,
        slots: 0,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(ui::BASIC_MENU_ID.to_string()),
    }
}

/// Container declaration for the advanced collector (9 internal filter slots; not hopper-accessible).
pub fn advanced_container() -> ModContainer {
    ModContainer { facing: None,
        slots: FILTER_SLOTS,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        menu: Some(ui::ADVANCED_MENU_ID.to_string()),
    }
}

/// Block and block-entity behavior shared by basic and advanced collectors.
pub struct CollectorPart {
    kind: CollectorKind,
    state: Arc<State>,
}

#[mod_api::horizon_part]
impl BlockPart for CollectorPart {
    fn state_for_placement(
        &self,
        level: &dyn LevelHost,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facing = game::facing_from_clicked(event.context.face);
        level
            .state_with_property(event.state, rules::FACING_PROPERTY, facing.as_str())
            .map(Some)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for CollectorPart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let pos = event.pos;
        let facing = game::facing_at(&*host, level, pos);
        let cfg = self.state.config;
        let state = game::read_state(&*host, &event.entity.nbt, &event.entity.items, self.kind, cfg);
        game::sync_data_slots(&mut event.entity, &state, cfg);
        let _ = game::collect_tick(host, level, pos, facing, &state, cfg);
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(game::build_update_tag(&event.entity.nbt, self.kind, self.state.config))
    }

    fn block_entity_data_received(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntityDataReceivedEvent<'_>,
    ) {
        let Some(pos) = event.entity.position(&*host) else {
            return;
        };
        self.state.previews.update(host.dimension(), pos, event.tag);
    }

    fn screen(&self, _host: &dyn Host, _event: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(match self.kind {
            CollectorKind::Basic => ui::basic_screen(),
            CollectorKind::Advanced => ui::advanced_screen(),
        })
    }

    fn screen_draw(&self, _host: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        ui::draw_screen(self.kind, event.data, &mut *event.draw, event.origin);
    }

    fn screen_click(&self, _host: &dyn ClientHost, event: &mut ScreenClickEvent<'_>) -> Option<i32> {
        ui::click_button(self.kind, event.at)
    }

    fn menu_button(&self, host: &mut dyn ServerHost, event: &mut MenuButtonEvent<'_>) {
        let Some(action) = CollectorAction::from_button_id(event.context.id) else {
            return;
        };
        let cfg = self.state.config;
        let pos = event.context.pos;
        let mut st = game::read_state(&*host, &event.entity.nbt, &event.entity.items, self.kind, cfg);
        if st.apply_action(action, cfg) {
            game::write_settings(&mut event.entity.nbt, &st);
            game::sync_data_slots(&mut event.entity, &st, cfg);
            host.block_entity_sync(pos);
        }
    }
}

/// Item tooltip behavior matching `CollectorBlock.appendItemInformation`.
pub struct CollectorItemPart {
    kind: CollectorKind,
    state: Arc<State>,
}

#[mod_api::horizon_part]
impl ItemPart for CollectorItemPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_>) {
        let (key, fallback) = match self.kind {
            CollectorKind::Basic => (
                "itemcollectors.basic_collector.info",
                "Collects dropped items within its configured area",
            ),
            CollectorKind::Advanced => (
                "itemcollectors.advanced_collector.info",
                "Collects dropped items with configurable filtering",
            ),
        };
        let max_range = self.kind.max_range(self.state.config);
        let info = Text::translate_with_fallback(key, fallback, Vec::new());
        let range = Text::translate_with_fallback(
            "itemcollectors.basic_collector.info.range",
            format!("Range: {max_range} blocks"),
            vec![Text::literal(max_range.to_string())],
        );
        // Packed ARGB (matches ui.rs / Minecraft ChatFormatting.AQUA & GRAY).
        event.lines.push((info, 0xFF55_FFFF));
        event.lines.push((range, 0xFFAA_AAAA));
    }
}

/// Filter menu rules for the advanced collector (single-item filter slots).
pub struct FilterMenu;

#[mod_api::horizon_part]
impl MenuPart for FilterMenu {
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        event.may_place = event.slot < FILTER_SLOTS;
        event.max_stack = 1;
    }
}

fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    cmd.arguments.iter().find(|a| a.name == name).and_then(|a| match a.value {
        CommandArgumentValue::Integer(v) => Some(v),
        _ => None,
    })
}

fn arg_str<'a>(cmd: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    cmd.arguments.iter().find(|a| a.name == name).and_then(|a| match &a.value {
        CommandArgumentValue::String(s) => Some(s.as_str()),
        _ => None,
    })
}

/// Execute structured `/itemcollectors ...` subcommands against loaded collector block entities.
fn run_command(state: &State, host: &mut dyn ServerHost, command: &CommandInvocation) -> Option<String> {
    if command.literals.first().map(String::as_str) != Some("itemcollectors") {
        return None;
    }
    let dim_name = command
        .dimension
        .id(&*host)
        .unwrap_or_else(|| host.dimension().to_string());
    let level = host.level(&dim_name).or_else(|| host.level(host.dimension()))?;
    run_command_in(state, host, level, command)
}

/// Core command execution parameterized by `level` so tests can run directly against `FakeHost`.
fn run_command_in(
    state: &State,
    host: &mut dyn ServerHost,
    level: LevelRef,
    command: &CommandInvocation,
) -> Option<String> {
    if command.literals.first().map(String::as_str) != Some("itemcollectors") {
        return None;
    }
    let (Some(x), Some(y), Some(z)) = (arg_int(command, "x"), arg_int(command, "y"), arg_int(command, "z")) else {
        return Some("Usage: /itemcollectors <info|range|whitelist|durability|showarea|filter|clearfilter> <x> <y> <z> ...".into());
    };
    let pos = [x, y, z];
    let Some(kind) = game::kind_at(&*host, level, pos) else {
        return Some(format!("No item collector at ({x}, {y}, {z})"));
    };
    let Some(be) = host.block_entity(level, pos) else {
        return Some(format!("Collector block entity not loaded at ({x}, {y}, {z})"));
    };
    let facing = game::facing_at(&*host, level, pos);
    run_command_on_be(state, host, be, kind, pos, facing, command)
}

/// Execute a validated subcommand directly against a resolved collector block entity.
fn run_command_on_be(
    state: &State,
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    kind: CollectorKind,
    pos: [i32; 3],
    facing: rules::Facing,
    command: &CommandInvocation,
) -> Option<String> {
    let [x, y, z] = pos;
    let sub = command.literals.get(1).map(String::as_str).unwrap_or("");
    let cfg = state.config;
    let mut nbt = be.data(&*host).unwrap_or_default();
    let be_items = game::read_be_items(&*host, be);
    let mut st = game::read_state(&*host, &nbt, &be_items, kind, cfg);

    match sub {
        "info" => Some(st.summary(pos, facing, cfg)),
        "range" => {
            let (Some(rx), Some(ry), Some(rz)) = (arg_int(command, "rx"), arg_int(command, "ry"), arg_int(command, "rz")) else {
                return Some("Usage: /itemcollectors range <x> <y> <z> <rx> <ry> <rz>".into());
            };
            st.set_range_x(rx, cfg);
            st.set_range_y(ry, cfg);
            st.set_range_z(rz, cfg);
            game::write_settings(&mut nbt, &st);
            let _ = be.merge_data(host, nbt);
            host.block_entity_sync(pos);
            Some(format!(
                "Set range at ({x}, {y}, {z}) to ({}, {}, {})",
                st.range_x, st.range_y, st.range_z
            ))
        }
        "whitelist" => {
            if !kind.has_filter(cfg) {
                return Some("Basic collector does not have a filter enabled".into());
            }
            let Some(val) = arg_str(command, "enabled").and_then(rules::parse_bool) else {
                return Some("Usage: /itemcollectors whitelist <x> <y> <z> <true|false>".into());
            };
            st.filter_whitelist = val;
            game::write_settings(&mut nbt, &st);
            let _ = be.merge_data(host, nbt);
            host.block_entity_sync(pos);
            Some(format!(
                "Collector at ({x}, {y}, {z}) mode set to {}",
                if val { "whitelist" } else { "blacklist" }
            ))
        }
        "durability" => {
            if !kind.has_filter(cfg) {
                return Some("Basic collector does not have a filter enabled".into());
            }
            let Some(val) = arg_str(command, "enabled").and_then(rules::parse_bool) else {
                return Some("Usage: /itemcollectors durability <x> <y> <z> <true|false>".into());
            };
            st.filter_durability = val;
            game::write_settings(&mut nbt, &st);
            let _ = be.merge_data(host, nbt);
            host.block_entity_sync(pos);
            Some(format!("Collector at ({x}, {y}, {z}) durability matching set to {val}"))
        }
        "showarea" => {
            let Some(val) = arg_str(command, "enabled").and_then(rules::parse_bool) else {
                return Some("Usage: /itemcollectors showarea <x> <y> <z> <true|false>".into());
            };
            st.show_area = val;
            game::write_settings(&mut nbt, &st);
            let _ = be.merge_data(host, nbt);
            host.block_entity_sync(pos);
            Some(format!("Collector at ({x}, {y}, {z}) show_area set to {val}"))
        }
        "filter" => {
            if !kind.has_filter(cfg) {
                return Some("Basic collector does not have a filter enabled".into());
            }
            let Some(slot_i) = arg_int(command, "slot") else {
                return Some("Usage: /itemcollectors filter <x> <y> <z> <slot 0-8> <item_id>".into());
            };
            if slot_i < 0 || slot_i as usize >= FILTER_SLOTS {
                return Some(format!("Filter slot must be 0..{}", FILTER_SLOTS - 1));
            }
            let Some(item_id) = arg_str(command, "item") else {
                return Some("Usage: /itemcollectors filter <x> <y> <z> <slot 0-8> <item_id>".into());
            };
            if !rules::is_valid_id(item_id) {
                return Some(format!("Invalid item id: {item_id}"));
            }
            let slot = slot_i as usize;
            let entry = FilterEntry::simple(item_id);
            game::write_nbt_filter_slot(&mut nbt, slot, Some(entry));
            let _ = be.replace_data(host, nbt);
            game::sync_be(host, pos);
            Some(format!("Set filter slot {slot} at ({x}, {y}, {z}) to {item_id}"))
        }
        "clearfilter" => {
            if !kind.has_filter(cfg) {
                return Some("Basic collector does not have a filter enabled".into());
            }
            let Some(slot_i) = arg_int(command, "slot") else {
                return Some("Usage: /itemcollectors clearfilter <x> <y> <z> <slot 0-8>".into());
            };
            if slot_i < 0 || slot_i as usize >= FILTER_SLOTS {
                return Some(format!("Filter slot must be 0..{}", FILTER_SLOTS - 1));
            }
            let slot = slot_i as usize;
            game::write_nbt_filter_slot(&mut nbt, slot, None);
            let _ = be.replace_data(host, nbt);
            game::clear_be_item_slot(host, be, slot);
            game::sync_be(host, pos);
            Some(format!("Cleared filter slot {slot} at ({x}, {y}, {z})"))
        }
        _ => Some("Unknown subcommand. Use info, range, whitelist, durability, showarea, filter, or clearfilter.".into()),
    }
}

#[mod_api::horizon_mod]
impl Hooks for Itemcollectors {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let basic_be = r
            .block_entity_type("basic_collector")
            .blocks(&[BASIC_COLLECTOR])
            .build();
        let adv_be = r
            .block_entity_type("advanced_collector")
            .blocks(&[ADVANCED_COLLECTOR])
            .build();

        let _ = r.block_entity_part(
            &basic_be,
            CollectorPart { kind: CollectorKind::Basic, state: self.state.clone() },
        );
        let _ = r.block_entity_part(
            &adv_be,
            CollectorPart { kind: CollectorKind::Advanced, state: self.state.clone() },
        );

        let basic_key = r.block_key(BASIC_COLLECTOR);
        r.block_container(&basic_key, basic_container());
        let adv_key = r.block_key(ADVANCED_COLLECTOR);
        r.block_container(&adv_key, advanced_container());

        let basic_item = r.item_key(BASIC_COLLECTOR);
        r.item_part(
            basic_item,
            CollectorItemPart { kind: CollectorKind::Basic, state: self.state.clone() },
        );
        let adv_item = r.item_key(ADVANCED_COLLECTOR);
        r.item_part(
            adv_item,
            CollectorItemPart { kind: CollectorKind::Advanced, state: self.state.clone() },
        );

        r.menu_part(ui::ADVANCED_MENU_ID, FilterMenu);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(*usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        match run_command(&self.state, host, event.command) {
            None => Flow::Continue,
            Some(line) => {
                let _ = host.commands().feedback(Text::literal(line));
                Flow::Cancel
            }
        }
    }

    fn block_highlight(&self, host: &dyn ClientHost, event: &mut BlockHighlightEvent) -> Flow {
        let Some(level) = host.level(host.dimension()) else {
            self.state.previews.clear_highlight();
            return Flow::Continue;
        };
        if let Some(kind) = game::kind_at(host, level, event.pos) {
            let cfg = self.state.config;
            let init = kind.initial_range(cfg);
            let max = kind.max_range(cfg);
            let (rx, ry, rz) = match host
                .block_entity(level, event.pos)
                .and_then(|be| be.data(host))
            {
                Some(nbt) => (
                    game::nbt_int(&nbt, rules::NBT_RANGE_X)
                        .unwrap_or(init)
                        .clamp(rules::MIN_RANGE, max),
                    game::nbt_int(&nbt, rules::NBT_RANGE_Y)
                        .unwrap_or(init)
                        .clamp(rules::MIN_RANGE, max),
                    game::nbt_int(&nbt, rules::NBT_RANGE_Z)
                        .unwrap_or(init)
                        .clamp(rules::MIN_RANGE, max),
                ),
                None => (init, init, init),
            };
            self.state
                .previews
                .set_highlight(host.dimension(), event.pos, rx, ry, rz);
        } else {
            self.state.previews.clear_highlight();
        }
        Flow::Continue
    }

    fn submit_custom_geometry(
        &self,
        host: &dyn ClientHost,
        event: &mut SubmitCustomGeometryEvent<'_>,
    ) {
        self.state.previews.draw(host.dimension(), &mut *event.draw);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_block_entities_and_containers_cleanly() {
        let entries = vec![ModEntry::new("itemcollectors", Box::new(Itemcollectors::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            assert_eq!(basic_container().slots, 0);
            assert_eq!(advanced_container().slots, FILTER_SLOTS);
            assert_eq!(
                basic_container().menu.as_deref(),
                Some("itemcollectors:basic_collector")
            );
            assert_eq!(
                advanced_container().menu.as_deref(),
                Some("itemcollectors:advanced_collector")
            );
            let _ = host;
        });
    }

    #[test]
    fn nbt_state_round_trip_preserves_all_fields() {
        let entries = vec![ModEntry::new("itemcollectors", Box::new(Itemcollectors::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let cfg = CollectorConfig::default();
            let mut st = rules::CollectorState::with_config(CollectorKind::Advanced, cfg);
            st.set_range_x(6, cfg);
            st.set_range_y(2, cfg);
            st.set_range_z(7, cfg);
            st.filter_whitelist = true;
            st.filter_durability = false;
            st.show_area = true;
            st.set_filter_slot(0, Some(FilterEntry::new("minecraft:diamond_block", "dmg=0")));
            st.set_filter_slot(8, Some(FilterEntry::simple("minecraft:iron_ingot")));

            let mut nbt = Compound::new();
            game::write_state(&mut nbt, &st);
            let restored = game::read_state(&host, &nbt, &[], CollectorKind::Advanced, cfg);
            assert_eq!(restored, st);

            let update = game::build_update_tag(&nbt, CollectorKind::Advanced, cfg);
            assert_eq!(game::nbt_int(&update, rules::NBT_RANGE_X), Some(6));
            assert_eq!(game::nbt_int(&update, rules::NBT_RANGE_Y), Some(2));
            assert_eq!(game::nbt_int(&update, rules::NBT_RANGE_Z), Some(7));
            assert_eq!(game::nbt_bool(&update, rules::NBT_SHOW_AREA), Some(true));
        });
    }

    #[test]
    fn ui_click_mapping_matches_server_actions() {
        let basic_x_inc = ui::click_button(CollectorKind::Basic, [116.0, 28.0]);
        assert_eq!(
            basic_x_inc.and_then(CollectorAction::from_button_id),
            Some(CollectorAction::AdjustRange(rules::Axis::X, 1))
        );
        let basic_wl = ui::click_button(CollectorKind::Basic, [140.0, 28.0]);
        assert_eq!(basic_wl, None);

        let adv_wl = ui::click_button(CollectorKind::Advanced, [140.0, 28.0]);
        assert_eq!(
            adv_wl.and_then(CollectorAction::from_button_id),
            Some(CollectorAction::ToggleWhitelist)
        );
        let adv_dur = ui::click_button(CollectorKind::Advanced, [140.0, 46.0]);
        assert_eq!(
            adv_dur.and_then(CollectorAction::from_button_id),
            Some(CollectorAction::ToggleDurability)
        );
        let adv_area = ui::click_button(CollectorKind::Advanced, [40.0, 82.0]);
        assert_eq!(
            adv_area.and_then(CollectorAction::from_button_id),
            Some(CollectorAction::ToggleShowArea)
        );
    }

    #[test]
    fn command_parses_and_handles_missing_collector_honestly() {
        let entries = vec![ModEntry::new("itemcollectors", Box::new(Itemcollectors::default()))];
        testing::with_mods(entries.into(), || {
            let _phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mut host = FakeHost::new();
            let state = State::default();
            let level = host.level.level();
            let dim = level.dimension();
            let cmd = CommandInvocation::new(
                vec!["itemcollectors".into(), "info".into()],
                vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(64)),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(0)),
                ],
                dim,
                [0.0, 64.0, 0.0],
            );
            let msg = run_command_in(&state, &mut host, level, &cmd);
            assert!(msg.is_some());
            assert!(msg.unwrap().contains("No item collector at (0, 64, 0)"));

            let other = CommandInvocation::new(vec!["say".into()], vec![], dim, [0.0, 64.0, 0.0]);
            assert!(run_command_in(&state, &mut host, level, &other).is_none());
        });
    }

    #[test]
    fn facing_conversions_and_screen_layouts_are_consistent() {
        for d in Direction::ALL {
            let placed = game::facing_from_clicked(d);
            assert_eq!(game::direction_from_facing(placed.opposite()), d);
        }
        let basic = ui::basic_screen();
        assert_eq!(basic.slots.len(), 0);
        assert!(basic.own_background && basic.own_labels);

        let adv = ui::advanced_screen();
        assert_eq!(adv.slots.len(), FILTER_SLOTS);
        assert!(adv.slots.iter().all(Option::is_some));
        assert!(adv.own_background && adv.own_labels);
        assert!(adv.inventory_y > 120.0);
    }

    #[test]
    fn preview_cache_updates_and_clears() {
        let cache = PreviewCache::default();
        let mut tag = Compound::new();
        tag.insert(rules::NBT_SHOW_AREA.into(), Tag::Byte(1));
        tag.insert(rules::NBT_RANGE_X.into(), Tag::Int(4));
        tag.insert(rules::NBT_RANGE_Y.into(), Tag::Int(2));
        tag.insert(rules::NBT_RANGE_Z.into(), Tag::Int(5));
        cache.update("minecraft:overworld", [1, 64, -3], &tag);
        cache.set_highlight("minecraft:overworld", [2, 64, -3], 3, 3, 3);
        cache.clear_highlight();
        tag.insert(rules::NBT_SHOW_AREA.into(), Tag::Byte(0));
        cache.update("minecraft:overworld", [1, 64, -3], &tag);
        cache.clear();
    }

    #[test]
    fn write_settings_preserves_nbt_filter_slots_and_avoids_ghosts() {
        let entries = vec![ModEntry::new("itemcollectors", Box::new(Itemcollectors::default()))];
        testing::with_mods(entries.into(), || {
            let host = FakeHost::new();
            let cfg = CollectorConfig::default();
            let mut nbt = Compound::new();
            game::write_nbt_filter_slot(&mut nbt, 1, Some(FilterEntry::simple("minecraft:emerald")));

            let mut st = rules::CollectorState::with_config(CollectorKind::Advanced, cfg);
            st.set_range_x(6, cfg);
            st.filter_whitelist = true;
            // Pretend slot 0 came from a real container ItemStack (NOT NBT).
            st.set_filter_slot(0, Some(FilterEntry::simple("minecraft:diamond")));

            game::write_settings(&mut nbt, &st);
            let restored = game::read_state(&host, &nbt, &[], CollectorKind::Advanced, cfg);
            assert_eq!(restored.range_x, 6);
            assert!(restored.filter_whitelist);
            // Slot 0 must NOT have been leaked into NBT as a ghost entry!
            assert_eq!(restored.filter[0], None);
            // Slot 1 (command-written NBT entry) must be preserved!
            assert_eq!(restored.filter[1], Some(FilterEntry::simple("minecraft:emerald")));
        });
    }

    #[test]
    fn item_components_sig_encodes_damage_and_empty_patch() {
        use mod_api::prelude::ItemsHost;
        let entries = vec![ModEntry::new("itemcollectors", Box::new(Itemcollectors::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let pick_id = Identifier::parse("minecraft:iron_pickaxe").expect("id");
            host.registries
                .resolve_items([pick_id.clone()])
                .expect("resolve items");
            let pick = host.item_key(&pick_id).expect("iron_pickaxe key");
            let fresh = ItemStack::new(pick, 1).expect("fresh stack");
            assert_eq!(game::item_components_sig(&fresh), "");

            let mut worn = ItemStack::new(pick, 1).expect("worn stack");
            worn.set_damage(12);
            assert_eq!(game::item_components_sig(&worn), "dmg=12");

            let mut empty_patch = ItemStack::new(pick, 1).expect("empty patch stack");
            let _ = empty_patch.apply_components(&Compound::new());
            assert_eq!(game::item_components_sig(&empty_patch), "");
            assert_ne!(game::item_components_sig(&worn), game::item_components_sig(&fresh));

            let mut tagged_a = ItemStack::new(pick, 1).expect("tagged a");
            let mut pa = Compound::new();
            pa.insert("minecraft:custom_name".into(), Tag::String("A".into()));
            pa.insert("minecraft:unbreakable".into(), Tag::Compound(Compound::new()));
            let _ = tagged_a.apply_components(&pa);
            tagged_a.set_damage(3);

            let mut tagged_b = ItemStack::new(pick, 1).expect("tagged b");
            let mut pb = Compound::new();
            pb.insert("minecraft:unbreakable".into(), Tag::Compound(Compound::new()));
            pb.insert("minecraft:custom_name".into(), Tag::String("A".into()));
            let _ = tagged_b.apply_components(&pb);
            tagged_b.set_damage(3);

            assert_eq!(game::item_components_sig(&tagged_a), game::item_components_sig(&tagged_b));
            assert!(game::item_components_sig(&tagged_a).starts_with("dmg=3;"));
        });
    }

    #[test]
    fn collector_item_tooltip_matches_upstream_info_lines() {
        use mod_api::prelude::ItemsHost;
        let entries = vec![ModEntry::new("itemcollectors", Box::new(Itemcollectors::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let stone_id = Identifier::parse("minecraft:stone").expect("id");
            host.registries
                .resolve_items([stone_id.clone()])
                .expect("resolve items");
            let item = host.item_key(&stone_id).expect("placeholder item");
            let stack = ItemStack::new(item, 1).expect("stack");
            let state = Arc::new(State::default());

            let basic_part = CollectorItemPart { kind: CollectorKind::Basic, state: state.clone() };
            let mut lines = Vec::new();
            let mut ev = TooltipEvent { stack: &stack, lines: &mut lines };
            basic_part.tooltip(&host, &mut ev);
            assert_eq!(lines.len(), 2);
            let joined = format!("{lines:?}");
            assert!(joined.contains("itemcollectors.basic_collector.info"), "{joined}");
            assert!(joined.contains('5'), "{joined}");

            let adv_part = CollectorItemPart { kind: CollectorKind::Advanced, state };
            let mut adv_lines = Vec::new();
            let mut adv_ev = TooltipEvent { stack: &stack, lines: &mut adv_lines };
            adv_part.tooltip(&host, &mut adv_ev);
            assert_eq!(adv_lines.len(), 2);
            let adv_joined = format!("{adv_lines:?}");
            assert!(adv_joined.contains("itemcollectors.advanced_collector.info"), "{adv_joined}");
            assert!(adv_joined.contains('7'), "{adv_joined}");
        });
    }

    #[test]
    #[ignore = "FakeHost in this SDK lacks Backend::block_entity_data for command mutation tests"]
    fn command_filter_and_clearfilter_update_be_nbt_and_info() {
        use mod_api::prelude::BlockEntitiesHost;
        let entries = vec![ModEntry::new("itemcollectors", Box::new(Itemcollectors::default()))];
        testing::with_mods(entries.into(), || {
            let _phase = mod_api::__private::PhaseOwner::scope(mod_api::__private::ModPhase::World);
            let mut host = FakeHost::new();
            let state = State::default();
            let pos = [2, 101, 0];
            host.level.set_block(pos, ADVANCED_COLLECTOR);
            host.level
                .block_entity(pos)
                .of_type("itemcollectors:advanced_collector")
                .with_items(FILTER_SLOTS);
            let level = host.level.level();
            let dim = level.dimension();

            let pos_args = |extra: Vec<CommandArgument>| {
                let mut args = vec![
                    CommandArgument::new("x".into(), CommandArgumentValue::Integer(pos[0])),
                    CommandArgument::new("y".into(), CommandArgumentValue::Integer(pos[1])),
                    CommandArgument::new("z".into(), CommandArgumentValue::Integer(pos[2])),
                ];
                args.extend(extra);
                args
            };

            let be = host.block_entity(level, pos).expect("be handle");
            let set_cmd = CommandInvocation::new(
                vec!["itemcollectors".into(), "filter".into()],
                pos_args(vec![
                    CommandArgument::new("slot".into(), CommandArgumentValue::Integer(0)),
                    CommandArgument::new("item".into(), CommandArgumentValue::String("minecraft:diamond".into())),
                ]),
                dim,
                [2.0, 101.0, 0.0],
            );
            let set_msg =
                run_command_on_be(&state, &mut host, be, CollectorKind::Advanced, pos, rules::Facing::Down, &set_cmd)
                    .unwrap();
            assert!(set_msg.contains("minecraft:diamond"), "{set_msg}");

            let info_cmd = CommandInvocation::new(
                vec!["itemcollectors".into(), "info".into()],
                pos_args(vec![]),
                dim,
                [2.0, 101.0, 0.0],
            );
            let info_1 =
                run_command_on_be(&state, &mut host, be, CollectorKind::Advanced, pos, rules::Facing::Down, &info_cmd)
                    .unwrap();
            assert!(info_1.contains("filters=1/9"), "{info_1}");

            let clear_cmd = CommandInvocation::new(
                vec!["itemcollectors".into(), "clearfilter".into()],
                pos_args(vec![CommandArgument::new(
                    "slot".into(),
                    CommandArgumentValue::Integer(0),
                )]),
                dim,
                [2.0, 101.0, 0.0],
            );
            let clear_msg =
                run_command_on_be(&state, &mut host, be, CollectorKind::Advanced, pos, rules::Facing::Down, &clear_cmd)
                    .unwrap();
            assert!(clear_msg.contains("Cleared filter slot 0"), "{clear_msg}");

            let info_0 =
                run_command_on_be(&state, &mut host, be, CollectorKind::Advanced, pos, rules::Facing::Down, &info_cmd)
                    .unwrap();
            assert!(info_0.contains("filters=0/9"), "{info_0}");
            assert!(!be.data(&host).unwrap().contains_key(&"filterId0".into()));
        });
    }

    #[test]
    fn commands_list_uses_valid_horizon_typed_args() {
        for usage in COMMANDS {
            assert!(usage.starts_with("itemcollectors "));
            assert!(!usage.contains(":int>"), "use :integer, not :int in {usage}");
            assert!(!usage.contains("<item:word>"), "use :id for item ids in {usage}");
        }
    }
}
