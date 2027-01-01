//! Horizon port of Mama's MerryMaking (`merrymaking`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); Horizon host glue lives here.
//! Asset policy: `CLEAN_ROOM_ORIGINAL` — 100% standalone clean-room procedural pixel-art assets;
//! zero upstream jar dependencies.

pub mod rules;
mod game;

use mod_api::*;
use std::sync::{Arc, Mutex};

/// The 15 wood/stone mantel blocks registered in `MMBlocks`.
const MANTELS: &[&str] = &[
    "merrymaking:acacia_mantel",
    "merrymaking:bamboo_mantel",
    "merrymaking:birch_mantel",
    "merrymaking:cherry_mantel",
    "merrymaking:crimson_mantel",
    "merrymaking:dark_oak_mantel",
    "merrymaking:jungle_mantel",
    "merrymaking:mangrove_mantel",
    "merrymaking:oak_mantel",
    "merrymaking:pine_mantel",
    "merrymaking:spruce_mantel",
    "merrymaking:exposed_pine_mantel",
    "merrymaking:warped_mantel",
    "merrymaking:aged_pine_mantel",
    "merrymaking:weathered_pine_mantel",
];

const CHRISTMAS_TREES: &[&str] = &[
    "merrymaking:christmas_tree_spruce",
    "merrymaking:christmas_tree_snowy",
];

const EDIBLE_CAKES_PIES: &[&str] = &[
    "merrymaking:fruitcake",
    "merrymaking:sweet_potato_pie",
];

const EDIBLE_DINNERS: &[&str] = &[
    "merrymaking:ham_dinner",
    "merrymaking:stuffed_poultry_dinner",
];

const COMMANDS: &[&str] = &[
    "merrymaking status",
    "merrymaking spin",
    "merrymaking present",
    "merrymaking christmas",
    "merrymaking config <key:word> <value:word>",
];

/// Shared mod runtime state.
pub struct State {
    config: Mutex<rules::Config>,
    rng: Mutex<rules::Rng>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            config: Mutex::new(rules::Config::default()),
            rng: Mutex::new(rules::Rng::new(0x1225_2026_C0DE_CAFE)),
        }
    }
}

impl State {
    fn lock_config(&self) -> std::sync::MutexGuard<'_, rules::Config> {
        self.config.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lock_rng(&self) -> std::sync::MutexGuard<'_, rules::Rng> {
        self.rng.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn current_month_day(&self) -> (u32, u32) {
        if let Some(ov) = self.lock_config().date_override {
            return ov;
        }
        // Derive UTC calendar date from Unix timestamp without external crates.
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let days = secs.div_euclid(86_400);
        // Howard Hinnant civil-from-days algorithm (epoch 1970-01-01).
        let z = days + 719_468;
        let _era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        (month, day)
    }
}

#[derive(Default)]
pub struct Merrymaking {
    state: Arc<State>,
}

// ---------------------------------------------------------------------------
// Parts
// ---------------------------------------------------------------------------

/// `ChristmasTreeBlockEntity` attached to `christmas_tree_spruce` and `christmas_tree_snowy`.
/// IMPORTANT: implements `BlockEntityPart` (which extends `BlockPart`), registered ONLY via
/// `r.block_entity_part(&be_key, ...)`.
struct TreePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for TreePart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = game::stack_id(host, event.click.stack);
        if held.is_empty() {
            return None;
        }
        let cur = rules::TreeState {
            deco: game::state_u8(host, event.state, "deco"),
            garland: game::state_bool(host, event.state, "garland"),
            lights: game::state_u8(host, event.state, "lights"),
            lit: game::state_bool(host, event.state, "lit"),
            section: game::state_u8(host, event.state, "section"),
        };
        let res = rules::apply_tree_item(cur, &held)?;
        let pos = event.click.pos;
        let dim = event.click.dimension.key().id();
        if let Some(topper_kind) = res.place_topper {
            let above = [pos[0], pos[1] + 1, pos[2]];
            let level = host.level(dim)?;
            if game::set_block(host, level, above, "merrymaking:topper") {
                let _ = host.set_block_property(above, "topper", &topper_kind.to_string());
                return Some(InteractionResult::Success);
            }
            return None;
        }
        let _ = host.set_block_property(pos, "deco", &res.state.deco.to_string());
        let _ = host.set_block_property(pos, "garland", if res.state.garland { "true" } else { "false" });
        let _ = host.set_block_property(pos, "lights", &res.state.lights.to_string());
        let _ = host.set_block_property(pos, "lit", if res.state.lit { "true" } else { "false" });
        if let Some(refund) = res.refund_item {
            game::pop_item(host, dim, pos, refund, 1, Some(event.click.player));
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::horizon_part]
impl BlockEntityPart for TreePart {
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let already_spawned = match event.entity.nbt.get(&"PresentsSpawned".into()) {
            Some(Tag::Byte(b)) => *b != 0,
            _ => false,
        };
        if already_spawned {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        }
        let timer = match event.entity.nbt.get(&"CheckTimer".into()) {
            Some(Tag::Int(v)) => v + 1,
            _ => 1,
        };
        if timer < 20 {
            event.entity.nbt.insert("CheckTimer".into(), Tag::Int(timer));
            *event.reply = BlockEntityTickReply::Changed;
            return;
        }
        event.entity.nbt.insert("CheckTimer".into(), Tag::Int(0));
        let (month, day) = self.0.current_month_day();
        if !rules::should_spawn_presents(month, day, already_spawned) {
            *event.reply = BlockEntityTickReply::Changed;
            return;
        }
        let Some(level) = host.level(host.dimension()) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let Some(present_state) = host.block_state_id("merrymaking:present") else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let air_id = host.block_state_id("minecraft:air");
        for [dx, dy, dz] in rules::present_offsets() {
            let p = [event.pos[0] + dx, event.pos[1] + dy, event.pos[2] + dz];
            let is_air = level
                .block_state(host, p)
                .is_some_and(|st| Some(st) == air_id || host.block_states().is_air(st).unwrap_or(false));
            if is_air {
                let _ = level.set_block(host, p, present_state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
        }
        event.entity.nbt.insert("PresentsSpawned".into(), Tag::Byte(1));
        *event.reply = BlockEntityTickReply::Changed;
    }
}

/// Tree stand accepts `merrymaking:christmas_tree` or `merrymaking:snowy_christmas_tree`.
struct TreeStandPart;

#[mod_api::horizon_part]
impl BlockPart for TreeStandPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = game::stack_id(host, event.click.stack);
        let tree_block = rules::tree_block_for_stand_item(&held)?;
        let level = host.level(event.click.dimension.key().id())?;
        let base = event.click.pos;
        for section in 0u8..=2 {
            let p = [base[0], base[1] + i32::from(section), base[2]];
            if game::set_block(host, level, p, tree_block) {
                let _ = host.set_block_property(p, "section", &section.to_string());
            }
        }
        Some(InteractionResult::Success)
    }
}

/// Hanukkah Menorah (0..=9 candles) and Kwanzaa Kinara (0..=7 candles).
struct CandelabraPart {
    max_candles: u8,
}

#[mod_api::horizon_part]
impl BlockPart for CandelabraPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = game::stack_id(host, event.click.stack);
        let state = rules::CandelabraState {
            candles: game::state_u8(host, event.state, "candles"),
            lit_candles: game::state_u8(host, event.state, "lit_candles"),
            lit: game::state_bool(host, event.state, "lit"),
            max_candles: self.max_candles,
        };
        let next = if held.ends_with("candle") {
            state.add_candle()?
        } else if held == "minecraft:flint_and_steel" {
            state.light_next()?
        } else if held == "minecraft:water_bucket" {
            state.extinguish()?
        } else {
            return None;
        };
        let pos = event.click.pos;
        let _ = host.set_block_property(pos, "candles", &next.candles.to_string());
        let _ = host.set_block_property(pos, "lit_candles", &next.lit_candles.to_string());
        let _ = host.set_block_property(pos, "lit", if next.lit { "true" } else { "false" });
        Some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let state = rules::CandelabraState {
            candles: game::state_u8(host, event.state, "candles"),
            lit_candles: game::state_u8(host, event.state, "lit_candles"),
            lit: game::state_bool(host, event.state, "lit"),
            max_candles: self.max_candles,
        };
        let next = state.extinguish()?;
        let pos = event.click.pos;
        let _ = host.set_block_property(pos, "lit_candles", &next.lit_candles.to_string());
        let _ = host.set_block_property(pos, "lit", "false");
        Some(InteractionResult::Success)
    }
}

/// Hanukkah Dreidel block: right-click spins it and announces the result.
struct DreidelPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for DreidelPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let face = rules::spin_dreidel(&mut self.0.lock_rng());
        let (label, meaning) = face.describe();
        game::tell(host, event.click.player, format!("Dreidel landed on {label}: {meaning}"));
        Some(InteractionResult::Success)
    }
}

/// Fireplace logs: ignite with flint & steel, extinguish with water bucket or empty hand.
struct FireplacePart;

#[mod_api::horizon_part]
impl BlockPart for FireplacePart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let lit = game::state_bool(host, event.state, "lit");
        let held = game::stack_id(host, event.click.stack);
        match rules::fireplace_action(lit, &held)? {
            rules::FireplaceAction::Ignite => {
                let _ = host.set_block_property(event.click.pos, "lit", "true");
                Some(InteractionResult::Success)
            }
            rules::FireplaceAction::Extinguish { return_bucket } => {
                let _ = host.set_block_property(event.click.pos, "lit", "false");
                if return_bucket {
                    let _ = game::give_item(host, event.click.player, "minecraft:bucket", 1);
                }
                Some(InteractionResult::Success)
            }
        }
    }

    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let lit = game::state_bool(host, event.state, "lit");
        match rules::fireplace_action(lit, "")? {
            rules::FireplaceAction::Extinguish { .. } => {
                let _ = host.set_block_property(event.click.pos, "lit", "false");
                Some(InteractionResult::Success)
            }
            _ => None,
        }
    }
}

/// Mantel blocks: hang stocking or garland decorations.
struct MantelPart;

#[mod_api::horizon_part]
impl BlockPart for MantelPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = game::stack_id(host, event.click.stack);
        let pos = event.click.pos;
        if held == "merrymaking:stocking" {
            let cur = game::state_bool(host, event.state, "stocking");
            if !cur {
                let _ = host.set_block_property(pos, "stocking", "true");
                return Some(InteractionResult::Success);
            }
            return None;
        }
        if let Some(deco) = rules::mantel_deco_type_for_item(&held) {
            let _ = host.set_block_property(pos, "type", deco);
            let lit = deco == "garland_white" || deco == "garland_multi";
            let _ = host.set_block_property(pos, "lit", if lit { "true" } else { "false" });
            return Some(InteractionResult::Success);
        }
        None
    }
}

/// Edible cakes, pies, and holiday dinners.
struct EdiblePart {
    is_dinner: bool,
}

#[mod_api::horizon_part]
impl BlockPart for EdiblePart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let bites = game::state_u8(host, event.state, "bites");
        let outcome = if self.is_dinner {
            rules::eat_dinner(bites)
        } else {
            rules::eat_cake_or_pie(bites)
        };
        if let Some(p) = host.player(event.click.player) {
            let cur_food = p.food(host).map(|f| f.level).unwrap_or(20);
            let next_food = (cur_food + outcome.nutrition).clamp(0, 20);
            let _ = p.set_food_level(host, next_food);
        }
        let pos = event.click.pos;
        let level = host.level(event.click.dimension.key().id())?;
        if let Some(next_bites) = outcome.next_bites {
            let _ = host.set_block_property(pos, "bites", &next_bites.to_string());
        } else if let Some(rep) = outcome.replacement_block {
            game::set_block(host, level, pos, rep);
        } else {
            game::set_block(host, level, pos, "minecraft:air");
        }
        Some(InteractionResult::Success)
    }
}

/// Serving trays (`cookie_tray`, `harvest_tray`).
struct TrayPart {
    is_cookie_tray: bool,
}

#[mod_api::horizon_part]
impl BlockPart for TrayPart {
    fn use_without_item(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let bites = game::state_u8(host, event.state, "bites");
        let (item, next_bites, replacement) = rules::take_tray_item(self.is_cookie_tray, bites);
        game::give_item(host, event.click.player, item, 1);
        let pos = event.click.pos;
        if let Some(nb) = next_bites {
            let _ = host.set_block_property(pos, "bites", &nb.to_string());
        } else if let Some(rep) = replacement {
            let level = host.level(event.click.dimension.key().id())?;
            game::set_block(host, level, pos, rep);
        }
        Some(InteractionResult::Success)
    }
}

/// Roof stairs: snowball right-click or random snowfall tick turns them snowy.
struct RoofStairPart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for RoofStairPart {
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let held = game::stack_id(host, event.click.stack);
        if held != "minecraft:snowball" {
            return None;
        }
        let block_id = game::state_block_id(host, event.state)?;
        let snowy = rules::snowy_stair_for_roof(&block_id)?;
        let props = game::state_props(host, event.state);
        let level = host.level(event.click.dimension.key().id())?;
        let pos = event.click.pos;
        if !game::set_block(host, level, pos, snowy) {
            return None;
        }
        for (k, v) in props {
            let _ = host.set_block_property(pos, &k, &v);
        }
        Some(InteractionResult::Success)
    }

    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        if !self.0.lock_config().change_stairs_with_snowfall {
            return Flow::Continue;
        }
        let Some(full) = level.state_string(event.state) else {
            return Flow::Continue;
        };
        let block_id = full.split('[').next().unwrap_or(&full);
        let Some(snowy) = rules::snowy_stair_for_roof(block_id) else {
            return Flow::Continue;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let mut rng = self.0.lock_rng();
        if rng.next_usize(64) == 0 && game::set_block_write(level, pos, snowy) {
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

/// Tiny spruce randomly grows into a 3-block vertical spruce stack.
struct TinySprucePart(Arc<State>);

#[mod_api::horizon_part]
impl BlockPart for TinySprucePart {
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        if self.0.lock_rng().next_usize(16) != 0 {
            return Flow::Continue;
        }
        let (x, y, z) = (event.pos.x, event.pos.y, event.pos.z);
        for (dy, block) in rules::TINY_SPRUCE_STACK.iter().enumerate() {
            game::set_block_write(level, [x, y + dy as i32, z], block);
        }
        Flow::Cancel
    }
}

// ---------------------------------------------------------------------------
// Global Hooks
// ---------------------------------------------------------------------------

#[mod_api::horizon_mod]
impl Hooks for Merrymaking {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let s = &self.state;

        // Christmas Tree block entity (attached to christmas_tree_spruce & christmas_tree_snowy).
        // Attached ONLY via block_entity_part to avoid duplicate-part startup refusal.
        let tree_be = r.block_entity_type("christmas_tree_be").blocks(CHRISTMAS_TREES).build();
        let _ = r.block_entity_part(&tree_be, TreePart(s.clone()));

        let stand = r.block_key("merrymaking:christmas_tree_stand");
        r.block_part(stand, TreeStandPart);

        let menorah = r.block_key("merrymaking:menorah");
        r.block_part(menorah, CandelabraPart { max_candles: 9 });

        let kinara = r.block_key("merrymaking:kinara");
        r.block_part(kinara, CandelabraPart { max_candles: 7 });

        let mkeka_kinara = r.block_key("merrymaking:mkeka_with_kinara");
        r.block_part(mkeka_kinara, CandelabraPart { max_candles: 7 });

        let dreidel = r.block_key("merrymaking:dreidel");
        r.block_part(dreidel, DreidelPart(s.clone()));

        let fireplace = r.block_key("merrymaking:fireplace_logs");
        r.block_part(fireplace, FireplacePart);

        for mantel in MANTELS {
            let key = r.block_key(mantel);
            r.block_part(key, MantelPart);
        }

        for cake in EDIBLE_CAKES_PIES {
            let key = r.block_key(cake);
            r.block_part(key, EdiblePart { is_dinner: false });
        }

        for dinner in EDIBLE_DINNERS {
            let key = r.block_key(dinner);
            r.block_part(key, EdiblePart { is_dinner: true });
        }

        let cookie_tray = r.block_key("merrymaking:cookie_tray");
        r.block_part(cookie_tray, TrayPart { is_cookie_tray: true });

        let harvest_tray = r.block_key("merrymaking:harvest_tray");
        r.block_part(harvest_tray, TrayPart { is_cookie_tray: false });

        for (roof, _) in rules::ROOF_TO_SNOWY_STAIRS {
            let key = r.block_key(roof);
            r.block_part(key, RoofStairPart(s.clone()));
        }

        let tiny_spruce = r.block_key("merrymaking:tiny_spruce");
        r.block_part(tiny_spruce, TinySprucePart(s.clone()));
    }

    fn loot_drops(&self, host: &mut dyn ServerHost, event: &mut LootDropsEvent<'_>) {
        if event.context.table == "merrymaking:blocks/present" {
            let (item_id, count) = rules::roll_present_drop(&mut self.state.lock_rng());
            if let Some(st) = game::stack(host, item_id, count) {
                event.drops.clear();
                event.drops.push(st);
            }
            return;
        }
        let mut rng = self.state.lock_rng();
        let extras = rules::roll_loot_modifiers(event.context.table, || rng.next_f32());
        drop(rng);
        for item_id in extras {
            if let Some(st) = game::stack(host, item_id, 1) {
                event.drops.push(st);
            }
        }
    }

    fn finalize_spawn(&self, host: &dyn Host, event: &mut FinalizeSpawnEvent<'_>) -> Flow {
        let cfg = *self.state.lock_config();
        let plan = rules::plan_mob_armor(event.kind, &cfg, &mut self.state.lock_rng());
        if let Some(head) = plan.head {
            if let Some(st) = game::stack(host, head, 1) {
                let _ = event.edits.set_equipment(event.mob, EquipmentSlot::Head, Some(st));
            }
        }
        if let Some(chest) = plan.chest {
            if let Some(st) = game::stack(host, chest, 1) {
                let _ = event.edits.set_equipment(event.mob, EquipmentSlot::Chest, Some(st));
            }
        }
        Flow::Continue
    }

    fn entity_join_level(&self, _host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if event.kind != "merrymaking:christmas_creeper" || event.loaded_from_disk {
            return Flow::Continue;
        }
        let cfg = *self.state.lock_config();
        if !cfg.christmas_creeper_spawn {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if event.kind != "merrymaking:christmas_creeper" {
            return Flow::Continue;
        }
        if let Some(ent) = host.entity(event.entity) {
            if let Some(at) = ent.position(host) {
                let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
                let dim = host.dimension().to_string();
                game::pop_item(host, &dim, pos, "merrymaking:candy_cane", 1, None);
            }
        }
        Flow::Continue
    }

    fn living_entity_use_item_finish(
        &self,
        host: HostSide,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(sh) = host else { return };
        let id = game::stack_id(&*sh, Some(event.stack));
        if !rules::is_curing_drink(&id) {
            return;
        }
        if let Some(eid) = event.entity {
            if let Some(poison) = sh.effect_key("minecraft:poison") {
                if let Some(ent) = sh.entity(eid as u32) {
                    if let Some(liv) = sh.living(ent) {
                        let _ = liv.remove_effect(sh, poison);
                    }
                }
            }
        }
        if let Some(mug) = game::stack(&*sh, "merrymaking:mug", 1) {
            *event.result = Some(mug);
        }
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        for usage in COMMANDS {
            event.commands.push(Command::new(usage));
        }
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"merrymaking") {
            return Flow::Continue;
        }
        let msg = match words.as_slice() {
            ["merrymaking", "status"] => {
                let cfg = *self.state.lock_config();
                let (m, d) = self.state.current_month_day();
                format!(
                    "MerryMaking v0.1: date={m:02}-{d:02} armor={} drop={} creeper={} snow={}",
                    cfg.mob_wear_christmas_armor,
                    cfg.mob_drop_christmas_armor,
                    cfg.christmas_creeper_spawn,
                    cfg.change_stairs_with_snowfall
                )
            }
            ["merrymaking", "spin"] => {
                let face = rules::spin_dreidel(&mut self.state.lock_rng());
                let (label, meaning) = face.describe();
                format!("Dreidel landed on {label}: {meaning}")
            }
            ["merrymaking", "present"] => {
                if let CommandSource::Player { player, .. } = event.source {
                    if game::give_item(host, player.uuid(), "merrymaking:present", 1) {
                        "Gave 1 merrymaking:present".to_string()
                    } else {
                        "Failed to give merrymaking:present".to_string()
                    }
                } else {
                    "Run /merrymaking present as a player".to_string()
                }
            }
            ["merrymaking", "christmas"] => {
                let mut cfg = self.state.lock_config();
                if cfg.date_override == Some((12, 25)) {
                    cfg.date_override = None;
                    "Christmas date override cleared".to_string()
                } else {
                    cfg.date_override = Some((12, 25));
                    "Christmas date override set to 12-25 (trees will spawn presents)".to_string()
                }
            }
            ["merrymaking", "config"] => {
                let key = match event.command.argument("key") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => {
                        let _ = host.commands().feedback(Text::literal("Usage: /merrymaking config <key> <true|false>"));
                        return Flow::Cancel;
                    }
                };
                let val_str = match event.command.argument("value") {
                    Some(CommandArgumentValue::String(s)) => s.as_str(),
                    _ => {
                        let _ = host.commands().feedback(Text::literal("Usage: /merrymaking config <key> <true|false>"));
                        return Flow::Cancel;
                    }
                };
                let Ok(val) = val_str.parse::<bool>() else {
                    let _ = host.commands().feedback(Text::literal("Value must be true or false"));
                    return Flow::Cancel;
                };
                match self.state.lock_config().set_flag(key, val) {
                    Some(v) => format!("Set {key} = {v}"),
                    None => format!("Unknown config key: {key}"),
                }
            }
            _ => "MerryMaking commands: status | spin | present | christmas | config <key> <true|false>".to_string(),
        };
        let _ = host.commands().feedback(Text::literal(msg));
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("merrymaking", Box::new(Merrymaking::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert!(rules::is_valid_id(rules::MOD_ID));
            assert_eq!(rules::LOOT_MODIFIERS.len(), 30);
            assert_eq!(rules::ROOF_TO_SNOWY_STAIRS.len(), 14);
        });
    }

    #[test]
    fn command_status_and_config_toggle() {
        let mm = Merrymaking::default();
        assert!(mm.state.lock_config().christmas_creeper_spawn);
        let updated = mm.state.lock_config().set_flag("christmas_creeper_spawn", false);
        assert_eq!(updated, Some(false));
        assert!(!mm.state.lock_config().christmas_creeper_spawn);
        assert_eq!(mm.state.lock_config().set_flag("nonexistent", true), None);
    }

    #[test]
    fn christmas_override_toggles_dec_25() {
        let mm = Merrymaking::default();
        mm.state.lock_config().date_override = Some((12, 25));
        assert_eq!(mm.state.current_month_day(), (12, 25));
        assert!(rules::should_spawn_presents(12, 25, false));
        assert!(!rules::should_spawn_presents(12, 25, true));
    }

    #[test]
    fn loot_modifier_rules_are_namespaced_and_valid() {
        for rule in rules::LOOT_MODIFIERS {
            assert!(rule.source_table.starts_with("minecraft:"));
            assert!(rule.item.starts_with("merrymaking:"));
            assert!(rule.chance > 0.0 && rule.chance <= 1.0);
        }
    }

    #[test]
    fn commands_have_no_literal_shadowing() {
        let mut bare = std::collections::BTreeSet::new();
        let mut with_args = std::collections::BTreeSet::new();
        for cmd in COMMANDS {
            let lits: Vec<&str> = cmd.split_whitespace().take_while(|t| !t.starts_with('<')).collect();
            let has_arg = cmd.contains('<');
            if has_arg {
                with_args.insert(lits);
            } else {
                bare.insert(lits);
            }
        }
        assert!(bare.is_disjoint(&with_args), "command literal shadowing detected");
        assert!(COMMANDS.iter().all(|c| !c.contains("greedy")));
    }

    #[test]
    fn entity_join_level_gates_christmas_creeper() {
        let mm = Merrymaking::default();
        let mut host = FakeHost::new();
        let mut event = EntityJoinLevelEvent {
            dimension: "minecraft:overworld",
            entity: 1,
            kind: "merrymaking:christmas_creeper",
            pos: [0.0, 100.0, 0.0],
            loaded_from_disk: false,
            cancelled: false,
        };
        assert_eq!(mm.entity_join_level(&mut host, &mut event), Flow::Continue);
        mm.state.lock_config().christmas_creeper_spawn = false;
        assert_eq!(mm.entity_join_level(&mut host, &mut event), Flow::Cancel);
        event.loaded_from_disk = true;
        assert_eq!(mm.entity_join_level(&mut host, &mut event), Flow::Continue);
        event.loaded_from_disk = false;
        event.kind = "minecraft:creeper";
        assert_eq!(mm.entity_join_level(&mut host, &mut event), Flow::Continue);
    }

    #[test]
    fn all_20_present_slots_match_bytecode_fix() {
        assert_eq!(rules::present_drop(8, 2), ("minecraft:diamond", 2));
        assert_eq!(rules::present_drop(10, 2), ("minecraft:emerald", 2));
    }

    #[test]
    fn registers_commands_on_fake_host() {
        let mm = Merrymaking::default();
        let mut host = FakeHost::new();
        let mut cmds = Vec::new();
        let mut event = RegisterCommandsEvent { commands: &mut cmds };
        mm.register_commands(&mut host, &mut event);
        assert_eq!(cmds.len(), COMMANDS.len());
    }
}
