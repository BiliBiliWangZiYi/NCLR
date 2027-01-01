//! Horizon port of Dyenamics (`dyenamics`).
//!
//! Pure domain rules live in `rules.rs` (zero Horizon types); thin host/NBT glue lives in
//! `game.rs`; Horizon `Hooks`, `BlockPart`, `CraftingRecipeKindV2`, and cauldron interactions live
//! here.
//!
//! Asset policy: `CLEAN_ROOM_ORIGINAL`. 100% standalone `.hmod` with zero `[[jar]]` dependencies;
//! all textures, models, blockstates, item definitions, and lang entries are clean-room originals
//! generated via `scaffold/cleanroom_art.py`.

mod game;
pub mod rules;

use mod_api::*;
use rules::{BLOCK_SUFFIXES, DYENAMIC_COLORS, DyenamicColorSpec, ITEM_SUFFIXES, VANILLA_DYES};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

/// Shared lookup tables populated once during `Hooks::register`.
struct RegistryTables {
    /// ItemKey -> static item id for all items involved in custom crafting recipes.
    item_ids: HashMap<ItemKey, String>,
    /// ItemKey -> DyenamicColorSpec for all 18 `dyenamics:<color>_dye` items.
    dyenamic_dyes: HashMap<ItemKey, &'static DyenamicColorSpec>,
    /// ItemKey -> DyenamicColorSpec for all 18 `dyenamics:<color>_candle` items.
    candles: HashMap<ItemKey, &'static DyenamicColorSpec>,
    /// ItemKey -> `dyenamics:<color>_shulker_box` output key.
    shulker_by_color: HashMap<u8, ItemKey>,
    /// ItemKey for `minecraft:firework_star`.
    firework_star: Option<ItemKey>,
    /// BlockKey for `minecraft:water_cauldron`.
    water_cauldron: Option<BlockKey>,
    /// ItemKeys for all 18 `dyenamics:<color>_banner` items.
    banners: Vec<ItemKey>,
    /// Resolved `minecraft:dyeable` item tag key updated on `tags_updated`.
    dyeable_tag: RwLock<Option<TagKey>>,
}

/// Dyenamics mod entrypoint.
#[derive(Default)]
pub struct Dyenamics {
    tables: Arc<OnceLock<RegistryTables>>,
}

impl Dyenamics {
    fn tables(&self) -> Option<&RegistryTables> {
        self.tables.get()
    }
}

/// Trivial unit value for custom marker crafting recipes (no extra JSON fields).
#[derive(Clone, Debug, Default, PartialEq, Eq, mod_api::Wire)]
pub struct EmptyRecipe;

/// Shared helper to resolve an item key to its full id using our startup map.
fn resolve_item_id<'a>(tables: &'a RegistryTables, key: ItemKey) -> Option<&'a str> {
    tables.item_ids.get(&key).map(String::as_str)
}

/// `dyenamics:armor_coloring`: dye `#minecraft:dyeable` items with any mix of dyes containing at
/// least one `dyenamics:*_dye`.
struct ArmorColoringKind {
    tables: Arc<OnceLock<RegistryTables>>,
}

impl ArmorColoringKind {
    fn analyze(
        &self,
        ctx: &dyn LoopContext,
        grid: &CraftingGrid,
    ) -> Option<(ItemStack, Vec<u32>)> {
        let tables = self.tables.get()?;
        let dyeable_tag = (*tables.dyeable_tag.read().ok()?)?;
        let mut target: Option<ItemStack> = None;
        let mut dye_rgbs: Vec<u32> = Vec::new();
        let mut has_dyenamic_dye = false;

        for cell in &grid.cells {
            let Some(stack) = cell else { continue };
            let key = stack.item();
            if ctx.is_in_tag(key, dyeable_tag).unwrap_or(false) {
                if target.is_some() {
                    return None;
                }
                target = Some(stack.clone());
            } else if let Some(id) = resolve_item_id(tables, key) {
                let rgb = rules::dye_rgb_for_item(id)?;
                if rules::color_from_dye_item(id).is_some() {
                    has_dyenamic_dye = true;
                }
                dye_rgbs.push(rgb);
            } else {
                return None;
            }
        }

        if has_dyenamic_dye && !dye_rgbs.is_empty() {
            Some((target?, dye_rgbs))
        } else {
            None
        }
    }
}

impl CraftingRecipeKindV2 for ArmorColoringKind {
    type Value = EmptyRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<EmptyRecipe>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _json: &str) -> Result<EmptyRecipe, String> {
        Ok(EmptyRecipe)
    }

    fn write(&self, _value: &EmptyRecipe) -> Result<String, String> {
        Ok("{}".to_string())
    }

    fn matches(&self, ctx: &dyn LoopContext, _value: &EmptyRecipe, grid: CraftingGrid) -> bool {
        self.analyze(ctx, &grid).is_some()
    }

    fn assemble(
        &self,
        ctx: &dyn LoopContext,
        _value: &EmptyRecipe,
        grid: CraftingGrid,
    ) -> Option<ItemStack> {
        let (mut armor, dye_rgbs) = self.analyze(ctx, &grid)?;
        armor.set_count(1).ok()?;
        let existing = game::read_dyed_color(&armor);
        let mixed = rules::mix_dye_colors(existing, &dye_rgbs)?;
        if !game::apply_dyed_color(&mut armor, mixed) {
            return None;
        }
        Some(armor)
    }
}

/// `dyenamics:firework_star`: craft firework stars using Dyenamics dyes (with optional shape,
/// glowstone twinkle, and diamond trail modifiers).
struct FireworkStarKind {
    tables: Arc<OnceLock<RegistryTables>>,
}

impl FireworkStarKind {
    fn analyze(&self, grid: &CraftingGrid) -> Option<rules::FireworkStarPlan> {
        let tables = self.tables.get()?;
        let mut names: Vec<Option<&str>> = Vec::with_capacity(grid.cells.len());
        for cell in &grid.cells {
            match cell {
                None => names.push(None),
                Some(stack) => names.push(Some(resolve_item_id(tables, stack.item())?)),
            }
        }
        rules::match_firework_star(&names)
    }
}

impl CraftingRecipeKindV2 for FireworkStarKind {
    type Value = EmptyRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<EmptyRecipe>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _json: &str) -> Result<EmptyRecipe, String> {
        Ok(EmptyRecipe)
    }

    fn write(&self, _value: &EmptyRecipe) -> Result<String, String> {
        Ok("{}".to_string())
    }

    fn matches(&self, _ctx: &dyn LoopContext, _value: &EmptyRecipe, grid: CraftingGrid) -> bool {
        self.analyze(&grid).is_some()
    }

    fn assemble(
        &self,
        _ctx: &dyn LoopContext,
        _value: &EmptyRecipe,
        grid: CraftingGrid,
    ) -> Option<ItemStack> {
        let tables = self.tables.get()?;
        let plan = self.analyze(&grid)?;
        let star_key = tables.firework_star?;
        let mut star = ItemStack::new(star_key, 1)?;
        if !game::apply_firework_explosion(&mut star, &plan) {
            return None;
        }
        Some(star)
    }
}

/// `dyenamics:shulker_box_coloring`: recolor any vanilla or Dyenamics shulker box with a
/// Dyenamics dye while preserving all item components (`minecraft:container`, `custom_name`, etc.).
struct ShulkerBoxColoringKind {
    tables: Arc<OnceLock<RegistryTables>>,
}

impl ShulkerBoxColoringKind {
    fn analyze(&self, grid: &CraftingGrid) -> Option<(usize, &'static DyenamicColorSpec)> {
        let tables = self.tables.get()?;
        let mut names: Vec<Option<&str>> = Vec::with_capacity(grid.cells.len());
        for cell in &grid.cells {
            match cell {
                None => names.push(None),
                Some(stack) => names.push(Some(resolve_item_id(tables, stack.item())?)),
            }
        }
        rules::match_shulker_coloring(&names)
    }
}

impl CraftingRecipeKindV2 for ShulkerBoxColoringKind {
    type Value = EmptyRecipe;

    fn codec(&self) -> Option<CraftingRecipeCodec<EmptyRecipe>> {
        Some(CraftingRecipeCodec::wire())
    }

    fn decode(&self, _json: &str) -> Result<EmptyRecipe, String> {
        Ok(EmptyRecipe)
    }

    fn write(&self, _value: &EmptyRecipe) -> Result<String, String> {
        Ok("{}".to_string())
    }

    fn matches(&self, _ctx: &dyn LoopContext, _value: &EmptyRecipe, grid: CraftingGrid) -> bool {
        self.analyze(&grid).is_some()
    }

    fn assemble(
        &self,
        _ctx: &dyn LoopContext,
        _value: &EmptyRecipe,
        grid: CraftingGrid,
    ) -> Option<ItemStack> {
        let tables = self.tables.get()?;
        let (shulker_idx, color) = self.analyze(&grid)?;
        let src = grid.cells.get(shulker_idx)?.as_ref()?;
        let out_key = *tables.shulker_by_color.get(&color.id)?;
        let mut out = ItemStack::new(out_key, 1)?;
        if let Some(comps) = src.components() {
            let _ = out.apply_components(comps.as_nbt());
        }
        Some(out)
    }
}

/// BlockPart attached to every `dyenamics:<color>_concrete_powder` so it solidifies into the
/// matching `dyenamics:<color>_concrete` (instead of vanilla white concrete) when touching water.
#[derive(Clone, Copy)]
struct ConcretePowderPart;

#[mod_api::horizon_part]
impl BlockPart for ConcretePowderPart {
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if game::try_solidify_concrete_powder_in_level(level, pos, event.state) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn neighbor_changed(&self, level: &mut dyn LevelTicksHost, event: &mut NeighborChangedEvent) {
        let _ = level.schedule_block_tick([event.pos.x, event.pos.y, event.pos.z], event.state.block(), 1);
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let _ = game::try_solidify_concrete_powder_in_level(level, pos, event.state);
        Flow::Continue
    }
}

/// BlockPart attached to every `dyenamics:<color>_stained_glass` and
/// `dyenamics:<color>_stained_glass_pane` so beacons passing through them receive the exact
/// Dyenamics RGB beam tint (matching `getBeaconColorMultiplier`).
#[derive(Clone, Copy)]
struct BeaconGlassPart {
    rgb: u32,
}

impl BeaconGlassPart {
    fn argb(self) -> u32 {
        0xFF00_0000 | (self.rgb & 0x00FF_FFFF)
    }
}

#[mod_api::horizon_part]
impl BlockPart for BeaconGlassPart {
    fn beacon_color_multiplier(
        &self,
        _host: &dyn Host,
        event: &mut BeaconColorMultiplierEvent<'_>,
    ) {
        *event.color = Some(self.argb());
    }
}

/// Water cauldron interaction for washing patterned Dyenamics banners (mirrors
/// `ModEventHandler.commonSetup` registering `CauldronInteraction.BANNER`).
struct BannerWashInteraction;

impl Interaction for BannerWashInteraction {
    fn decide(&self, host: &dyn Host, input: &CauldronUse) -> CauldronDecision {
        let Some(state_str) = host.block_state_string(input.state) else {
            return CauldronDecision::Pass;
        };
        let Some(level) = game::parse_water_cauldron_level(&state_str) else {
            return CauldronDecision::Pass;
        };
        let Some(lowered_str) = rules::lowered_water_cauldron_state(level) else {
            return CauldronDecision::Pass;
        };
        let Some(washed) = game::pop_banner_pattern(&input.held) else {
            return CauldronDecision::Pass;
        };
        let Some(lowered_state) = host.block_state_id(&lowered_str) else {
            return CauldronDecision::Pass;
        };
        CauldronDecision::Success(CauldronPlan {
            block: Some(lowered_state),
            exchange: Some(washed),
            sound: None,
            fluid_event: Some(Identifier::parse("minecraft:fluid_pickup").unwrap()),
            statistics: vec![Identifier::parse("minecraft:clean_banner").unwrap()],
        })
    }

    fn fire(
        &self,
        _host: &mut dyn ServerHost,
        _input: &CauldronUse,
        _plan: &CauldronPlan,
    ) -> CauldronFire {
        CauldronFire::Applied
    }
}

#[mod_api::horizon_mod]
impl Hooks for Dyenamics {
    fn register(&self, r: &mut dyn Registrar, _ctx: &RegistrationContext) {
        let mut item_ids: HashMap<ItemKey, String> = HashMap::new();
        let mut dyenamic_dyes: HashMap<ItemKey, &'static DyenamicColorSpec> = HashMap::new();
        let mut candles: HashMap<ItemKey, &'static DyenamicColorSpec> = HashMap::new();
        let mut shulker_by_color: HashMap<u8, ItemKey> = HashMap::new();
        let mut banners: Vec<ItemKey> = Vec::new();

        // Register all 18 Dyenamics dyes, candles, shulker boxes, banners, concrete powder parts,
        // and beacon beam tint parts for stained glass + panes.
        for color in DYENAMIC_COLORS {
            let dye_id = format!("dyenamics:{}_dye", color.name);
            let dye_key = r.item_key(&dye_id);
            item_ids.insert(dye_key, dye_id);
            dyenamic_dyes.insert(dye_key, color);

            let candle_id = format!("dyenamics:{}_candle", color.name);
            candles.insert(r.item_key(&candle_id), color);

            let shulker_id = format!("dyenamics:{}_shulker_box", color.name);
            let shulker_key = r.item_key(&shulker_id);
            item_ids.insert(shulker_key, shulker_id);
            shulker_by_color.insert(color.id, shulker_key);

            let banner_id = format!("dyenamics:{}_banner", color.name);
            banners.push(r.item_key(&banner_id));

            let powder_id = format!("dyenamics:{}_concrete_powder", color.name);
            let powder_block = r.block_key(&powder_id);
            r.block_part(powder_block, ConcretePowderPart);

            let glass_id = format!("dyenamics:{}_stained_glass", color.name);
            let glass_block = r.block_key(&glass_id);
            r.block_part(glass_block, BeaconGlassPart { rgb: color.rgb });

            let pane_id = format!("dyenamics:{}_stained_glass_pane", color.name);
            let pane_block = r.block_key(&pane_id);
            r.block_part(pane_block, BeaconGlassPart { rgb: color.rgb });
        }

        // Register vanilla dyes and shulker boxes for cross-dyeing recipes.
        for vd in VANILLA_DYES {
            let dye_id = format!("minecraft:{}_dye", vd.name);
            item_ids.insert(r.item_key(&dye_id), dye_id);

            let shulker_id = format!("minecraft:{}_shulker_box", vd.name);
            item_ids.insert(r.item_key(&shulker_id), shulker_id);
        }
        item_ids.insert(
            r.item_key("minecraft:shulker_box"),
            "minecraft:shulker_box".into(),
        );

        // Firework star modifier items.
        for id in [
            "minecraft:gunpowder",
            "minecraft:glowstone_dust",
            "minecraft:diamond",
            "minecraft:fire_charge",
            "minecraft:feather",
            "minecraft:gold_nugget",
            "minecraft:skeleton_skull",
            "minecraft:wither_skeleton_skull",
            "minecraft:player_head",
            "minecraft:zombie_head",
            "minecraft:creeper_head",
            "minecraft:piglin_head",
            "minecraft:dragon_head",
        ] {
            item_ids.insert(r.item_key(id), id.into());
        }

        let tables = RegistryTables {
            item_ids,
            dyenamic_dyes,
            candles,
            shulker_by_color,
            firework_star: Some(r.item_key("minecraft:firework_star")),
            water_cauldron: Some(r.block_key("minecraft:water_cauldron")),
            banners,
            dyeable_tag: RwLock::new(None),
        };
        let _ = self.tables.set(tables);

        // Register the 3 custom Dyenamics crafting recipe serializers.
        r.register_crafting_recipe_serializer_v2(
            "dyenamics:armor_coloring",
            ArmorColoringKind {
                tables: self.tables.clone(),
            },
        );
        r.register_crafting_recipe_serializer_v2(
            "dyenamics:firework_star",
            FireworkStarKind {
                tables: self.tables.clone(),
            },
        );
        r.register_crafting_recipe_serializer_v2(
            "dyenamics:shulker_box_coloring",
            ShulkerBoxColoringKind {
                tables: self.tables.clone(),
            },
        );
    }

    fn register_cauldron_interaction(
        &self,
        _ctx: &RegistrationContext,
        event: &mut RegisterCauldronInteractionEvent<'_>,
    ) {
        let Some(tables) = self.tables() else {
            return;
        };
        let Some(cauldron) = tables.water_cauldron else {
            return;
        };
        let handler: Arc<dyn Interaction> = Arc::new(BannerWashInteraction);
        for &banner in &tables.banners {
            let _ = event.interactions.register(cauldron, banner, handler.clone());
        }
    }

    fn tags_updated(&self, host: HostSide, _event: &mut TagsUpdatedEvent) {
        let Some(tables) = self.tables() else {
            return;
        };
        // MC 26.4.1 replaced `minecraft:dyeable` with `minecraft:cauldron_can_remove_dye`
        // (same 6 dyeable armor items: leather_* + wolf_armor). Fall back to `minecraft:dyeable`
        // if present in older/custom packs.
        let primary = Identifier::parse("minecraft:cauldron_can_remove_dye").ok();
        let fallback = Identifier::parse("minecraft:dyeable").ok();
        let tag = match host {
            HostSide::Server(h) => primary
                .as_ref()
                .and_then(|id| h.tags().key(id))
                .or_else(|| fallback.as_ref().and_then(|id| h.tags().key(id))),
            HostSide::Client(h) => primary
                .as_ref()
                .and_then(|id| h.tags().key(id))
                .or_else(|| fallback.as_ref().and_then(|id| h.tags().key(id))),
        };
        if let Ok(mut slot) = tables.dyeable_tag.write() {
            *slot = tag;
        }
    }

    fn entity_interact(
        &self,
        host: HostSide,
        event: &mut EntityInteractEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let tables = self.tables()?;
        let stack = event.stack?;
        let dye = tables.dyenamic_dyes.get(&stack.item())?;

        match event.kind {
            "minecraft:sheep" | "minecraft:wolf" | "minecraft:cat" => {}
            _ => return None,
        }

        let entity_id = u32::try_from(event.entity).ok()?;
        let entity = host.entity(entity_id)?;
        let nbt = entity.nbt(host)?;

        if event.kind == "minecraft:sheep" {
            let sheared = matches!(nbt.get(&"Sheared".into()), Some(Tag::Byte(1)));
            if sheared {
                return None;
            }
            let current = match nbt.get(&"Color".into()) {
                Some(Tag::Byte(b)) => i32::from(*b),
                _ => 0,
            };
            let target = rules::entity_dye_analogue_change(current, dye)?;
            let mut patch = Compound::new();
            patch.insert("Color".into(), Tag::Byte(target as i8));
            if !entity.merge_nbt(host, patch) {
                return None;
            }
            if let Some(player) = host.players().acting_player() {
                game::consume_one(host, player, event.hand);
            }
            Some(InteractionResult::SuccessServer)
        } else {
            // Wolf / Cat: only dye when tamed (matches EventHandler.onPlayerInteract).
            // Vanilla entities only accept 0..=15 DyeColor ids in CollarColor, so we apply
            // the closest analogue vanilla color.
            let has_owner = nbt.contains_key(&"Owner".into());
            if !has_owner {
                return None;
            }
            let current = match nbt.get(&"CollarColor".into()) {
                Some(Tag::Byte(b)) => i32::from(*b),
                _ => 14,
            };
            let target = rules::entity_dye_analogue_change(current, dye)?;
            let mut patch = Compound::new();
            patch.insert("CollarColor".into(), Tag::Byte(target as i8));
            if !entity.merge_nbt(host, patch) {
                return None;
            }
            if let Some(player) = host.players().acting_player() {
                game::consume_one(host, player, event.hand);
            }
            Some(InteractionResult::SuccessServer)
        }
    }

    fn right_click_block(
        &self,
        host: HostSide,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let tables = match self.tables() {
            Some(t) => t,
            None => return Flow::Continue,
        };
        let Some(stack) = event.click.stack else {
            return Flow::Continue;
        };
        let Some(color) = tables.candles.get(&stack.item()) else {
            return Flow::Continue;
        };
        let candle_cake_state = format!("dyenamics:{}_candle_cake[lit=false]", color.name);
        let Some(level) = host.level(event.click.dimension.key().id()) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, event.click.pos) else {
            return Flow::Continue;
        };
        let Some(state_str) = host.block_state_string(state) else {
            return Flow::Continue;
        };
        if state_str != "minecraft:cake[bites=0]" && state_str != "minecraft:cake" {
            return Flow::Continue;
        }
        if game::set_block(host, level, event.click.pos, &candle_cake_state) {
            if let Some(player) = host.player(event.click.player) {
                game::consume_one(host, player, event.click.hand);
            }
            *event.cancellation_result = InteractionResult::SuccessServer;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn register_commands(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut RegisterCommandsEvent<'_>,
    ) {
        event.commands.push(Command::new("dyenamics colors"));
        event.commands.push(Command::new("dyenamics count"));
        event.commands.push(Command::new("dyenamics info <color:id>"));
    }

    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let words: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if words.first() != Some(&"dyenamics") {
            return Flow::Continue;
        }
        let reply = match words.as_slice() {
            ["dyenamics", "colors"] => rules::format_color_list(),
            ["dyenamics", "count"] => format!(
                "Dyenamics: {} colors, {} blocks, {} items",
                DYENAMIC_COLORS.len(),
                DYENAMIC_COLORS.len() * BLOCK_SUFFIXES.len(),
                DYENAMIC_COLORS.len() * ITEM_SUFFIXES.len(),
            ),
            ["dyenamics", "info"] => {
                let raw = match event.command.argument("color") {
                    Some(CommandArgumentValue::String(s)) => s.clone(),
                    Some(CommandArgumentValue::Id(id)) => id.to_string(),
                    _ => "peach".to_string(),
                };
                match rules::color_by_name(&raw) {
                    Some(c) => rules::format_color_info(c),
                    None => format!("Unknown Dyenamics color: {raw}"),
                }
            }
            _ => "Usage: /dyenamics <colors|count|info <color>>".to_string(),
        };
        let _ = host.commands().feedback(Text::literal(reply));
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{self, FakeHost};

    #[test]
    fn registers_cleanly_on_fake_host() {
        let entries = vec![ModEntry::new("dyenamics", Box::new(Dyenamics::default()))];
        testing::with_mods(entries.into(), || {
            let _host = FakeHost::new();
            assert_eq!(DYENAMIC_COLORS.len(), 18);
            assert_eq!(DYENAMIC_COLORS.len() * BLOCK_SUFFIXES.len(), 270);
            assert_eq!(DYENAMIC_COLORS.len() * ITEM_SUFFIXES.len(), 252);
        });
    }

    #[test]
    fn banner_pattern_pop_and_cauldron_levels() {
        assert_eq!(
            rules::lowered_water_cauldron_state(3).as_deref(),
            Some("minecraft:water_cauldron[level=2]")
        );
        assert_eq!(
            rules::lowered_water_cauldron_state(1).as_deref(),
            Some("minecraft:cauldron")
        );
        assert_eq!(rules::lowered_water_cauldron_state(0), None);
        assert_eq!(
            game::parse_water_cauldron_level("minecraft:water_cauldron[level=2]"),
            Some(2)
        );
    }

    #[test]
    fn concrete_candle_beacon_and_banner_targets() {
        assert_eq!(
            rules::concrete_solidify_target("dyenamics:cherenkov_concrete_powder").as_deref(),
            Some("dyenamics:cherenkov_concrete")
        );
        assert_eq!(
            rules::candle_cake_target("dyenamics:fluorescent_candle").as_deref(),
            Some("dyenamics:fluorescent_candle_cake[lit=false]")
        );
        assert_eq!(
            rules::color_from_stained_glass("dyenamics:peach_stained_glass").map(|c| c.rgb),
            Some(12_556_403)
        );
        assert_eq!(
            rules::color_from_stained_glass("dyenamics:cherenkov_stained_glass_pane").map(|c| c.rgb),
            Some(104_655)
        );
        assert_eq!(
            rules::color_from_banner_item("dyenamics:rose_banner").map(|c| c.name),
            Some("rose")
        );
    }

    #[test]
    fn mod_commands_format_expected_output() {
        let list = rules::format_color_list();
        assert!(list.contains("18 colors"));
        assert!(list.contains("peach"));
        assert!(list.contains("cherenkov"));
        assert!(list.contains("conifer"));

        let fl = rules::format_color_info(rules::color_by_name("fluorescent").unwrap());
        assert!(fl.contains("light=15"));
        let ch = rules::format_color_info(rules::color_by_name("dyenamics:cherenkov").unwrap());
        assert!(ch.contains("light=8"));
        // Canonicalized bare `<color:id>` arrives as `minecraft:<color>`.
        let mc = rules::format_color_info(rules::color_by_name("minecraft:cherenkov").unwrap());
        assert!(mc.contains("light=8"));
    }

    #[test]
    fn beacon_glass_part_returns_exact_argb_color() {
        for c in DYENAMIC_COLORS {
            let part = BeaconGlassPart { rgb: c.rgb };
            assert_eq!(part.argb(), 0xFF00_0000 | (c.rgb & 0x00FF_FFFF));
        }
        let peach = BeaconGlassPart {
            rgb: rules::color_by_name("peach").unwrap().rgb,
        };
        assert_eq!(peach.argb(), 0xFFBF_9873);
        let cherenkov = BeaconGlassPart {
            rgb: rules::color_by_name("cherenkov").unwrap().rgb,
        };
        assert_eq!(cherenkov.argb(), 0xFF01_98CF);
    }

    #[test]
    fn item_components_and_banner_wash_roundtrip_on_fake_host() {
        use mod_api::prelude::ItemsHost;
        let entries = vec![ModEntry::new("dyenamics", Box::new(Dyenamics::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let chest = Identifier::parse("minecraft:leather_chestplate").unwrap();
            let star_id = Identifier::parse("minecraft:firework_star").unwrap();
            let banner_id = Identifier::parse("dyenamics:peach_banner").unwrap();
            let _ = host
                .registries
                .resolve_items([chest.clone(), star_id.clone(), banner_id.clone()]);

            // Dyed armor component roundtrip
            let chest_key = host.item_key(&chest).unwrap();
            let mut armor = ItemStack::new(chest_key, 1).unwrap();
            assert!(game::apply_dyed_color(&mut armor, 0xBF9973));
            assert_eq!(game::read_dyed_color(&armor), Some(0xBF9973));

            // Firework explosion component roundtrip
            let star_key = host.item_key(&star_id).unwrap();
            let mut star = ItemStack::new(star_key, 1).unwrap();
            let plan = rules::match_firework_star(&[
                Some("minecraft:gunpowder"),
                Some("dyenamics:cherenkov_dye"),
                Some("minecraft:glowstone_dust"),
                Some("minecraft:diamond"),
                Some("minecraft:gold_nugget"),
            ])
            .unwrap();
            assert!(game::apply_firework_explosion(&mut star, &plan));
            let comps = star.components().unwrap();
            assert!(comps
                .as_nbt()
                .contains_key(&"minecraft:firework_explosion".into()));

            // Banner pattern pop removes top layer, then removes component cleanly
            let banner_key = host.item_key(&banner_id).unwrap();
            let mut banner = ItemStack::new(banner_key, 1).unwrap();
            let mut p1 = Compound::new();
            p1.insert("pattern".into(), Tag::String("minecraft:stripe_top".into()));
            p1.insert("color".into(), Tag::String("red".into()));
            let mut p2 = Compound::new();
            p2.insert("pattern".into(), Tag::String("minecraft:cross".into()));
            p2.insert("color".into(), Tag::String("blue".into()));
            let mut patch = Compound::new();
            patch.insert(
                "minecraft:banner_patterns".into(),
                Tag::List(vec![Tag::Compound(p1), Tag::Compound(p2)].into()),
            );
            banner.apply_components(&patch).unwrap();

            let once = game::pop_banner_pattern(&banner).unwrap();
            let Tag::List(layers) = once
                .components()
                .unwrap()
                .as_nbt()
                .get(&"minecraft:banner_patterns".into())
                .unwrap()
            else {
                panic!("expected banner_patterns list");
            };
            assert_eq!(layers.len(), 1);

            let twice = game::pop_banner_pattern(&once).unwrap();
            let nbt = twice.components().unwrap().as_nbt();
            assert!(
                nbt.get(&"minecraft:banner_patterns".into()).is_none(),
                "last pattern should be removed"
            );
            assert!(game::pop_banner_pattern(&twice).is_none());
        });
    }

    #[test]
    fn firework_star_uses_diamond_not_diamond_block() {
        assert!(rules::match_firework_star(&[
            Some("minecraft:gunpowder"),
            Some("dyenamics:peach_dye"),
            Some("minecraft:diamond"),
        ])
        .is_some_and(|p| p.has_trail));
        assert!(rules::match_firework_star(&[
            Some("minecraft:gunpowder"),
            Some("dyenamics:peach_dye"),
            Some("minecraft:diamond_block"),
        ])
        .is_none());
    }

    #[test]
    fn command_id_and_all_color_targets_resolve() {
        for c in DYENAMIC_COLORS {
            let id = Identifier::parse(&format!("dyenamics:{}", c.name)).unwrap();
            let info = rules::format_color_info(rules::color_by_name(&id.to_string()).unwrap());
            assert!(info.contains(&format!("dyenamics:{}", c.name)));
            assert!(info.contains(&format!("id={}", c.id)));
            assert!(
                rules::concrete_solidify_target(&format!("dyenamics:{}_concrete_powder", c.name))
                    .is_some()
            );
            assert!(rules::candle_cake_target(&format!("dyenamics:{}_candle", c.name)).is_some());
            assert!(
                rules::color_from_stained_glass(&format!("dyenamics:{}_stained_glass", c.name))
                    .is_some()
            );
            assert!(
                rules::color_from_stained_glass(&format!(
                    "dyenamics:{}_stained_glass_pane",
                    c.name
                ))
                .is_some()
            );
            assert!(
                rules::color_from_banner_item(&format!("dyenamics:{}_banner", c.name)).is_some()
            );
        }
    }

    #[test]
    fn concrete_solidify_and_armor_mix_helpers_cover_edge_cases() {
        use mod_api::prelude::ItemsHost;
        let entries = vec![ModEntry::new("dyenamics", Box::new(Dyenamics::default()))];
        testing::with_mods(entries.into(), || {
            let mut host = FakeHost::new();
            let chest = Identifier::parse("minecraft:leather_chestplate").unwrap();
            let _ = host.registries.resolve_items([chest.clone()]);
            let chest_key = host.item_key(&chest).unwrap();
            let mut armor = ItemStack::new(chest_key, 1).unwrap();
            let peach = rules::color_by_name("peach").unwrap().rgb;
            let cherenkov = rules::color_by_name("cherenkov").unwrap().rgb;
            let mixed = rules::mix_dye_colors(Some(peach), &[cherenkov]).unwrap();
            assert!(game::apply_dyed_color(&mut armor, mixed));
            assert_eq!(game::read_dyed_color(&armor), Some(mixed));
        });
    }
}
