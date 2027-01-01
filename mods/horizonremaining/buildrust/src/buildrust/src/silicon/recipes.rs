//! What the assembly table makes (`AssemblyRecipe.assemblyRecipes`, filled by `BuildRustTransport`,
//! `BuildRustSilicon.loadRecipes` and `ItemFacade.addFacade`).

/// One recipe: it takes one of each input and `mj` of laser power.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Recipe {
    pub out: &'static str,
    pub count: u32,
    pub mj: f32,
    pub inputs: &'static [&'static str],
}

const fn recipe(out: &'static str, count: u32, mj: f32, inputs: &'static [&'static str]) -> Recipe {
    Recipe {
        out,
        count,
        mj,
        inputs,
    }
}

/// `ItemFacade.addFacade`: this many structure pipes and one block make `FACADES` facades of it.
pub const FACADE_PIPES: u32 = 3;
pub const FACADES: u32 = 6;
pub const FACADE_MJ: f32 = 8_000.0;

#[rustfmt::skip]
pub const RECIPES: &[Recipe] = &[
    recipe("buildrust:pipe_wire_red", 8, 500.0, &["minecraft:red_dye", "minecraft:redstone", "minecraft:iron_ingot"]),
    recipe("buildrust:pipe_wire_blue", 8, 500.0, &["minecraft:lapis_lazuli", "minecraft:redstone", "minecraft:iron_ingot"]),
    recipe("buildrust:pipe_wire_green", 8, 500.0, &["minecraft:green_dye", "minecraft:redstone", "minecraft:iron_ingot"]),
    recipe("buildrust:pipe_wire_yellow", 8, 500.0, &["minecraft:yellow_dye", "minecraft:redstone", "minecraft:iron_ingot"]),
    recipe("buildrust:redstone_chipset", 1, 10_000.0, &["minecraft:redstone"]),
    recipe("buildrust:iron_chipset", 1, 20_000.0, &["minecraft:redstone", "minecraft:iron_ingot"]),
    recipe("buildrust:golden_chipset", 1, 40_000.0, &["minecraft:redstone", "minecraft:gold_ingot"]),
    recipe("buildrust:diamond_chipset", 1, 80_000.0, &["minecraft:redstone", "minecraft:diamond"]),
    recipe("buildrust:pulsating_chipset", 2, 40_000.0, &["minecraft:redstone", "minecraft:ender_pearl"]),
    recipe("buildrust:pipe_gate", 1, 20_000.0, &["buildrust:redstone_chipset"]),
    recipe("buildrust:pipe_gate_autarchic", 1, 10_000.0, &["buildrust:pipe_gate", "buildrust:pulsating_chipset", "buildrust:iron_chipset"]),
    recipe("buildrust:pipe_gate_iron_and", 1, 40_000.0, &["buildrust:iron_chipset", "buildrust:pipe_wire_red"]),
    recipe("buildrust:pipe_gate_autarchic_iron_and", 1, 20_000.0, &["buildrust:pipe_gate_iron_and", "buildrust:pulsating_chipset", "buildrust:iron_chipset"]),
    recipe("buildrust:pipe_gate_iron_or", 1, 40_000.0, &["buildrust:iron_chipset", "buildrust:pipe_wire_red"]),
    recipe("buildrust:pipe_gate_autarchic_iron_or", 1, 20_000.0, &["buildrust:pipe_gate_iron_or", "buildrust:pulsating_chipset", "buildrust:iron_chipset"]),
    recipe("buildrust:pipe_gate_gold_and", 1, 80_000.0, &["buildrust:golden_chipset", "buildrust:pipe_wire_red", "buildrust:pipe_wire_blue"]),
    recipe("buildrust:pipe_gate_autarchic_gold_and", 1, 40_000.0, &["buildrust:pipe_gate_gold_and", "buildrust:pulsating_chipset", "buildrust:iron_chipset"]),
    recipe("buildrust:pipe_gate_gold_or", 1, 80_000.0, &["buildrust:golden_chipset", "buildrust:pipe_wire_red", "buildrust:pipe_wire_blue"]),
    recipe("buildrust:pipe_gate_autarchic_gold_or", 1, 40_000.0, &["buildrust:pipe_gate_gold_or", "buildrust:pulsating_chipset", "buildrust:iron_chipset"]),
    recipe("buildrust:pipe_gate_diamond_and", 1, 160_000.0, &["buildrust:diamond_chipset", "buildrust:pipe_wire_red", "buildrust:pipe_wire_blue", "buildrust:pipe_wire_green", "buildrust:pipe_wire_yellow"]),
    recipe("buildrust:pipe_gate_autarchic_diamond_and", 1, 80_000.0, &["buildrust:pipe_gate_diamond_and", "buildrust:pulsating_chipset", "buildrust:iron_chipset"]),
    recipe("buildrust:pipe_gate_diamond_or", 1, 160_000.0, &["buildrust:diamond_chipset", "buildrust:pipe_wire_red", "buildrust:pipe_wire_blue", "buildrust:pipe_wire_green", "buildrust:pipe_wire_yellow"]),
    recipe("buildrust:pipe_gate_autarchic_diamond_or", 1, 80_000.0, &["buildrust:pipe_gate_diamond_or", "buildrust:pulsating_chipset", "buildrust:iron_chipset"]),
];
