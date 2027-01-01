//! Clean port: common config/material reload registration; tool gameplay is unfinished.
mod tables;
mod materials;
mod damage_vanilla;
mod instrument_tags;
mod damage_tags;
mod damaging;
mod dyeing;
mod banner_modifier;
mod armor_trim;
mod protection;
mod protection_hook;
mod mob_effect_ticks;
mod teleport_dodge;
mod tool_damage_hook;
mod material_traits;
mod modifier_entries;
mod modifier_module_types;
mod formula;
mod material_recipes;
mod modifier_recipes;
mod modifier_repair;
mod modifier_removal;
mod table_recipes;
mod overslime;
mod overgrowth;
mod worktable_recipes;
mod worktable_menu;
mod part_builder_menu;
mod part_builder_recipes;
mod tool_predicate;
mod modifier_modules;
mod modifiers;
mod mob_equipment;
mod enchantment_map;
mod enchantment_converting;
mod material_stats;
mod material_snapshot;
mod material_sync;
mod model_flags;
mod tool_materials;
mod tool_stats;
mod tool_definitions;
mod tool_rebuild;
mod tool_stack;
mod tool_tank;
mod tool_damage;
mod tool_repair;
mod tool_swap;
mod tool_build;
mod tool_parts;
mod armor_textures;
mod armor_worn;
mod tool_mining;
mod mining_speed;
mod melee_damage;
mod entity_facts;
mod conditional_stat;
mod conducting;
mod knockback;
mod punch;
mod projectile_modules;
mod shoot_hook;
mod flight_hook;
mod throwing_hook;
mod tank_hook;
mod sling_modules;
mod sling_hook;
mod bounce;
mod fireball_hook;
mod potion_contents;
mod blocking_hook;
mod brush;
mod brush_hook;
mod walk_hook;
mod replace_fluid;
mod weapon_effect;
mod thorns;
mod hit_actions;
mod lifesteal;
mod lifesteal_hook;
mod monster_melee;
mod dragon_scales;
mod capacity;
mod effect_immunity;
mod tool_inventory;
mod effect_immunity_hook;
mod unequip_hook;
mod update_health_hook;
mod max_armor;
mod max_armor_hook;
mod custom_attributes;
mod attribute_sync;
mod attribute_hooks;
mod experience_hook;
mod wearer_modules;
mod mob_disguise;
mod mob_disguise_hook;
mod weapon_effect_hook;
mod block_break_hook;
mod enderporting_hook;
mod harvest_hook;
mod smelting_hook;
mod strong_bones_hook;
mod severing;
mod severing_hook;
mod loot_injectors;
mod loot_modifiers;
mod loot_modifier_hook;
mod melee_hook;
mod melee_instrument;
mod kinetic_hook;
mod part_recycling;
mod damageable_recycling;
mod station_layouts;
mod station_layout_order;
mod tool_actions;
mod edible;
mod books;
mod hud;
mod edible_hook;
mod fishing_hook;
mod tool_action_hook;
mod place_fire_hook;
mod tool_slot;
mod tool_station;
mod station_menu;
mod tabbed_tables;
mod chests;
mod crafting_station;
mod break_speed_hook;
mod creative_parts;
mod creative_tools;
mod creative_fluids;
mod convention_tags;
mod creative;
mod conditions;
mod fluid_values;
mod fluid_defs;
mod render_data;
mod fluids;
mod fluid_transfers;
mod fluid_items;
mod heating;
mod fluid_ingredient;
mod melting_recipes;
mod casting_recipes;
mod fluid_recipes;
mod smeltery_data;
mod fluid_effects;
mod vanilla_fuels;
mod melter;
mod melter_menu;
mod melter_blocks;
mod world_blocks;
mod gadgets;
mod world_growth;
mod worldgen;
mod slime_entities;
mod trader;
mod alloyer;
mod alloyer_menu;
mod casting;
mod faucet;
mod channel;
mod casting_blocks;
mod multiblock;
mod smeltery_tank;
mod smeltery;
mod smeltery_menu;
mod smeltery_blocks;
mod tank;
mod fluid_world;
mod fluid_projectile;
mod fluid_cannon;
mod gauge;
mod lantern;
mod casting_tank;
mod proxy_tank;
mod smeltery_io;
mod rendering;
mod throwables;
mod glow_block;
mod piggyback;
mod config;
mod recipe_conditions;
mod recipe_removal;
mod common;
mod fancy_gadgets;
mod advancements;
mod shaped_materials;
mod retextured;
mod swapping_recipes;
mod material_render;
mod crafting_repair;
mod fov_hook;
mod crafting_modifier_repair;
mod crafting_overslime;
mod commands;
mod particles;
mod aoe;
mod armor_interact_hook;
mod quiver_hook;
mod sleeves_hook;
mod tool_behavior_hook;
mod tool_container_menu;

use mod_api::RegistrationContext;

/// Tinkers' Construct's loader entry on Horizon (new mod API). The type
/// carries no state: every behaviour is registered through PlutoLib's
/// public registries from the `register` hook, and the mod subscribes
/// to no game hook of its own — the new-API form of the old entry's
/// `pluto_lib::no_hooks()` return. The call list below is the old
/// `hooks()` body's, in its original order with its ordering comments
/// preserved verbatim; only this entry block is converted — the rest of
/// the crate is byte-identical to the authored edition (single-source
/// rule). Mods run in dependency order, so PlutoLib's registration
/// precedes this one.
#[derive(Default)]
pub struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, cx: &RegistrationContext) {
        // The registrations go into PlutoLib's own registries, not the
        // game's registrar; PlutoLib consumes them from its side of the
        // bridge. The two parameters are the hook's contract and are
        // intentionally unused here.
        let _ = registrar;
        let _ = cx;
        common::register();
        station_menu::register();
        chests::register();
        crafting_station::register();
        part_builder_menu::register();
        worktable_menu::register();
        melter_menu::register();
        melter_blocks::register();
        world_blocks::register();
        gadgets::register();
        world_growth::register();
        worldgen::register();
        slime_entities::register();
        trader::register();
        alloyer_menu::register();
        casting::register();
        faucet::register();
        channel::register();
        casting_blocks::register();
        smeltery_menu::register();
        smeltery_blocks::register();
        tank::register();
        fluid_projectile::register();
        fluid_cannon::register();
        gauge::register();
        lantern::register();
        casting_tank::register();
        proxy_tank::register();
        smeltery_io::register();
        rendering::register();
        throwables::register();
        sleeves_hook::register();
        glow_block::register();
        piggyback::register();
        creative::register();
        fluids::register();
        fluid_items::register();
        break_speed_hook::register();
        melee_hook::register();
        kinetic_hook::register();
        lifesteal_hook::register();
        monster_melee::register();
        mob_equipment::register();
        dragon_scales::register();
        tool_action_hook::register();
        place_fire_hook::register();
        harvest_hook::register();
        protection_hook::register();
        mob_effect_ticks::register();
        tool_damage_hook::register();
        weapon_effect_hook::register();
        shoot_hook::register();
        walk_hook::register();
        block_break_hook::register();
        enderporting_hook::register();
        smelting_hook::register();
        severing_hook::register();
        loot_modifier_hook::register();
        loot_injectors::register_hooks();
        effect_immunity_hook::register();
        unequip_hook::register();
        update_health_hook::register();
        max_armor_hook::register();
        custom_attributes::register();
        // After the custom attributes: the attribute sync publishes the values that tick keeps,
        // and the attribute hooks read them.
        attribute_sync::register();
        attribute_hooks::register();
        experience_hook::register();
        mob_disguise_hook::register();
        tool_behavior_hook::register();
        quiver_hook::register();
        armor_interact_hook::register();
        tool_container_menu::register();
        strong_bones_hook::register();
        edible_hook::register();
        fishing_hook::register();
        books::register();
        hud::register();
        // After the edible hook: the shield items' per-stack use is the combined blocking/eating one.
        blocking_hook::register();
        // After blocking: the usable tools' per-stack use is the composed eat/block/throw one, and the
        // in-flight modules and thrown tools bind on the projectile tellings.
        flight_hook::register();
        throwing_hook::register();
        // After throwing: the sling release callback (its use is composed into the throwing
        // hook's registration above).
        sling_hook::register();
        // After the sling: the bounce handler the sling leap adds and the fall handler drives.
        bounce::register();
        // After throwing: the brush stroke ticks (its use is composed into the throwing hook's
        // registration above, as the sling's is).
        brush_hook::register();
        tank_hook::register();
        fireball_hook::register();
        armor_worn::register();
        fancy_gadgets::register();
        advancements::register();
        shaped_materials::register();
        retextured::register();
        material_render::register();
        crafting_repair::register();
        recipe_conditions::register();
        fov_hook::register();
        crafting_modifier_repair::register();
        crafting_overslime::register();
        commands::register();
        particles::register();
    }
}
