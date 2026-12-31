//! YUNG's Extras — the one `impl Hooks` at the crate root.
//!
//! NCLR's WASM ABI does not allow a guest to call `register_feature_type`:
//! custom worldgen runs in the engine's worker pool. The WASM package therefore
//! carries the 62 structure templates, loot tables, embedded template tables and
//! pure rules, while the eleven custom feature registrations and their placer
//! remain available to native builds and unit tests. The custom feature,
//! placed-feature and biome-modifier JSON files are preserved under
//! `src/native-worldgen/` as native/source reference instead of the active
//! `data/` pack.
//!
//! On native targets all eleven families register (`yungsextras:swamp_arch`,
//! `yungsextras:swamp_pillar`, `yungsextras:swamp_cubby`,
//! `yungsextras:swamp_double_arch`, `yungsextras:swamp_church`,
//! `yungsextras:swamp_ogre`, `yungsextras:desert_well`,
//! `yungsextras:desert_obelisk`, `yungsextras:desert_ruins_0`,
//! `yungsextras:desert_giant_torch`, `yungsextras:desert_chillzone`): their placer
//! replays the upstream features — surface walk, per-family corner refusals,
//! centred template, then the family's processor (`SwampFeatureProcessor`
//! including the candle branch for cubbies and church; `DesertWellProcessor`
//! for wells; none for obelisks and the Computed desert families) — over the
//! embedded template tables (`src/*_templates.rs`, generated from the shipped
//! `.nbt` files by the `tools/gen_*.py` scripts), because `FeatureContext` has
//! no template loader. Nothing registers a block, an item or an entity.
//!
//! `src/runtime.rs` is the port's catalogue and pure swamp rules; this file
//! is only the registration and the world-facing placer.
pub mod arch_templates;
pub mod church_templates;
pub mod computed_templates;
pub mod cubby_templates;
pub mod doublearch_templates;
pub mod obelisks_templates;
pub mod ogre_templates;
pub mod pillar_templates;
pub mod runtime;
pub mod wells_templates;

use mod_api::{Hooks, Registrar, RegistrationContext};
#[cfg(not(target_arch = "wasm32"))]
use mod_api::{
    BlockKey, BlockUpdateFlags, DatapackField, DatapackFieldKind, DatapackValue, FeatureContext,
    FeatureError, FeatureType,
};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;

#[derive(Default)]
struct Mod;

/// The swamp placer shared by the pillar and cubby feature types: stateless
/// apart from the block keys resolved at registration. Deterministic for a
/// given seed, origin, config and draws.
#[cfg(not(target_arch = "wasm32"))]
struct PillarPlacer {
    keys: HashMap<&'static str, BlockKey>,
    /// For the Computed desert families: the fixed template id this placer
    /// instance serves (their config is empty; `FeatureContext` exposes only
    /// the config, so the type identity rides on the placer itself).
    fixed: Option<&'static str>,
}

#[cfg(not(target_arch = "wasm32"))]
const PILLAR_OUTPUTS: &[&str] = &[
    "minecraft:stone_bricks",
    "minecraft:mossy_stone_bricks",
    "minecraft:cracked_stone_bricks",
    "minecraft:stone_brick_stairs",
    "minecraft:mossy_stone_brick_stairs",
    "minecraft:suspicious_sand",
    "minecraft:sand",
];

#[cfg(not(target_arch = "wasm32"))]
const FACINGS: [&str; 4] = ["north", "south", "west", "east"];

#[cfg(not(target_arch = "wasm32"))]
impl PillarPlacer {
    fn state(
        &self,
        context: &mut dyn FeatureContext,
        block: &str,
        props: &[(&str, &str)],
    ) -> Option<mod_api::BlockState> {
        let key = *self.keys.get(block)?;
        if props.is_empty() {
            Some(context.state(key))
        } else {
            Some(context.state_with(key, props))
        }
    }

    fn set(
        &self,
        context: &mut dyn FeatureContext,
        pos: [i32; 3],
        block: &str,
        props: &[(&str, &str)],
    ) -> bool {
        let Some(state) = self.state(context, block, props) else {
            return false;
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        context.set_block(pos, state, flags)
    }

    /// Upstream fill-down predicate, as the context can answer it: air, or a
    /// liquid block (water/lava by metadata name). Replaceable non-fluid
    /// blocks (tall grass and the like) are the recorded residue.
    fn fillable(&self, context: &mut dyn FeatureContext, pos: [i32; 3]) -> bool {
        let Some(state) = context.block(pos) else {
            return false;
        };
        if context.is_air(state) {
            return true;
        }
        context
            .metadata()
            .name(state.block())
            .is_ok_and(|name| name == "minecraft:water" || name == "minecraft:lava")
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl FeatureType for PillarPlacer {
    fn place(
        &self,
        context: &mut dyn FeatureContext,
        origin: [i32; 3],
    ) -> Result<bool, FeatureError> {
        let location: String = if let Some(id) = self.fixed {
            id.to_string()
        } else {
            match context.config().get("location").cloned() {
                Some(DatapackValue::Text(location)) => location,
                _ => return Ok(false),
            }
        };
        // One placer shape for all eleven families: normalise any table set to
        // (size, [(pos, block, props)], check_form) and run the identical
        // replay. Arch/double-arch check their feet only (+4 / +8 east), pillar
        // and cubby four corners (+3 square), church its +12/+4 square, ogre its
        // surface-level corners (no 4-down move upstream), wells their
        // 7-deep sand/diagonal test with the template centred 6 below,
        // obelisks their surface-level solid corners with the template
        // centred on the cell above the surface, and the three Computed
        // desert families their own surface-level solid cells (ruins centred
        // at the surface, torch/chillzone above).
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum CheckForm {
            Arch,
            Square,
            EastWest,
            Church,
            Ogre,
            Well,
            Obelisk,
            Ruins,
            Torch,
            Chillzone,
        }
        type View<'a> = (
            [i32; 3],
            Vec<([i32; 3], &'a str, &'a [(&'a str, &'a str)])>,
            CheckForm,
        );
        let view: View;
        if let Some(template) = runtime::arch_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::Arch,
            );
        } else if let Some(template) = runtime::pillar_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::Square,
            );
        } else if let Some(template) = runtime::cubby_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::Square,
            );
        } else if let Some(template) = runtime::double_arch_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::EastWest,
            );
        } else if let Some(template) = runtime::church_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::Church,
            );
        } else if let Some(template) = runtime::ogre_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::Ogre,
            );
        } else if let Some(template) = runtime::well_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::Well,
            );
        } else if let Some(template) = runtime::obelisk_template(&location) {
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                CheckForm::Obelisk,
            );
        } else if let Some(template) = runtime::computed_template(&location) {
            let form = if location.ends_with("ruins_0") {
                CheckForm::Ruins
            } else if location.ends_with("giant_torch") {
                CheckForm::Torch
            } else {
                CheckForm::Chillzone
            };
            view = (
                template.size,
                template
                    .blocks
                    .iter()
                    .map(|b| (b.pos, b.block, b.props))
                    .collect(),
                form,
            );
        } else {
            return Ok(false);
        }
        let (size, blocks, checks) = &view;
        let size = *size;
        let checks = *checks;
        let is_empty = |context: &mut dyn FeatureContext, pos: [i32; 3]| {
            context.block(pos).is_some_and(|s| context.is_air(s))
        };
        let surface = if checks == CheckForm::Well {
            runtime::well_surface(origin, &mut |pos| is_empty(context, pos))
        } else {
            runtime::pillar_surface(origin, &mut |pos| is_empty(context, pos))
        };
        if matches!(
            checks,
            CheckForm::Well
                | CheckForm::Obelisk
                | CheckForm::Ruins
                | CheckForm::Torch
                | CheckForm::Chillzone
        ) {
            // Upstream SAND-tag test at the surface block.
            let sand_tag = mod_api::Identifier::parse("minecraft:sand")
                .ok()
                .and_then(|id| mod_api::__private::tag_key(&id));
            let on_sand =
                sand_tag.is_some_and(|tag| context.block_in_tag(surface, tag) == Some(true));
            if !on_sand {
                return Ok(false);
            }
        }
        let corner_y = match checks {
            CheckForm::Well => surface[1] - 6,
            // Upstream: createTemplateFromCenter(..., surfacePos.above()).
            CheckForm::Obelisk | CheckForm::Torch | CheckForm::Chillzone => surface[1] + 1,
            _ => surface[1],
        };
        let corner = [surface[0] - size[0] / 2, corner_y, surface[2] - size[2] / 2];
        let clear = match checks {
            CheckForm::Arch => {
                runtime::arch_corners_clear(corner, &mut |pos| is_empty(context, pos))
            }
            CheckForm::EastWest => {
                runtime::double_arch_corners_clear(corner, &mut |pos| is_empty(context, pos))
            }
            CheckForm::Church => {
                runtime::church_corners_clear(corner, &mut |pos| is_empty(context, pos))
            }
            CheckForm::Square => {
                runtime::pillar_corners_clear(corner, &mut |pos| is_empty(context, pos))
            }
            CheckForm::Ogre => {
                runtime::ogre_corners_clear(corner, &mut |pos| is_empty(context, pos))
            }
            CheckForm::Well => {
                let radius = match context.config().get("radius") {
                    Some(DatapackValue::Int(r)) => *r as i32,
                    _ => 0,
                };
                runtime::well_deep_clear(surface, radius, &mut |pos| is_empty(context, pos))
            }
            CheckForm::Obelisk => runtime::obelisk_checks_ok(surface, &mut |pos| {
                context.block(pos).is_some_and(|s| !context.is_air(s))
                    && !self.fillable(context, pos)
            }),
            CheckForm::Ruins => runtime::ruins_checks_ok(surface, &mut |pos| {
                context.block(pos).is_some_and(|s| !context.is_air(s))
                    && !self.fillable(context, pos)
            }),
            CheckForm::Torch => runtime::torch_checks_ok(surface, &mut |pos| {
                context.block(pos).is_some_and(|s| !context.is_air(s))
                    && !self.fillable(context, pos)
            }),
            CheckForm::Chillzone => runtime::chillzone_checks_ok(surface, &mut |pos| {
                context.block(pos).is_some_and(|s| !context.is_air(s))
                    && !self.fillable(context, pos)
            }),
        };
        if !clear {
            return Ok(false);
        }
        let at = |rel: [i32; 3]| [corner[0] + rel[0], corner[1] + rel[1], corner[2] + rel[2]];
        // Phase 1: place the template as authored (Rotation/Mirror NONE).
        // Blocks no processor branch touches (cobblestone, walls, chiseled
        // brick, campfire) stay exactly as placed here: passthrough.
        let mut placed = false;
        for &(pos, block, props) in blocks {
            placed |= self.set(context, at(pos), block, props);
        }
        if checks == CheckForm::Well {
            // Phase 2 (wells): DesertWellProcessor, in upstream draw order.
            // Suspicious sand places as a block; its loot-table BE assignment
            // is blocked(FeatureContext::block_entity) — unbacked at this pin,
            // so brushed suspicious sand yields nothing (recorded deviation).
            let max_sus = runtime::sus_limit(context.random().next_int_bound(3));
            let mut sus_placed: i64 = 0;
            let mut changed: Vec<[i32; 3]> = Vec::new();
            for &(rel, _, _) in blocks
                .iter()
                .filter(|&&(_, b, _)| b == "minecraft:brown_stained_glass")
            {
                let pos = at(rel);
                if sus_placed < max_sus && runtime::brown_converts(context.random().next_float()) {
                    // Count only writes the world accepted: the pin's live
                    // feature world can refuse a set_block silently (false),
                    // observed hosted at the template base centre. A refused
                    // suspicious write falls back to sand and is retried by
                    // the ensure pass below.
                    if self.set(context, pos, "minecraft:suspicious_sand", &[]) {
                        sus_placed += 1;
                        continue;
                    }
                    placed |= self.set(context, pos, "minecraft:sand", &[]);
                    changed.push(pos);
                } else {
                    placed |= self.set(context, pos, "minecraft:sand", &[]);
                    changed.push(pos);
                }
            }
            for pos in &changed {
                if sus_placed >= 2 {
                    break;
                }
                if self.set(context, *pos, "minecraft:suspicious_sand", &[]) {
                    sus_placed += 1;
                }
            }
            let mut extra = runtime::sus_limit(context.random().next_int_bound(3));
            for &(rel, _, _) in blocks
                .iter()
                .filter(|&&(_, b, _)| b == "minecraft:yellow_stained_glass")
            {
                let pos = at(rel);
                if extra > 0 && runtime::yellow_converts(context.random().next_float()) {
                    if self.set(context, pos, "minecraft:suspicious_sand", &[]) {
                        extra -= 1;
                        continue;
                    }
                    placed |= self.set(context, pos, "minecraft:sand", &[]);
                } else {
                    placed |= self.set(context, pos, "minecraft:sand", &[]);
                }
            }
            return Ok(placed);
        }
        // Phase 2: SwampFeatureProcessor, in upstream order.
        for &(rel, _, _) in blocks
            .iter()
            .filter(|&&(_, b, _)| b == "minecraft:gray_stained_glass")
        {
            let pos = at(rel);
            let pick = runtime::brick_pick(context.random().next_float());
            placed |= self.set(context, pos, pick, &[]);
            let mut below = [pos[0], pos[1] - 1, pos[2]];
            while self.fillable(context, below) {
                let fill_pick = runtime::brick_pick(context.random().next_float());
                placed |= self.set(context, below, fill_pick, &[]);
                below[1] -= 1;
            }
        }
        for &(rel, _, _) in blocks
            .iter()
            .filter(|&&(_, b, _)| b == "minecraft:light_gray_stained_glass")
        {
            let mossy = runtime::stairs_pick_mossy(context.random().next_float());
            let facing = FACINGS[(context.random().next_int_bound(4).max(0) as usize) % 4];
            let id = if mossy {
                "minecraft:mossy_stone_brick_stairs"
            } else {
                "minecraft:stone_brick_stairs"
            };
            let props: [(&str, &str); 4] = [
                ("facing", facing),
                ("half", "bottom"),
                ("shape", "straight"),
                ("waterlogged", "false"),
            ];
            placed |= self.set(context, at(rel), id, &props);
        }
        for &(rel, _, _) in blocks
            .iter()
            .filter(|&&(_, b, _)| b == "minecraft:stone_bricks")
        {
            let pick = runtime::brick_pick(context.random().next_float());
            placed |= self.set(context, at(rel), pick, &[]);
        }
        for &(rel, _, props) in blocks
            .iter()
            .filter(|&&(_, b, _)| b == "minecraft:stone_brick_stairs")
        {
            let id = if runtime::stairs_pick_mossy(context.random().next_float()) {
                "minecraft:mossy_stone_brick_stairs"
            } else {
                "minecraft:stone_brick_stairs"
            };
            placed |= self.set(context, at(rel), id, props);
        }
        // Candle branch (cubbies only; pillar templates carry none): upstream
        // draw order per candle is count, lit, colour.
        for &(rel, _, _) in blocks
            .iter()
            .filter(|&&(_, b, _)| b == "minecraft:green_candle")
        {
            let candles = runtime::candle_count(context.random().next_int_bound(4));
            let lit = runtime::candle_lit(context.random().next_float());
            let colour = runtime::candle_colour(context.random().next_int_bound(8));
            let candles_text = match candles {
                1 => "1",
                2 => "2",
                3 => "3",
                _ => "4",
            };
            let props: [(&str, &str); 3] = [
                ("candles", candles_text),
                ("lit", if lit { "true" } else { "false" }),
                ("waterlogged", "false"),
            ];
            placed |= self.set(context, at(rel), colour, &props);
        }
        Ok(placed)
    }
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        #[cfg(target_arch = "wasm32")]
        let _ = (registrar, _context);
        #[cfg(not(target_arch = "wasm32"))]
        {
        let mut keys: HashMap<&'static str, BlockKey> = HashMap::new();
        for id in PILLAR_OUTPUTS {
            keys.insert(id, registrar.block_key(id));
        }
        for id in runtime::CANDLE_COLOURS {
            keys.insert(id, registrar.block_key(id));
        }
        for template in pillar_templates::PILLARS {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in arch_templates::ARCHES {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in cubby_templates::CUBBIES {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in doublearch_templates::DOUBLE_ARCHES {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in church_templates::CHURCHES {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in ogre_templates::OGRES {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in computed_templates::COMPUTED {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in obelisks_templates::OBELISKS {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        for template in wells_templates::WELLS {
            for block in template.blocks {
                keys.entry(block.block)
                    .or_insert_with(|| registrar.block_key(block.block));
            }
        }
        let location_field = || {
            vec![DatapackField::required(
                "location",
                DatapackFieldKind::Identifier,
            )]
        };
        registrar.register_feature_type(
            "swamp_arch",
            location_field(),
            PillarPlacer {
                keys: keys.clone(),
                fixed: None,
            },
        );
        registrar.register_feature_type(
            "swamp_pillar",
            location_field(),
            PillarPlacer {
                keys: keys.clone(),
                fixed: None,
            },
        );
        registrar.register_feature_type(
            "swamp_cubby",
            location_field(),
            PillarPlacer {
                keys: keys.clone(),
                fixed: None,
            },
        );
        registrar.register_feature_type(
            "swamp_double_arch",
            location_field(),
            PillarPlacer {
                keys: keys.clone(),
                fixed: None,
            },
        );
        registrar.register_feature_type(
            "swamp_church",
            location_field(),
            PillarPlacer {
                keys: keys.clone(),
                fixed: None,
            },
        );
        registrar.register_feature_type(
            "swamp_ogre",
            location_field(),
            PillarPlacer {
                keys: keys.clone(),
                fixed: None,
            },
        );
        registrar.register_feature_type(
            "desert_obelisk",
            location_field(),
            PillarPlacer {
                keys: keys.clone(),
                fixed: None,
            },
        );
        // Computed desert families: NoneFeatureConfiguration upstream — no
        // fields; the fixed template rides on the placer instance.
        registrar.register_feature_type(
            "desert_ruins_0",
            vec![],
            PillarPlacer {
                keys: keys.clone(),
                fixed: Some("yungsextras:desert/misc/ruins_0"),
            },
        );
        registrar.register_feature_type(
            "desert_giant_torch",
            vec![],
            PillarPlacer {
                keys: keys.clone(),
                fixed: Some("yungsextras:desert/misc/giant_torch"),
            },
        );
        registrar.register_feature_type(
            "desert_chillzone",
            vec![],
            PillarPlacer {
                keys: keys.clone(),
                fixed: Some("yungsextras:desert/misc/chillzone"),
            },
        );
        registrar.register_feature_type(
            "desert_well",
            vec![
                DatapackField::required("location", DatapackFieldKind::Identifier),
                DatapackField::required("radius", DatapackFieldKind::Int { min: 0, max: 16 }),
            ],
            PillarPlacer { keys, fixed: None },
        );
        }
    }
}
