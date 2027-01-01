// The conversion rule of Chisel Reborn's chisel, pure and game-free.
//
// Upstream keeps one *group* per material (`ChiselGroupLookup`), and the chisel writes a
// member of the group over the block it is used on (`ChiselItem.canMine`). This module is
// those groups for the families this port carries - `andesite`, `blackstone`,
// `nether_brick`, `white_wool`, `black_wool`, `blue_wool`, `brown_wool`, `cyan_wool`,
// `green_wool`, `gray_wool`, `light_blue_wool`, `light_gray_wool`, `lime_wool`,
// `magenta_wool`, `orange_wool`, `pink_wool`, `purple_wool`, `red_wool`, `yellow_wool`,
// `lapis_block`, `diamond_block`, `dirt`, `acacia_planks`, `birch_planks`, `crimson_planks`,
// `dark_oak_planks`, `emerald_block`, `gold_block`, `jungle_planks`, `oak_planks`,
// `spruce_planks`, `iron_block`, `glass`, `redstone_block`, `black_concrete`,
// `blue_concrete`, `brown_concrete`, `bricks`, `cobblestone`, `cyan_concrete`, `diorite`,
// `end_stone`, `glowstone`, `granite`, `gray_concrete`, `green_concrete`, `ice`,
// `light_blue_concrete`, `light_gray_concrete`, `lime_concrete`, `magenta_concrete`,
// `orange_concrete` and `pink_concrete` and `prismarine` and `purple_concrete` and `purpur`
// and `quartz` and `red_concrete` and `white_concrete` and `yellow_concrete` and
// `coal_block`
// and `stone`
// and `sandstone`
// and `red_sandstone`
// and `deepslate`
// - in the order the mod registers them, and the member that follows a given one.

/// The sound a conversion plays (`Chisel.CHISEL_SOUND_EVENT`, played by
/// `ChiselItem.chiselSound`): the jar's one sound event, declared in
/// `assets/chisel/sounds.json` and sampled by `assets/chisel/sounds/chisel_sound.ogg`.
pub const CHISEL_SOUND: &str = "chisel:chisel_sound";

/// The `andesite` group, in the order `VanillaChisel.Register` then `GeneratedRegister`
/// register it (`block/BlockRegister.java:7-11`; duplicates dropped keeping the first).
///
/// The first two are vanilla blocks: they are group members, so the chisel turns vanilla
/// andesite into a chisel variant and a variant back into vanilla andesite.
pub const ANDESITE_FAMILY: [&str; 34] = [
    "minecraft:andesite",
    "minecraft:polished_andesite",
    "chisel:array/andesite",
    "chisel:braid/andesite",
    "chisel:chaotic_bricks/andesite",
    "chisel:chaotic_medium/andesite",
    "chisel:chaotic_small/andesite",
    "chisel:circular/andesite",
    "chisel:cracked/andesite",
    "chisel:cracked_bricks/andesite",
    "chisel:cut/andesite",
    "chisel:dent/andesite",
    "chisel:encased_bricks/andesite",
    "chisel:french/andesite",
    "chisel:jellybean/andesite",
    "chisel:large_tile/andesite",
    "chisel:layer/andesite",
    "chisel:mosaic/andesite",
    "chisel:ornate/andesite",
    "chisel:panel/andesite",
    "chisel:pillar/andesite",
    "chisel:prism/andesite",
    "chisel:raw/andesite",
    "chisel:road/andesite",
    "chisel:slant/andesite",
    "chisel:small_bricks/andesite",
    "chisel:soft_bricks/andesite",
    "chisel:solid_bricks/andesite",
    "chisel:tiles_medium/andesite",
    "chisel:tiles_small/andesite",
    "chisel:triple_bricks/andesite",
    "chisel:twist/andesite",
    "chisel:weaver/andesite",
    "chisel:zag/andesite",
];

/// The `blackstone` group, in the order `VanillaChisel.Register` then `GeneratedRegister`
/// register it: the five vanilla blackstone forms first, then the family's one carried
/// style (`GeneratedRegister.java:104`, `Reg("blackstone", "pillar/blackstone")`).
///
/// `EzReg.Reg` adds `minecraft:blackstone` (the material's base block) to the group again
/// before the style; that duplicate is dropped, exactly as it is for andesite.
pub const BLACKSTONE_FAMILY: [&str; 6] = [
    "minecraft:blackstone",
    "minecraft:polished_blackstone",
    "minecraft:chiseled_polished_blackstone",
    "minecraft:polished_blackstone_bricks",
    "minecraft:cracked_polished_blackstone_bricks",
    "chisel:pillar/blackstone",
];

/// The `nether_brick` group, in the order `VanillaChisel.Register` then `GeneratedRegister`
/// register it: the three vanilla `nether_bricks` forms first (the group key is the plural
/// `nether_bricks`, `EzReg.java`'s special case), then the family's three generated styles
/// (`mosaic`, `pillar`, `slant`).
pub const NETHER_BRICK_FAMILY: [&str; 6] = [
    "minecraft:nether_bricks",
    "minecraft:chiseled_nether_bricks",
    "minecraft:cracked_nether_bricks",
    "chisel:mosaic/nether_brick",
    "chisel:pillar/nether_brick",
    "chisel:slant/nether_brick",
];

/// The `white_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:1267-1268`).
pub const WHITE_WOOL_FAMILY: [&str; 3] = [
    "minecraft:white_wool",
    "chisel:legacy/white_wool",
    "chisel:llama/white_wool",
];

/// The `black_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:102-103`).
pub const BLACK_WOOL_FAMILY: [&str; 3] = [
    "minecraft:black_wool",
    "chisel:legacy/black_wool",
    "chisel:llama/black_wool",
];

/// The `blue_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:137-138`).
pub const BLUE_WOOL_FAMILY: [&str; 3] = [
    "minecraft:blue_wool",
    "chisel:legacy/blue_wool",
    "chisel:llama/blue_wool",
];

/// The `brown_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:203-204`).
pub const BROWN_WOOL_FAMILY: [&str; 3] = [
    "minecraft:brown_wool",
    "chisel:legacy/brown_wool",
    "chisel:llama/brown_wool",
];

/// The `cyan_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:316-317`).
pub const CYAN_WOOL_FAMILY: [&str; 3] = [
    "minecraft:cyan_wool",
    "chisel:legacy/cyan_wool",
    "chisel:llama/cyan_wool",
];

/// The `green_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:632-633`).
pub const GREEN_WOOL_FAMILY: [&str; 3] = [
    "minecraft:green_wool",
    "chisel:legacy/green_wool",
    "chisel:llama/green_wool",
];

/// The `gray_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:598-599`).
pub const GRAY_WOOL_FAMILY: [&str; 3] = [
    "minecraft:gray_wool",
    "chisel:legacy/gray_wool",
    "chisel:llama/gray_wool",
];

/// The `light_blue_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:736-737`).
pub const LIGHT_BLUE_WOOL_FAMILY: [&str; 3] = [
    "minecraft:light_blue_wool",
    "chisel:legacy/light_blue_wool",
    "chisel:llama/light_blue_wool",
];

/// The `light_gray_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:770-771`).
pub const LIGHT_GRAY_WOOL_FAMILY: [&str; 3] = [
    "minecraft:light_gray_wool",
    "chisel:legacy/light_gray_wool",
    "chisel:llama/light_gray_wool",
];

/// The `lime_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:804-805`).
pub const LIME_WOOL_FAMILY: [&str; 3] = [
    "minecraft:lime_wool",
    "chisel:legacy/lime_wool",
    "chisel:llama/lime_wool",
];

/// The `magenta_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:838-839`).
pub const MAGENTA_WOOL_FAMILY: [&str; 3] = [
    "minecraft:magenta_wool",
    "chisel:legacy/magenta_wool",
    "chisel:llama/magenta_wool",
];

/// The `orange_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:889-890`).
pub const ORANGE_WOOL_FAMILY: [&str; 3] = [
    "minecraft:orange_wool",
    "chisel:legacy/orange_wool",
    "chisel:llama/orange_wool",
];

/// The `pink_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:923-924`).
pub const PINK_WOOL_FAMILY: [&str; 3] = [
    "minecraft:pink_wool",
    "chisel:legacy/pink_wool",
    "chisel:llama/pink_wool",
];

/// The `purple_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:989-990`).
pub const PURPLE_WOOL_FAMILY: [&str; 3] = [
    "minecraft:purple_wool",
    "chisel:legacy/purple_wool",
    "chisel:llama/purple_wool",
];

/// The `red_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:1122-1123`).
pub const RED_WOOL_FAMILY: [&str; 3] = [
    "minecraft:red_wool",
    "chisel:legacy/red_wool",
    "chisel:llama/red_wool",
];

/// The `yellow_wool` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` copies), then the family's two generated
/// styles (`legacy`, `llama`; `GeneratedRegister.java:1301-1302`).
pub const YELLOW_WOOL_FAMILY: [&str; 3] = [
    "minecraft:yellow_wool",
    "chisel:legacy/yellow_wool",
    "chisel:llama/yellow_wool",
];

/// The `lapis_block` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group), then the family's nine
/// generated styles (`GeneratedRegister.java:695-703`).
pub const LAPIS_BLOCK_FAMILY: [&str; 10] = [
    "minecraft:lapis_block",
    "chisel:chunky/lapis_block",
    "chisel:large_tile/lapis_block",
    "chisel:masonry/lapis_block",
    "chisel:ornate/lapis_block",
    "chisel:ornatelayer/lapis_block",
    "chisel:panel/lapis_block",
    "chisel:panelclassic/lapis_block",
    "chisel:smooth/lapis_block",
    "chisel:zelda/lapis_block",
];

/// The `diamond_block` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group), then the family's twelve
/// generated styles (`GeneratedRegister.java:367-378`).
pub const DIAMOND_BLOCK_FAMILY: [&str; 13] = [
    "minecraft:diamond_block",
    "chisel:bismuth/diamond_block",
    "chisel:cells/diamond_block",
    "chisel:crushed/diamond_block",
    "chisel:embossed/diamond_block",
    "chisel:four/diamond_block",
    "chisel:fourornate/diamond_block",
    "chisel:gem/diamond_block",
    "chisel:ornatelayer/diamond_block",
    "chisel:simple/diamond_block",
    "chisel:space/diamond_block",
    "chisel:spaceblack/diamond_block",
    "chisel:zelda/diamond_block",
];

/// The `dirt` group, in the order `EzReg.Reg` then `GeneratedRegister` register it: the
/// vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no dirt
/// entry), then the family's twelve generated styles (`GeneratedRegister.java:411-422`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:dirt`'s settings.
pub const DIRT_FAMILY: [&str; 13] = [
    "minecraft:dirt",
    "chisel:bricks/dirt",
    "chisel:bricks2/dirt",
    "chisel:bricks3/dirt",
    "chisel:chunky/dirt",
    "chisel:cobble/dirt",
    "chisel:happy/dirt",
    "chisel:horizontal/dirt",
    "chisel:layer/dirt",
    "chisel:panel/dirt",
    "chisel:reinforced/dirt",
    "chisel:reinforcedcobble/dirt",
    "chisel:vertical/dirt",
];

/// The `acacia_planks` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// acacia entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:10-23`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:acacia_planks`'s settings.
pub const ACACIA_PLANKS_FAMILY: [&str; 15] = [
    "minecraft:acacia_planks",
    "chisel:braid/acacia_planks",
    "chisel:crude_horizontal/acacia_planks",
    "chisel:crude_paneling/acacia_planks",
    "chisel:crude_vertical/acacia_planks",
    "chisel:encased/acacia_planks",
    "chisel:encased_large/acacia_planks",
    "chisel:encased_smooth/acacia_planks",
    "chisel:large/acacia_planks",
    "chisel:log_bordered/acacia_planks",
    "chisel:paneling/acacia_planks",
    "chisel:shipping_crate/acacia_planks",
    "chisel:smooth/acacia_planks",
    "chisel:stacked/acacia_planks",
    "chisel:vertical/acacia_planks",
];

/// The `birch_planks` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// birch entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:56-69`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:birch_planks`'s settings.
pub const BIRCH_PLANKS_FAMILY: [&str; 15] = [
    "minecraft:birch_planks",
    "chisel:braid/birch_planks",
    "chisel:crude_horizontal/birch_planks",
    "chisel:crude_paneling/birch_planks",
    "chisel:crude_vertical/birch_planks",
    "chisel:encased/birch_planks",
    "chisel:encased_large/birch_planks",
    "chisel:encased_smooth/birch_planks",
    "chisel:large/birch_planks",
    "chisel:log_bordered/birch_planks",
    "chisel:paneling/birch_planks",
    "chisel:shipping_crate/birch_planks",
    "chisel:smooth/birch_planks",
    "chisel:stacked/birch_planks",
    "chisel:vertical/birch_planks",
];

/// The `crimson_planks` group, in the order `EzReg.Reg` then `GeneratedRegister` register
/// it: the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// crimson entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:270-283`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:crimson_planks`'s settings.
pub const CRIMSON_PLANKS_FAMILY: [&str; 15] = [
    "minecraft:crimson_planks",
    "chisel:braid/crimson_planks",
    "chisel:crude_horizontal/crimson_planks",
    "chisel:crude_paneling/crimson_planks",
    "chisel:crude_vertical/crimson_planks",
    "chisel:encased/crimson_planks",
    "chisel:encased_large/crimson_planks",
    "chisel:encased_smooth/crimson_planks",
    "chisel:large/crimson_planks",
    "chisel:log_bordered/crimson_planks",
    "chisel:paneling/crimson_planks",
    "chisel:shipping_crate/crimson_planks",
    "chisel:smooth/crimson_planks",
    "chisel:stacked/crimson_planks",
    "chisel:vertical/crimson_planks",
];

/// The `dark_oak_planks` group, in the order `EzReg.Reg` then `GeneratedRegister` register
/// it: the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// dark-oak entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:318-331`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:dark_oak_planks`'s settings.
pub const DARK_OAK_PLANKS_FAMILY: [&str; 15] = [
    "minecraft:dark_oak_planks",
    "chisel:braid/dark_oak_planks",
    "chisel:crude_horizontal/dark_oak_planks",
    "chisel:crude_paneling/dark_oak_planks",
    "chisel:crude_vertical/dark_oak_planks",
    "chisel:encased/dark_oak_planks",
    "chisel:encased_large/dark_oak_planks",
    "chisel:encased_smooth/dark_oak_planks",
    "chisel:large/dark_oak_planks",
    "chisel:log_bordered/dark_oak_planks",
    "chisel:paneling/dark_oak_planks",
    "chisel:shipping_crate/dark_oak_planks",
    "chisel:smooth/dark_oak_planks",
    "chisel:stacked/dark_oak_planks",
    "chisel:vertical/dark_oak_planks",
];

/// The `emerald_block` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// emerald entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:423-436`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:emerald_block`'s settings.
pub const EMERALD_BLOCK_FAMILY: [&str; 15] = [
    "minecraft:emerald_block",
    "chisel:bismuth/emerald_block",
    "chisel:cells/emerald_block",
    "chisel:chunky/emerald_block",
    "chisel:circular/emerald_block",
    "chisel:four/emerald_block",
    "chisel:fourornate/emerald_block",
    "chisel:goldborder/emerald_block",
    "chisel:masonry/emerald_block",
    "chisel:ornate/emerald_block",
    "chisel:panel/emerald_block",
    "chisel:panelclassic/emerald_block",
    "chisel:prism/emerald_block",
    "chisel:smooth/emerald_block",
    "chisel:zelda/emerald_block",
];

/// The `gold_block` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no gold
/// entry), then the family's fourteen generated styles (`GeneratedRegister.java:520-533`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:gold_block`'s settings.
pub const GOLD_BLOCK_FAMILY: [&str; 15] = [
    "minecraft:gold_block",
    "chisel:brick/gold_block",
    "chisel:cart/gold_block",
    "chisel:coin_heads/gold_block",
    "chisel:coin_tails/gold_block",
    "chisel:crate_dark/gold_block",
    "chisel:crate_light/gold_block",
    "chisel:largeingot/gold_block",
    "chisel:plates/gold_block",
    "chisel:rivets/gold_block",
    "chisel:simple/gold_block",
    "chisel:smallingot/gold_block",
    "chisel:space/gold_block",
    "chisel:spaceblack/gold_block",
    "chisel:star/gold_block",
];

/// The `jungle_planks` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// jungle entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:681-694`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:jungle_planks`'s settings.
pub const JUNGLE_PLANKS_FAMILY: [&str; 15] = [
    "minecraft:jungle_planks",
    "chisel:braid/jungle_planks",
    "chisel:crude_horizontal/jungle_planks",
    "chisel:crude_paneling/jungle_planks",
    "chisel:crude_vertical/jungle_planks",
    "chisel:encased/jungle_planks",
    "chisel:encased_large/jungle_planks",
    "chisel:encased_smooth/jungle_planks",
    "chisel:large/jungle_planks",
    "chisel:log_bordered/jungle_planks",
    "chisel:paneling/jungle_planks",
    "chisel:shipping_crate/jungle_planks",
    "chisel:smooth/jungle_planks",
    "chisel:stacked/jungle_planks",
    "chisel:vertical/jungle_planks",
];

/// The `oak_planks` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no oak
/// entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:843-856`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:oak_planks`'s settings.
pub const OAK_PLANKS_FAMILY: [&str; 15] = [
    "minecraft:oak_planks",
    "chisel:braid/oak_planks",
    "chisel:crude_horizontal/oak_planks",
    "chisel:crude_paneling/oak_planks",
    "chisel:crude_vertical/oak_planks",
    "chisel:encased/oak_planks",
    "chisel:encased_large/oak_planks",
    "chisel:encased_smooth/oak_planks",
    "chisel:large/oak_planks",
    "chisel:log_bordered/oak_planks",
    "chisel:paneling/oak_planks",
    "chisel:shipping_crate/oak_planks",
    "chisel:smooth/oak_planks",
    "chisel:stacked/oak_planks",
    "chisel:vertical/oak_planks",
];

/// The `spruce_planks` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// spruce entry), then the family's fourteen generated styles
/// (`GeneratedRegister.java:1186-1199`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:spruce_planks`'s settings.
pub const SPRUCE_PLANKS_FAMILY: [&str; 15] = [
    "minecraft:spruce_planks",
    "chisel:braid/spruce_planks",
    "chisel:crude_horizontal/spruce_planks",
    "chisel:crude_paneling/spruce_planks",
    "chisel:crude_vertical/spruce_planks",
    "chisel:encased/spruce_planks",
    "chisel:encased_large/spruce_planks",
    "chisel:encased_smooth/spruce_planks",
    "chisel:large/spruce_planks",
    "chisel:log_bordered/spruce_planks",
    "chisel:paneling/spruce_planks",
    "chisel:shipping_crate/spruce_planks",
    "chisel:smooth/spruce_planks",
    "chisel:stacked/spruce_planks",
    "chisel:vertical/spruce_planks",
];

/// The `iron_block` group, in the order `EzReg.Reg` then `GeneratedRegister` register it:
/// the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// iron entry), then the family's fifteen generated styles
/// (`GeneratedRegister.java:666-680`).
///
/// Every style is a plain block (no `pillar`/`twist` name), copied from
/// `minecraft:iron_block`'s settings.
pub const IRON_BLOCK_FAMILY: [&str; 16] = [
    "minecraft:iron_block",
    "chisel:brick/iron_block",
    "chisel:coin_heads/iron_block",
    "chisel:coin_tails/iron_block",
    "chisel:crate_dark/iron_block",
    "chisel:crate_light/iron_block",
    "chisel:gears/iron_block",
    "chisel:largeingot/iron_block",
    "chisel:moon/iron_block",
    "chisel:plates/iron_block",
    "chisel:rivets/iron_block",
    "chisel:simple/iron_block",
    "chisel:smallingot/iron_block",
    "chisel:space/iron_block",
    "chisel:spaceblack/iron_block",
    "chisel:vents/iron_block",
];

/// The `glass` group, in the order `EzReg.Reg` then `GeneratedRegister` register it: the
/// vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no glass
/// entry), then the family's nineteen generated styles
/// (`GeneratedRegister.java:469-487`).
///
/// `EzReg` special-cases glass: the base is `Blocks.GLASS`, and every style is a
/// `TransparentBlock` copying glass's settings (`EzReg.java:44-45,57,68-69`), so the port
/// declares them on the `minecraft:glass` template - the one family whose template is a
/// transparent block rather than an opaque one. Every style is a plain block by name (no
/// `pillar`/`twist`), and the jar's blockstates give all nineteen a single empty variant.
pub const GLASS_FAMILY: [&str; 20] = [
    "minecraft:glass",
    "chisel:bubble/glass",
    "chisel:chinese/glass",
    "chisel:chinese2/glass",
    "chisel:chrono/glass",
    "chisel:dungeon/glass",
    "chisel:ironfencemodern/glass",
    "chisel:japanese/glass",
    "chisel:japanese2/glass",
    "chisel:light/glass",
    "chisel:noborder/glass",
    "chisel:ornatesteel/glass",
    "chisel:ornatesteel_old/glass",
    "chisel:screen/glass",
    "chisel:shale/glass",
    "chisel:steelframe/glass",
    "chisel:stone/glass",
    "chisel:streak/glass",
    "chisel:thick/glass",
    "chisel:thin/glass",
];

/// The `redstone_block` group, in the order `EzReg.Reg` then `GeneratedRegister` register
/// it: the vanilla block first (the base `EzReg` adds to the group; `VanillaChisel` has no
/// redstone entry), then the family's twenty-seven generated styles
/// (`GeneratedRegister.java:1124-1150`).
///
/// `EzReg.java:29-30,62-65` is this family's measured special case: a style whose name holds
/// `redstone` is a `RedstoneBlock` (or, with `pillar`/`twist`, the mod's own
/// `RedstonePillarBlock`), so every carried block emits redstone power 15 as the vanilla
/// block does. The port declares them on the `minecraft:redstone_block` template, which
/// carries that behaviour. The jar's blockstates give `pillar` and `twist` the `axis`
/// property; every other style has one empty variant.
pub const REDSTONE_BLOCK_FAMILY: [&str; 28] = [
    "minecraft:redstone_block",
    "chisel:array/redstone_block",
    "chisel:braid/redstone_block",
    "chisel:chaotic_medium/redstone_block",
    "chisel:chaotic_small/redstone_block",
    "chisel:circular/redstone_block",
    "chisel:cracked/redstone_block",
    "chisel:cracked_bricks/redstone_block",
    "chisel:dent/redstone_block",
    "chisel:encased_bricks/redstone_block",
    "chisel:french/redstone_block",
    "chisel:jellybean/redstone_block",
    "chisel:large_tile/redstone_block",
    "chisel:layer/redstone_block",
    "chisel:mosaic/redstone_block",
    "chisel:ornate/redstone_block",
    "chisel:panel/redstone_block",
    "chisel:pillar/redstone_block",
    "chisel:prism/redstone_block",
    "chisel:road/redstone_block",
    "chisel:slant/redstone_block",
    "chisel:small_bricks/redstone_block",
    "chisel:soft_bricks/redstone_block",
    "chisel:solid_bricks/redstone_block",
    "chisel:tiles_medium/redstone_block",
    "chisel:tiles_small/redstone_block",
    "chisel:triple_bricks/redstone_block",
    "chisel:twist/redstone_block",
];

/// The `black_concrete` group, in the order `EzReg.Reg` then `GeneratedRegister` register
/// it: the vanilla block first (the base `EzReg` copies), then the family's thirty-two
/// generated styles (`GeneratedRegister.java:70-101`).
///
/// `EzReg.java` has no special case for concrete: the base is
/// `Registries.BLOCK.get(Identifier.of("minecraft", individual[1]))` = `minecraft:black_concrete`,
/// and the two styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const BLACK_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:black_concrete",
    "chisel:array/black_concrete",
    "chisel:braid/black_concrete",
    "chisel:chaotic_bricks/black_concrete",
    "chisel:chaotic_medium/black_concrete",
    "chisel:chaotic_small/black_concrete",
    "chisel:circular/black_concrete",
    "chisel:cracked/black_concrete",
    "chisel:cracked_bricks/black_concrete",
    "chisel:cut/black_concrete",
    "chisel:dent/black_concrete",
    "chisel:encased_bricks/black_concrete",
    "chisel:french/black_concrete",
    "chisel:jellybean/black_concrete",
    "chisel:large_tile/black_concrete",
    "chisel:layer/black_concrete",
    "chisel:mosaic/black_concrete",
    "chisel:ornate/black_concrete",
    "chisel:panel/black_concrete",
    "chisel:pillar/black_concrete",
    "chisel:prism/black_concrete",
    "chisel:raw/black_concrete",
    "chisel:road/black_concrete",
    "chisel:slant/black_concrete",
    "chisel:small_bricks/black_concrete",
    "chisel:soft_bricks/black_concrete",
    "chisel:solid_bricks/black_concrete",
    "chisel:tiles_medium/black_concrete",
    "chisel:tiles_small/black_concrete",
    "chisel:triple_bricks/black_concrete",
    "chisel:twist/black_concrete",
    "chisel:weaver/black_concrete",
    "chisel:zag/black_concrete",
];

/// The `blue_concrete` group, in the order `EzReg.Reg` then `GeneratedRegister` register
/// it: the vanilla block first (the base `EzReg` copies), then the family's thirty-two
/// generated styles (`GeneratedRegister.java:70-101` is the black_concrete block of the same
/// shape; the blue one is the same style list in alphabetical order).
///
/// `EzReg.java` has no special case for concrete: the base is
/// `Registries.BLOCK.get(Identifier.of("minecraft", individual[1]))` = `minecraft:blue_concrete`,
/// and the two styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const BLUE_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:blue_concrete",
    "chisel:array/blue_concrete",
    "chisel:braid/blue_concrete",
    "chisel:chaotic_bricks/blue_concrete",
    "chisel:chaotic_medium/blue_concrete",
    "chisel:chaotic_small/blue_concrete",
    "chisel:circular/blue_concrete",
    "chisel:cracked/blue_concrete",
    "chisel:cracked_bricks/blue_concrete",
    "chisel:cut/blue_concrete",
    "chisel:dent/blue_concrete",
    "chisel:encased_bricks/blue_concrete",
    "chisel:french/blue_concrete",
    "chisel:jellybean/blue_concrete",
    "chisel:large_tile/blue_concrete",
    "chisel:layer/blue_concrete",
    "chisel:mosaic/blue_concrete",
    "chisel:ornate/blue_concrete",
    "chisel:panel/blue_concrete",
    "chisel:pillar/blue_concrete",
    "chisel:prism/blue_concrete",
    "chisel:raw/blue_concrete",
    "chisel:road/blue_concrete",
    "chisel:slant/blue_concrete",
    "chisel:small_bricks/blue_concrete",
    "chisel:soft_bricks/blue_concrete",
    "chisel:solid_bricks/blue_concrete",
    "chisel:tiles_medium/blue_concrete",
    "chisel:tiles_small/blue_concrete",
    "chisel:triple_bricks/blue_concrete",
    "chisel:twist/blue_concrete",
    "chisel:weaver/blue_concrete",
    "chisel:zag/blue_concrete",
];

/// The `brown_concrete` group, in the order `EzReg.Reg` then `GeneratedRegister` register
/// it: the vanilla block first (the base `EzReg` copies), then the family's thirty-two
/// generated styles (`GeneratedRegister.java:70-101` is the concrete registration block;
/// the brown one is the same style list in alphabetical order).
///
/// `EzReg.java` has no special case for concrete: the base is
/// `Registries.BLOCK.get(Identifier.of("minecraft", individual[1]))` = `minecraft:brown_concrete`,
/// and the two styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const BROWN_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:brown_concrete",
    "chisel:array/brown_concrete",
    "chisel:braid/brown_concrete",
    "chisel:chaotic_bricks/brown_concrete",
    "chisel:chaotic_medium/brown_concrete",
    "chisel:chaotic_small/brown_concrete",
    "chisel:circular/brown_concrete",
    "chisel:cracked/brown_concrete",
    "chisel:cracked_bricks/brown_concrete",
    "chisel:cut/brown_concrete",
    "chisel:dent/brown_concrete",
    "chisel:encased_bricks/brown_concrete",
    "chisel:french/brown_concrete",
    "chisel:jellybean/brown_concrete",
    "chisel:large_tile/brown_concrete",
    "chisel:layer/brown_concrete",
    "chisel:mosaic/brown_concrete",
    "chisel:ornate/brown_concrete",
    "chisel:panel/brown_concrete",
    "chisel:pillar/brown_concrete",
    "chisel:prism/brown_concrete",
    "chisel:raw/brown_concrete",
    "chisel:road/brown_concrete",
    "chisel:slant/brown_concrete",
    "chisel:small_bricks/brown_concrete",
    "chisel:soft_bricks/brown_concrete",
    "chisel:solid_bricks/brown_concrete",
    "chisel:tiles_medium/brown_concrete",
    "chisel:tiles_small/brown_concrete",
    "chisel:triple_bricks/brown_concrete",
    "chisel:twist/brown_concrete",
    "chisel:weaver/brown_concrete",
    "chisel:zag/brown_concrete",
];

/// The `bricks` group, in the order `EzReg.Reg` then `GeneratedRegister` register it: the
/// vanilla block first (the base `EzReg` copies), then the family's thirty-two generated
/// styles (`GeneratedRegister.java:139-170`).
///
/// `EzReg.java` has no special case for bricks: the base is
/// `Registries.BLOCK.get(Identifier.of("minecraft", "bricks"))` = `minecraft:bricks`, and the
/// two styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const BRICKS_FAMILY: [&str; 33] = [
    "minecraft:bricks",
    "chisel:array/bricks",
    "chisel:braid/bricks",
    "chisel:chaotic_bricks/bricks",
    "chisel:chaotic_medium/bricks",
    "chisel:chaotic_small/bricks",
    "chisel:circular/bricks",
    "chisel:cracked/bricks",
    "chisel:cracked_bricks/bricks",
    "chisel:cut/bricks",
    "chisel:dent/bricks",
    "chisel:encased_bricks/bricks",
    "chisel:french/bricks",
    "chisel:jellybean/bricks",
    "chisel:large_tile/bricks",
    "chisel:layer/bricks",
    "chisel:mosaic/bricks",
    "chisel:ornate/bricks",
    "chisel:panel/bricks",
    "chisel:pillar/bricks",
    "chisel:prism/bricks",
    "chisel:raw/bricks",
    "chisel:road/bricks",
    "chisel:slant/bricks",
    "chisel:small_bricks/bricks",
    "chisel:soft_bricks/bricks",
    "chisel:solid_bricks/bricks",
    "chisel:tiles_medium/bricks",
    "chisel:tiles_small/bricks",
    "chisel:triple_bricks/bricks",
    "chisel:twist/bricks",
    "chisel:weaver/bricks",
    "chisel:zag/bricks",
];

/// The `cobblestone` group, in the order `EzReg.Reg` then `GeneratedRegister` register it: the
/// vanilla block first (the base `EzReg` copies), then the family's thirty-two generated
/// styles (`GeneratedRegister.java:238-269`).
///
/// `EzReg.java` has no special case for cobblestone: the base is
/// `Registries.BLOCK.get(Identifier.of("minecraft", "cobblestone"))` =
/// `minecraft:cobblestone`, and the two styles whose name holds `pillar`/`twist` are
/// `PillarBlock`s - the jar's own blockstates give exactly those two the `axis` property.
pub const COBBLESTONE_FAMILY: [&str; 33] = [
    "minecraft:cobblestone",
    "chisel:array/cobblestone",
    "chisel:braid/cobblestone",
    "chisel:chaotic_bricks/cobblestone",
    "chisel:chaotic_medium/cobblestone",
    "chisel:chaotic_small/cobblestone",
    "chisel:circular/cobblestone",
    "chisel:cracked/cobblestone",
    "chisel:cracked_bricks/cobblestone",
    "chisel:cut/cobblestone",
    "chisel:dent/cobblestone",
    "chisel:encased_bricks/cobblestone",
    "chisel:french/cobblestone",
    "chisel:jellybean/cobblestone",
    "chisel:large_tile/cobblestone",
    "chisel:layer/cobblestone",
    "chisel:mosaic/cobblestone",
    "chisel:ornate/cobblestone",
    "chisel:panel/cobblestone",
    "chisel:pillar/cobblestone",
    "chisel:prism/cobblestone",
    "chisel:raw/cobblestone",
    "chisel:road/cobblestone",
    "chisel:slant/cobblestone",
    "chisel:small_bricks/cobblestone",
    "chisel:soft_bricks/cobblestone",
    "chisel:solid_bricks/cobblestone",
    "chisel:tiles_medium/cobblestone",
    "chisel:tiles_small/cobblestone",
    "chisel:triple_bricks/cobblestone",
    "chisel:twist/cobblestone",
    "chisel:weaver/cobblestone",
    "chisel:zag/cobblestone",
];

/// The `cyan_concrete` group, in the order `EzReg.Reg` then `GeneratedRegister` register it: the
/// vanilla block first (the base `EzReg` copies), then the family's thirty-two generated styles
/// (`GeneratedRegister.java:284-315`).
///
/// `EzReg.java` has no special case for concrete: the base is
/// `Registries.BLOCK.get(Identifier.of("minecraft", individual[1]))` = `minecraft:cyan_concrete`,
/// and the two styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const CYAN_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:cyan_concrete",
    "chisel:array/cyan_concrete",
    "chisel:braid/cyan_concrete",
    "chisel:chaotic_bricks/cyan_concrete",
    "chisel:chaotic_medium/cyan_concrete",
    "chisel:chaotic_small/cyan_concrete",
    "chisel:circular/cyan_concrete",
    "chisel:cracked/cyan_concrete",
    "chisel:cracked_bricks/cyan_concrete",
    "chisel:cut/cyan_concrete",
    "chisel:dent/cyan_concrete",
    "chisel:encased_bricks/cyan_concrete",
    "chisel:french/cyan_concrete",
    "chisel:jellybean/cyan_concrete",
    "chisel:large_tile/cyan_concrete",
    "chisel:layer/cyan_concrete",
    "chisel:mosaic/cyan_concrete",
    "chisel:ornate/cyan_concrete",
    "chisel:panel/cyan_concrete",
    "chisel:pillar/cyan_concrete",
    "chisel:prism/cyan_concrete",
    "chisel:raw/cyan_concrete",
    "chisel:road/cyan_concrete",
    "chisel:slant/cyan_concrete",
    "chisel:small_bricks/cyan_concrete",
    "chisel:soft_bricks/cyan_concrete",
    "chisel:solid_bricks/cyan_concrete",
    "chisel:tiles_medium/cyan_concrete",
    "chisel:tiles_small/cyan_concrete",
    "chisel:triple_bricks/cyan_concrete",
    "chisel:twist/cyan_concrete",
    "chisel:weaver/cyan_concrete",
    "chisel:zag/cyan_concrete",
];

/// The `diorite` group, in the order `VanillaChisel.Register` then `GeneratedRegister`
/// register it (`block/BlockRegister.java:7-11`; duplicates dropped keeping the first).
///
/// The first two are vanilla blocks - `VanillaChisel.java:43` registers `diorite` then
/// `polished_diorite` - so the chisel turns vanilla diorite into its polished form, the
/// polished form into a chisel variant, and a variant back into vanilla diorite.
/// `EzReg.java` has no special case for diorite: the base is `minecraft:diorite`, and the
/// two styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const DIORITE_FAMILY: [&str; 34] = [
    "minecraft:diorite",
    "minecraft:polished_diorite",
    "chisel:array/diorite",
    "chisel:braid/diorite",
    "chisel:chaotic_bricks/diorite",
    "chisel:chaotic_medium/diorite",
    "chisel:chaotic_small/diorite",
    "chisel:circular/diorite",
    "chisel:cracked/diorite",
    "chisel:cracked_bricks/diorite",
    "chisel:cut/diorite",
    "chisel:dent/diorite",
    "chisel:encased_bricks/diorite",
    "chisel:french/diorite",
    "chisel:jellybean/diorite",
    "chisel:large_tile/diorite",
    "chisel:layer/diorite",
    "chisel:mosaic/diorite",
    "chisel:ornate/diorite",
    "chisel:panel/diorite",
    "chisel:pillar/diorite",
    "chisel:prism/diorite",
    "chisel:raw/diorite",
    "chisel:road/diorite",
    "chisel:slant/diorite",
    "chisel:small_bricks/diorite",
    "chisel:soft_bricks/diorite",
    "chisel:solid_bricks/diorite",
    "chisel:tiles_medium/diorite",
    "chisel:tiles_small/diorite",
    "chisel:triple_bricks/diorite",
    "chisel:twist/diorite",
    "chisel:weaver/diorite",
    "chisel:zag/diorite",
];

/// The `end_stone` group: `VanillaChisel.java:31` registers `minecraft:end_stone` then
/// `minecraft:end_stone_bricks`, and `GeneratedRegister.java:437-468` adds the thirty-two
/// `chisel:<style>/end_stone` styles in file order (duplicates dropped keeping the first).
/// `EzReg.java` has no special case for end_stone: the base block is `minecraft:end_stone`,
/// and the styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const END_STONE_FAMILY: [&str; 34] = [
    "minecraft:end_stone",
    "minecraft:end_stone_bricks",
    "chisel:array/end_stone",
    "chisel:braid/end_stone",
    "chisel:chaotic_bricks/end_stone",
    "chisel:chaotic_medium/end_stone",
    "chisel:chaotic_small/end_stone",
    "chisel:circular/end_stone",
    "chisel:cracked/end_stone",
    "chisel:cracked_bricks/end_stone",
    "chisel:cut/end_stone",
    "chisel:dent/end_stone",
    "chisel:encased_bricks/end_stone",
    "chisel:french/end_stone",
    "chisel:jellybean/end_stone",
    "chisel:large_tile/end_stone",
    "chisel:layer/end_stone",
    "chisel:mosaic/end_stone",
    "chisel:ornate/end_stone",
    "chisel:panel/end_stone",
    "chisel:pillar/end_stone",
    "chisel:prism/end_stone",
    "chisel:raw/end_stone",
    "chisel:road/end_stone",
    "chisel:slant/end_stone",
    "chisel:small_bricks/end_stone",
    "chisel:soft_bricks/end_stone",
    "chisel:solid_bricks/end_stone",
    "chisel:tiles_medium/end_stone",
    "chisel:tiles_small/end_stone",
    "chisel:triple_bricks/end_stone",
    "chisel:twist/end_stone",
    "chisel:weaver/end_stone",
    "chisel:zag/end_stone",
];

/// The `glowstone` group, in the order `EzReg` then `GeneratedRegister` register it
/// (`GeneratedRegister.java:488-519`). `VanillaChisel` has no glowstone pair, and `EzReg`
/// special-cases only glass and ice, so the group is the base `minecraft:glowstone` the
/// registration adds first, then the thirty-two styles.
pub const GLOWSTONE_FAMILY: [&str; 33] = [
    "minecraft:glowstone",
    "chisel:array/glowstone",
    "chisel:bismuth/glowstone",
    "chisel:braid/glowstone",
    "chisel:chaotic_medium/glowstone",
    "chisel:chaotic_small/glowstone",
    "chisel:circular/glowstone",
    "chisel:cracked/glowstone",
    "chisel:cracked_bricks/glowstone",
    "chisel:dent/glowstone",
    "chisel:encased_bricks/glowstone",
    "chisel:french/glowstone",
    "chisel:jellybean/glowstone",
    "chisel:large_tile/glowstone",
    "chisel:large_tile_bismuth/glowstone",
    "chisel:layer/glowstone",
    "chisel:mosaic/glowstone",
    "chisel:neon/glowstone",
    "chisel:neon_panel/glowstone",
    "chisel:ornate/glowstone",
    "chisel:panel/glowstone",
    "chisel:pillar/glowstone",
    "chisel:prism/glowstone",
    "chisel:road/glowstone",
    "chisel:slant/glowstone",
    "chisel:small_bricks/glowstone",
    "chisel:soft_bricks/glowstone",
    "chisel:solid_bricks/glowstone",
    "chisel:tiles_medium/glowstone",
    "chisel:tiles_medium_bismuth/glowstone",
    "chisel:tiles_small/glowstone",
    "chisel:triple_bricks/glowstone",
    "chisel:twist/glowstone",
];

/// The `granite` group: `VanillaChisel.java:37` registers `minecraft:granite` then
/// `minecraft:polished_granite`, and `GeneratedRegister.java:534-565` adds the thirty-two
/// `chisel:<style>/granite` styles in file order (duplicates dropped keeping the first).
/// `EzReg.java` has no special case for granite: the base block is `minecraft:granite`, and
/// the styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const GRANITE_FAMILY: [&str; 34] = [
    "minecraft:granite",
    "minecraft:polished_granite",
    "chisel:array/granite",
    "chisel:braid/granite",
    "chisel:chaotic_bricks/granite",
    "chisel:chaotic_medium/granite",
    "chisel:chaotic_small/granite",
    "chisel:circular/granite",
    "chisel:cracked/granite",
    "chisel:cracked_bricks/granite",
    "chisel:cut/granite",
    "chisel:dent/granite",
    "chisel:encased_bricks/granite",
    "chisel:french/granite",
    "chisel:jellybean/granite",
    "chisel:large_tile/granite",
    "chisel:layer/granite",
    "chisel:mosaic/granite",
    "chisel:ornate/granite",
    "chisel:panel/granite",
    "chisel:pillar/granite",
    "chisel:prism/granite",
    "chisel:raw/granite",
    "chisel:road/granite",
    "chisel:slant/granite",
    "chisel:small_bricks/granite",
    "chisel:soft_bricks/granite",
    "chisel:solid_bricks/granite",
    "chisel:tiles_medium/granite",
    "chisel:tiles_small/granite",
    "chisel:triple_bricks/granite",
    "chisel:twist/granite",
    "chisel:weaver/granite",
    "chisel:zag/granite",
];

/// The `gray_concrete` group: `EzReg.java` has no special case for concrete and
/// `VanillaChisel.java` has no concrete entry (grep `concrete`: 0 hits), so the group is the
/// material's vanilla block (`Registries.BLOCK.get(minecraft:gray_concrete)`) followed by
/// `GeneratedRegister.java:566-597`'s thirty-two `chisel:<style>/gray_concrete` styles in file
/// order. The styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const GRAY_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:gray_concrete",
    "chisel:array/gray_concrete",
    "chisel:braid/gray_concrete",
    "chisel:chaotic_bricks/gray_concrete",
    "chisel:chaotic_medium/gray_concrete",
    "chisel:chaotic_small/gray_concrete",
    "chisel:circular/gray_concrete",
    "chisel:cracked/gray_concrete",
    "chisel:cracked_bricks/gray_concrete",
    "chisel:cut/gray_concrete",
    "chisel:dent/gray_concrete",
    "chisel:encased_bricks/gray_concrete",
    "chisel:french/gray_concrete",
    "chisel:jellybean/gray_concrete",
    "chisel:large_tile/gray_concrete",
    "chisel:layer/gray_concrete",
    "chisel:mosaic/gray_concrete",
    "chisel:ornate/gray_concrete",
    "chisel:panel/gray_concrete",
    "chisel:pillar/gray_concrete",
    "chisel:prism/gray_concrete",
    "chisel:raw/gray_concrete",
    "chisel:road/gray_concrete",
    "chisel:slant/gray_concrete",
    "chisel:small_bricks/gray_concrete",
    "chisel:soft_bricks/gray_concrete",
    "chisel:solid_bricks/gray_concrete",
    "chisel:tiles_medium/gray_concrete",
    "chisel:tiles_small/gray_concrete",
    "chisel:triple_bricks/gray_concrete",
    "chisel:twist/gray_concrete",
    "chisel:weaver/gray_concrete",
    "chisel:zag/gray_concrete",
];

/// The `green_concrete` group: `EzReg.java` has no special case for concrete and
/// `VanillaChisel.java` has no concrete entry (grep `concrete`: 0 hits), so the group is the
/// material's vanilla block (`Registries.BLOCK.get(minecraft:green_concrete)`) followed by
/// `GeneratedRegister.java:600-631`'s thirty-two `chisel:<style>/green_concrete` styles in file
/// order. The styles whose name holds `pillar`/`twist` are `PillarBlock`s - the jar's own
/// blockstates give exactly those two the `axis` property.
pub const GREEN_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:green_concrete",
    "chisel:array/green_concrete",
    "chisel:braid/green_concrete",
    "chisel:chaotic_bricks/green_concrete",
    "chisel:chaotic_medium/green_concrete",
    "chisel:chaotic_small/green_concrete",
    "chisel:circular/green_concrete",
    "chisel:cracked/green_concrete",
    "chisel:cracked_bricks/green_concrete",
    "chisel:cut/green_concrete",
    "chisel:dent/green_concrete",
    "chisel:encased_bricks/green_concrete",
    "chisel:french/green_concrete",
    "chisel:jellybean/green_concrete",
    "chisel:large_tile/green_concrete",
    "chisel:layer/green_concrete",
    "chisel:mosaic/green_concrete",
    "chisel:ornate/green_concrete",
    "chisel:panel/green_concrete",
    "chisel:pillar/green_concrete",
    "chisel:prism/green_concrete",
    "chisel:raw/green_concrete",
    "chisel:road/green_concrete",
    "chisel:slant/green_concrete",
    "chisel:small_bricks/green_concrete",
    "chisel:soft_bricks/green_concrete",
    "chisel:solid_bricks/green_concrete",
    "chisel:tiles_medium/green_concrete",
    "chisel:tiles_small/green_concrete",
    "chisel:triple_bricks/green_concrete",
    "chisel:twist/green_concrete",
    "chisel:weaver/green_concrete",
    "chisel:zag/green_concrete",
];

/// The `ice` group, in the order `GeneratedRegister` registers it: the vanilla
/// `minecraft:ice` base `EzReg` copies, then the thirty-two styles in file order.
///
/// `EzReg` special-cases this material only for the client render layer (it puts every
/// ice style in `Chisel.translucentBlocks`, which NeoForge turns into
/// `RenderLayer.getTranslucent()`); the block class is the plain `Block` copying
/// `minecraft:ice`, and the `pillar`/`twist` styles are the usual `PillarBlock`s. The
/// content declaration carries that through the `minecraft:ice` template, whose
/// `IceBlock` class the pin's mesher reads for the translucent ice path.
pub const ICE_FAMILY: [&str; 33] = [
    "minecraft:ice",
    "chisel:array/ice",
    "chisel:braid/ice",
    "chisel:chaotic_bricks/ice",
    "chisel:chaotic_medium/ice",
    "chisel:chaotic_small/ice",
    "chisel:circular/ice",
    "chisel:cracked/ice",
    "chisel:cracked_bricks/ice",
    "chisel:cut/ice",
    "chisel:dent/ice",
    "chisel:encased_bricks/ice",
    "chisel:french/ice",
    "chisel:jellybean/ice",
    "chisel:large_tile/ice",
    "chisel:layer/ice",
    "chisel:mosaic/ice",
    "chisel:ornate/ice",
    "chisel:panel/ice",
    "chisel:pillar/ice",
    "chisel:prism/ice",
    "chisel:raw/ice",
    "chisel:road/ice",
    "chisel:slant/ice",
    "chisel:small_bricks/ice",
    "chisel:soft_bricks/ice",
    "chisel:solid_bricks/ice",
    "chisel:tiles_medium/ice",
    "chisel:tiles_small/ice",
    "chisel:triple_bricks/ice",
    "chisel:twist/ice",
    "chisel:weaver/ice",
    "chisel:zag/ice",
];

pub const LIGHT_BLUE_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:light_blue_concrete",
    "chisel:array/light_blue_concrete",
    "chisel:braid/light_blue_concrete",
    "chisel:chaotic_bricks/light_blue_concrete",
    "chisel:chaotic_medium/light_blue_concrete",
    "chisel:chaotic_small/light_blue_concrete",
    "chisel:circular/light_blue_concrete",
    "chisel:cracked/light_blue_concrete",
    "chisel:cracked_bricks/light_blue_concrete",
    "chisel:cut/light_blue_concrete",
    "chisel:dent/light_blue_concrete",
    "chisel:encased_bricks/light_blue_concrete",
    "chisel:french/light_blue_concrete",
    "chisel:jellybean/light_blue_concrete",
    "chisel:large_tile/light_blue_concrete",
    "chisel:layer/light_blue_concrete",
    "chisel:mosaic/light_blue_concrete",
    "chisel:ornate/light_blue_concrete",
    "chisel:panel/light_blue_concrete",
    "chisel:pillar/light_blue_concrete",
    "chisel:prism/light_blue_concrete",
    "chisel:raw/light_blue_concrete",
    "chisel:road/light_blue_concrete",
    "chisel:slant/light_blue_concrete",
    "chisel:small_bricks/light_blue_concrete",
    "chisel:soft_bricks/light_blue_concrete",
    "chisel:solid_bricks/light_blue_concrete",
    "chisel:tiles_medium/light_blue_concrete",
    "chisel:tiles_small/light_blue_concrete",
    "chisel:triple_bricks/light_blue_concrete",
    "chisel:twist/light_blue_concrete",
    "chisel:weaver/light_blue_concrete",
    "chisel:zag/light_blue_concrete",
];

pub const LIGHT_GRAY_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:light_gray_concrete",
    "chisel:array/light_gray_concrete",
    "chisel:braid/light_gray_concrete",
    "chisel:chaotic_bricks/light_gray_concrete",
    "chisel:chaotic_medium/light_gray_concrete",
    "chisel:chaotic_small/light_gray_concrete",
    "chisel:circular/light_gray_concrete",
    "chisel:cracked/light_gray_concrete",
    "chisel:cracked_bricks/light_gray_concrete",
    "chisel:cut/light_gray_concrete",
    "chisel:dent/light_gray_concrete",
    "chisel:encased_bricks/light_gray_concrete",
    "chisel:french/light_gray_concrete",
    "chisel:jellybean/light_gray_concrete",
    "chisel:large_tile/light_gray_concrete",
    "chisel:layer/light_gray_concrete",
    "chisel:mosaic/light_gray_concrete",
    "chisel:ornate/light_gray_concrete",
    "chisel:panel/light_gray_concrete",
    "chisel:pillar/light_gray_concrete",
    "chisel:prism/light_gray_concrete",
    "chisel:raw/light_gray_concrete",
    "chisel:road/light_gray_concrete",
    "chisel:slant/light_gray_concrete",
    "chisel:small_bricks/light_gray_concrete",
    "chisel:soft_bricks/light_gray_concrete",
    "chisel:solid_bricks/light_gray_concrete",
    "chisel:tiles_medium/light_gray_concrete",
    "chisel:tiles_small/light_gray_concrete",
    "chisel:triple_bricks/light_gray_concrete",
    "chisel:twist/light_gray_concrete",
    "chisel:weaver/light_gray_concrete",
    "chisel:zag/light_gray_concrete",
];

pub const LIME_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:lime_concrete",
    "chisel:array/lime_concrete",
    "chisel:braid/lime_concrete",
    "chisel:chaotic_bricks/lime_concrete",
    "chisel:chaotic_medium/lime_concrete",
    "chisel:chaotic_small/lime_concrete",
    "chisel:circular/lime_concrete",
    "chisel:cracked/lime_concrete",
    "chisel:cracked_bricks/lime_concrete",
    "chisel:cut/lime_concrete",
    "chisel:dent/lime_concrete",
    "chisel:encased_bricks/lime_concrete",
    "chisel:french/lime_concrete",
    "chisel:jellybean/lime_concrete",
    "chisel:large_tile/lime_concrete",
    "chisel:layer/lime_concrete",
    "chisel:mosaic/lime_concrete",
    "chisel:ornate/lime_concrete",
    "chisel:panel/lime_concrete",
    "chisel:pillar/lime_concrete",
    "chisel:prism/lime_concrete",
    "chisel:raw/lime_concrete",
    "chisel:road/lime_concrete",
    "chisel:slant/lime_concrete",
    "chisel:small_bricks/lime_concrete",
    "chisel:soft_bricks/lime_concrete",
    "chisel:solid_bricks/lime_concrete",
    "chisel:tiles_medium/lime_concrete",
    "chisel:tiles_small/lime_concrete",
    "chisel:triple_bricks/lime_concrete",
    "chisel:twist/lime_concrete",
    "chisel:weaver/lime_concrete",
    "chisel:zag/lime_concrete",
];

pub const MAGENTA_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:magenta_concrete",
    "chisel:array/magenta_concrete",
    "chisel:braid/magenta_concrete",
    "chisel:chaotic_bricks/magenta_concrete",
    "chisel:chaotic_medium/magenta_concrete",
    "chisel:chaotic_small/magenta_concrete",
    "chisel:circular/magenta_concrete",
    "chisel:cracked/magenta_concrete",
    "chisel:cracked_bricks/magenta_concrete",
    "chisel:cut/magenta_concrete",
    "chisel:dent/magenta_concrete",
    "chisel:encased_bricks/magenta_concrete",
    "chisel:french/magenta_concrete",
    "chisel:jellybean/magenta_concrete",
    "chisel:large_tile/magenta_concrete",
    "chisel:layer/magenta_concrete",
    "chisel:mosaic/magenta_concrete",
    "chisel:ornate/magenta_concrete",
    "chisel:panel/magenta_concrete",
    "chisel:pillar/magenta_concrete",
    "chisel:prism/magenta_concrete",
    "chisel:raw/magenta_concrete",
    "chisel:road/magenta_concrete",
    "chisel:slant/magenta_concrete",
    "chisel:small_bricks/magenta_concrete",
    "chisel:soft_bricks/magenta_concrete",
    "chisel:solid_bricks/magenta_concrete",
    "chisel:tiles_medium/magenta_concrete",
    "chisel:tiles_small/magenta_concrete",
    "chisel:triple_bricks/magenta_concrete",
    "chisel:twist/magenta_concrete",
    "chisel:weaver/magenta_concrete",
    "chisel:zag/magenta_concrete",
];

pub const ORANGE_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:orange_concrete",
    "chisel:array/orange_concrete",
    "chisel:braid/orange_concrete",
    "chisel:chaotic_bricks/orange_concrete",
    "chisel:chaotic_medium/orange_concrete",
    "chisel:chaotic_small/orange_concrete",
    "chisel:circular/orange_concrete",
    "chisel:cracked/orange_concrete",
    "chisel:cracked_bricks/orange_concrete",
    "chisel:cut/orange_concrete",
    "chisel:dent/orange_concrete",
    "chisel:encased_bricks/orange_concrete",
    "chisel:french/orange_concrete",
    "chisel:jellybean/orange_concrete",
    "chisel:large_tile/orange_concrete",
    "chisel:layer/orange_concrete",
    "chisel:mosaic/orange_concrete",
    "chisel:ornate/orange_concrete",
    "chisel:panel/orange_concrete",
    "chisel:pillar/orange_concrete",
    "chisel:prism/orange_concrete",
    "chisel:raw/orange_concrete",
    "chisel:road/orange_concrete",
    "chisel:slant/orange_concrete",
    "chisel:small_bricks/orange_concrete",
    "chisel:soft_bricks/orange_concrete",
    "chisel:solid_bricks/orange_concrete",
    "chisel:tiles_medium/orange_concrete",
    "chisel:tiles_small/orange_concrete",
    "chisel:triple_bricks/orange_concrete",
    "chisel:twist/orange_concrete",
    "chisel:weaver/orange_concrete",
    "chisel:zag/orange_concrete",
];

/// The `pink_concrete` group: `EzReg` copies `minecraft:pink_concrete` (no special case, and
/// `VanillaChisel` has no concrete entry), so the vanilla base joins the group before the
/// thirty-two styles, which `GeneratedRegister.java:891-922` registers in file order.
pub const PINK_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:pink_concrete",
    "chisel:array/pink_concrete",
    "chisel:braid/pink_concrete",
    "chisel:chaotic_bricks/pink_concrete",
    "chisel:chaotic_medium/pink_concrete",
    "chisel:chaotic_small/pink_concrete",
    "chisel:circular/pink_concrete",
    "chisel:cracked/pink_concrete",
    "chisel:cracked_bricks/pink_concrete",
    "chisel:cut/pink_concrete",
    "chisel:dent/pink_concrete",
    "chisel:encased_bricks/pink_concrete",
    "chisel:french/pink_concrete",
    "chisel:jellybean/pink_concrete",
    "chisel:large_tile/pink_concrete",
    "chisel:layer/pink_concrete",
    "chisel:mosaic/pink_concrete",
    "chisel:ornate/pink_concrete",
    "chisel:panel/pink_concrete",
    "chisel:pillar/pink_concrete",
    "chisel:prism/pink_concrete",
    "chisel:raw/pink_concrete",
    "chisel:road/pink_concrete",
    "chisel:slant/pink_concrete",
    "chisel:small_bricks/pink_concrete",
    "chisel:soft_bricks/pink_concrete",
    "chisel:solid_bricks/pink_concrete",
    "chisel:tiles_medium/pink_concrete",
    "chisel:tiles_small/pink_concrete",
    "chisel:triple_bricks/pink_concrete",
    "chisel:twist/pink_concrete",
    "chisel:weaver/pink_concrete",
    "chisel:zag/pink_concrete",
];

/// The `prismarine` group: `EzReg` copies `minecraft:prismarine` (no special case, and
/// `VanillaChisel` has no prismarine entry), so the vanilla base joins the group before the
/// thirty-two styles, which `GeneratedRegister.java:925-956` registers in file order.
pub const PRISMARINE_FAMILY: [&str; 33] = [
    "minecraft:prismarine",
    "chisel:array/prismarine",
    "chisel:braid/prismarine",
    "chisel:chaotic_bricks/prismarine",
    "chisel:chaotic_medium/prismarine",
    "chisel:chaotic_small/prismarine",
    "chisel:circular/prismarine",
    "chisel:cracked/prismarine",
    "chisel:cracked_bricks/prismarine",
    "chisel:cut/prismarine",
    "chisel:dent/prismarine",
    "chisel:encased_bricks/prismarine",
    "chisel:french/prismarine",
    "chisel:jellybean/prismarine",
    "chisel:large_tile/prismarine",
    "chisel:layer/prismarine",
    "chisel:mosaic/prismarine",
    "chisel:ornate/prismarine",
    "chisel:panel/prismarine",
    "chisel:pillar/prismarine",
    "chisel:prism/prismarine",
    "chisel:raw/prismarine",
    "chisel:road/prismarine",
    "chisel:slant/prismarine",
    "chisel:small_bricks/prismarine",
    "chisel:soft_bricks/prismarine",
    "chisel:solid_bricks/prismarine",
    "chisel:tiles_medium/prismarine",
    "chisel:tiles_small/prismarine",
    "chisel:triple_bricks/prismarine",
    "chisel:twist/prismarine",
    "chisel:weaver/prismarine",
    "chisel:zag/prismarine",
];

/// The `purple_concrete` group: `EzReg` copies `minecraft:purple_concrete` (no special case,
/// and `VanillaChisel` has no concrete entry), so the vanilla base joins the group before the
/// thirty-two styles, which `GeneratedRegister.java:957-988` registers in file order.
pub const PURPLE_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:purple_concrete",
    "chisel:array/purple_concrete",
    "chisel:braid/purple_concrete",
    "chisel:chaotic_bricks/purple_concrete",
    "chisel:chaotic_medium/purple_concrete",
    "chisel:chaotic_small/purple_concrete",
    "chisel:circular/purple_concrete",
    "chisel:cracked/purple_concrete",
    "chisel:cracked_bricks/purple_concrete",
    "chisel:cut/purple_concrete",
    "chisel:dent/purple_concrete",
    "chisel:encased_bricks/purple_concrete",
    "chisel:french/purple_concrete",
    "chisel:jellybean/purple_concrete",
    "chisel:large_tile/purple_concrete",
    "chisel:layer/purple_concrete",
    "chisel:mosaic/purple_concrete",
    "chisel:ornate/purple_concrete",
    "chisel:panel/purple_concrete",
    "chisel:pillar/purple_concrete",
    "chisel:prism/purple_concrete",
    "chisel:raw/purple_concrete",
    "chisel:road/purple_concrete",
    "chisel:slant/purple_concrete",
    "chisel:small_bricks/purple_concrete",
    "chisel:soft_bricks/purple_concrete",
    "chisel:solid_bricks/purple_concrete",
    "chisel:tiles_medium/purple_concrete",
    "chisel:tiles_small/purple_concrete",
    "chisel:triple_bricks/purple_concrete",
    "chisel:twist/purple_concrete",
    "chisel:weaver/purple_concrete",
    "chisel:zag/purple_concrete",
];

/// The `purpur` group, in the order `VanillaChisel.Register` then `GeneratedRegister`
/// register it (`block/BlockRegister.java:7-11`; duplicates dropped keeping the first):
/// `VanillaChisel.java:34` puts the vanilla pair `minecraft:purpur_block`,
/// `minecraft:purpur_pillar` first, then the 32 styles under group `purpur_block`
/// (`GeneratedRegister.java:991-1022`).
///
/// `EzReg.Reg` special-cases purpur (`EzReg.java:55-57`, `baseBlock = Blocks.PURPUR_BLOCK`)
/// and also pre-adds `minecraft:purpur` to a group keyed `purpur`; nothing else feeds that
/// group and `minecraft:purpur` is no item, so `ChiselGroup.getItems` filters it out and the
/// group the chisel looks up is the pair plus the styles.
pub const PURPUR_FAMILY: [&str; 34] = [
    "minecraft:purpur_block",
    "minecraft:purpur_pillar",
    "chisel:array/purpur",
    "chisel:braid/purpur",
    "chisel:chaotic_bricks/purpur",
    "chisel:chaotic_medium/purpur",
    "chisel:chaotic_small/purpur",
    "chisel:circular/purpur",
    "chisel:cracked/purpur",
    "chisel:cracked_bricks/purpur",
    "chisel:cut/purpur",
    "chisel:dent/purpur",
    "chisel:encased_bricks/purpur",
    "chisel:french/purpur",
    "chisel:jellybean/purpur",
    "chisel:large_tile/purpur",
    "chisel:layer/purpur",
    "chisel:mosaic/purpur",
    "chisel:ornate/purpur",
    "chisel:panel/purpur",
    "chisel:pillar/purpur",
    "chisel:prism/purpur",
    "chisel:raw/purpur",
    "chisel:road/purpur",
    "chisel:slant/purpur",
    "chisel:small_bricks/purpur",
    "chisel:soft_bricks/purpur",
    "chisel:solid_bricks/purpur",
    "chisel:tiles_medium/purpur",
    "chisel:tiles_small/purpur",
    "chisel:triple_bricks/purpur",
    "chisel:twist/purpur",
    "chisel:weaver/purpur",
    "chisel:zag/purpur",
];

/// The `quartz` group, in the order `VanillaChisel.Register` then `GeneratedRegister`
/// (the jar's 32 styles, file order).
///
/// `VanillaChisel.java:28` puts the five vanilla forms `minecraft:quartz_block`,
/// `minecraft:chiseled_quartz_block`, `minecraft:quartz_bricks`, `minecraft:quartz_pillar`,
/// `minecraft:smooth_quartz` first under group `quartz_block`, then the styles join it.
/// `EzReg.Reg` special-cases quartz (`EzReg.java:41-42,55-57`, `baseBlock = Blocks.QUARTZ_BLOCK`)
/// and pre-adds `minecraft:quartz` to a group keyed `quartz`; no block item resolves to that
/// id, so the group is unreachable and the carried group is 5 + 32 = 37. `pillar`/`twist`
/// are the `PillarBlock`s (`EzReg.java:62-67`).
pub const QUARTZ_FAMILY: [&str; 37] = [
    "minecraft:quartz_block",
    "minecraft:chiseled_quartz_block",
    "minecraft:quartz_bricks",
    "minecraft:quartz_pillar",
    "minecraft:smooth_quartz",
    "chisel:array/quartz",
    "chisel:braid/quartz",
    "chisel:chaotic_bricks/quartz",
    "chisel:chaotic_medium/quartz",
    "chisel:chaotic_small/quartz",
    "chisel:circular/quartz",
    "chisel:cracked/quartz",
    "chisel:cracked_bricks/quartz",
    "chisel:cut/quartz",
    "chisel:dent/quartz",
    "chisel:encased_bricks/quartz",
    "chisel:french/quartz",
    "chisel:jellybean/quartz",
    "chisel:large_tile/quartz",
    "chisel:layer/quartz",
    "chisel:mosaic/quartz",
    "chisel:ornate/quartz",
    "chisel:panel/quartz",
    "chisel:pillar/quartz",
    "chisel:prism/quartz",
    "chisel:raw/quartz",
    "chisel:road/quartz",
    "chisel:slant/quartz",
    "chisel:small_bricks/quartz",
    "chisel:soft_bricks/quartz",
    "chisel:solid_bricks/quartz",
    "chisel:tiles_medium/quartz",
    "chisel:tiles_small/quartz",
    "chisel:triple_bricks/quartz",
    "chisel:twist/quartz",
    "chisel:weaver/quartz",
    "chisel:zag/quartz",
];

/// The `red_concrete` group, in the order `EzReg.Reg` then `GeneratedRegister`
/// register it: the vanilla base block first, then the 32 styles in file order.
///
/// `GeneratedRegister.java:1055-1086` registers them all; `EzReg.java:55-57` adds
/// `minecraft:red_concrete` to the group before each style and `:79` adds the style.
/// There is **no special case for concrete** (unlike glass, nether_brick, purpur,
/// quartz and redstone), and `VanillaChisel` has no concrete entry (0 hits), so the
/// group is 1 + 32 = 33. `EzReg.java:62-67` makes `pillar`/`twist` the
/// `PillarBlock`s.
pub const RED_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:red_concrete",
    "chisel:array/red_concrete",
    "chisel:braid/red_concrete",
    "chisel:chaotic_bricks/red_concrete",
    "chisel:chaotic_medium/red_concrete",
    "chisel:chaotic_small/red_concrete",
    "chisel:circular/red_concrete",
    "chisel:cracked/red_concrete",
    "chisel:cracked_bricks/red_concrete",
    "chisel:cut/red_concrete",
    "chisel:dent/red_concrete",
    "chisel:encased_bricks/red_concrete",
    "chisel:french/red_concrete",
    "chisel:jellybean/red_concrete",
    "chisel:large_tile/red_concrete",
    "chisel:layer/red_concrete",
    "chisel:mosaic/red_concrete",
    "chisel:ornate/red_concrete",
    "chisel:panel/red_concrete",
    "chisel:pillar/red_concrete",
    "chisel:prism/red_concrete",
    "chisel:raw/red_concrete",
    "chisel:road/red_concrete",
    "chisel:slant/red_concrete",
    "chisel:small_bricks/red_concrete",
    "chisel:soft_bricks/red_concrete",
    "chisel:solid_bricks/red_concrete",
    "chisel:tiles_medium/red_concrete",
    "chisel:tiles_small/red_concrete",
    "chisel:triple_bricks/red_concrete",
    "chisel:twist/red_concrete",
    "chisel:weaver/red_concrete",
    "chisel:zag/red_concrete",
];

/// The `white_concrete` group, in the order `EzReg.Reg` then `GeneratedRegister`
/// register it: the vanilla base block first, then the 32 styles in file order.
///
/// `GeneratedRegister.java:1235-1266` registers them all; `EzReg.java:55-57` adds
/// `minecraft:white_concrete` to the group before each style and `:79` adds the style.
/// There is **no special case for concrete** (unlike glass, nether_brick, purpur,
/// quartz and redstone), and `VanillaChisel` has no concrete entry (0 hits), so the
/// group is 1 + 32 = 33. `EzReg.java:62-67` makes `pillar`/`twist` the
/// `PillarBlock`s.
pub const WHITE_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:white_concrete",
    "chisel:array/white_concrete",
    "chisel:braid/white_concrete",
    "chisel:chaotic_bricks/white_concrete",
    "chisel:chaotic_medium/white_concrete",
    "chisel:chaotic_small/white_concrete",
    "chisel:circular/white_concrete",
    "chisel:cracked/white_concrete",
    "chisel:cracked_bricks/white_concrete",
    "chisel:cut/white_concrete",
    "chisel:dent/white_concrete",
    "chisel:encased_bricks/white_concrete",
    "chisel:french/white_concrete",
    "chisel:jellybean/white_concrete",
    "chisel:large_tile/white_concrete",
    "chisel:layer/white_concrete",
    "chisel:mosaic/white_concrete",
    "chisel:ornate/white_concrete",
    "chisel:panel/white_concrete",
    "chisel:pillar/white_concrete",
    "chisel:prism/white_concrete",
    "chisel:raw/white_concrete",
    "chisel:road/white_concrete",
    "chisel:slant/white_concrete",
    "chisel:small_bricks/white_concrete",
    "chisel:soft_bricks/white_concrete",
    "chisel:solid_bricks/white_concrete",
    "chisel:tiles_medium/white_concrete",
    "chisel:tiles_small/white_concrete",
    "chisel:triple_bricks/white_concrete",
    "chisel:twist/white_concrete",
    "chisel:weaver/white_concrete",
    "chisel:zag/white_concrete",
];

/// The `yellow_concrete` group: the vanilla base block first, then the thirty-two styles in
/// `GeneratedRegister` order. `EzReg.java:55-57` puts `minecraft:yellow_concrete` to the group
/// before each style and `:79` adds the style. There is **no special case for concrete**
/// (unlike glass, nether_brick, purpur, quartz and redstone), and `VanillaChisel` has no
/// concrete entry (0 hits), so the group is 1 + 32 = 33. `EzReg.java:62-67` makes
/// `pillar`/`twist` the `PillarBlock`s.
pub const YELLOW_CONCRETE_FAMILY: [&str; 33] = [
    "minecraft:yellow_concrete",
    "chisel:array/yellow_concrete",
    "chisel:braid/yellow_concrete",
    "chisel:chaotic_bricks/yellow_concrete",
    "chisel:chaotic_medium/yellow_concrete",
    "chisel:chaotic_small/yellow_concrete",
    "chisel:circular/yellow_concrete",
    "chisel:cracked/yellow_concrete",
    "chisel:cracked_bricks/yellow_concrete",
    "chisel:cut/yellow_concrete",
    "chisel:dent/yellow_concrete",
    "chisel:encased_bricks/yellow_concrete",
    "chisel:french/yellow_concrete",
    "chisel:jellybean/yellow_concrete",
    "chisel:large_tile/yellow_concrete",
    "chisel:layer/yellow_concrete",
    "chisel:mosaic/yellow_concrete",
    "chisel:ornate/yellow_concrete",
    "chisel:panel/yellow_concrete",
    "chisel:pillar/yellow_concrete",
    "chisel:prism/yellow_concrete",
    "chisel:raw/yellow_concrete",
    "chisel:road/yellow_concrete",
    "chisel:slant/yellow_concrete",
    "chisel:small_bricks/yellow_concrete",
    "chisel:soft_bricks/yellow_concrete",
    "chisel:solid_bricks/yellow_concrete",
    "chisel:tiles_medium/yellow_concrete",
    "chisel:tiles_small/yellow_concrete",
    "chisel:triple_bricks/yellow_concrete",
    "chisel:twist/yellow_concrete",
    "chisel:weaver/yellow_concrete",
    "chisel:zag/yellow_concrete",
];

/// The `coal_block` group: the vanilla base block first, then the thirty-three styles in
/// `GeneratedRegister` order. `EzReg.java:55-57` puts `minecraft:coal_block` in the group
/// before each style and `:79` adds the style. There is **no special case for coal** in
/// `EzReg` (unlike glass, nether_brick, purpur and quartz), and `VanillaChisel` has no coal
/// entry (0 hits), so the group is 1 + 33 = 34. `EzReg.java:62-67` makes `pillar`/`twist`
/// the `PillarBlock`s.
pub const COAL_BLOCK_FAMILY: [&str; 34] = [
    "minecraft:coal_block",
    "chisel:array/coal_block",
    "chisel:braid/coal_block",
    "chisel:chaotic_bricks/coal_block",
    "chisel:chaotic_medium/coal_block",
    "chisel:chaotic_small/coal_block",
    "chisel:circular/coal_block",
    "chisel:cracked/coal_block",
    "chisel:cracked_bricks/coal_block",
    "chisel:cut/coal_block",
    "chisel:dent/coal_block",
    "chisel:encased_bricks/coal_block",
    "chisel:french/coal_block",
    "chisel:jellybean/coal_block",
    "chisel:large_bricks/coal_block",
    "chisel:large_tile/coal_block",
    "chisel:masonry/coal_block",
    "chisel:mosaic/coal_block",
    "chisel:ornate/coal_block",
    "chisel:panel/coal_block",
    "chisel:pillar/coal_block",
    "chisel:prism/coal_block",
    "chisel:raw/coal_block",
    "chisel:road/coal_block",
    "chisel:slant/coal_block",
    "chisel:small_bricks/coal_block",
    "chisel:soft_bricks/coal_block",
    "chisel:solid_bricks/coal_block",
    "chisel:tiles_medium/coal_block",
    "chisel:tiles_small/coal_block",
    "chisel:triple_bricks/coal_block",
    "chisel:twist/coal_block",
    "chisel:weaver/coal_block",
    "chisel:zag/coal_block",
];

/// The `stone` group: the six vanilla stone forms first, then the thirty-five styles in
/// `GeneratedRegister` order. `VanillaChisel.java:16` registers `stone`, `smooth_stone`,
/// `stone_bricks`, `chiseled_stone_bricks`, `cracked_stone_bricks` and `mossy_stone_bricks`
/// before `GeneratedRegister` runs; `EzReg.java:55-57` adds `minecraft:stone` again (dropped
/// as a duplicate), so the styles follow the six vanilla members.
pub const STONE_FAMILY: [&str; 41] = [
    "minecraft:stone",
    "minecraft:smooth_stone",
    "minecraft:stone_bricks",
    "minecraft:chiseled_stone_bricks",
    "minecraft:cracked_stone_bricks",
    "minecraft:mossy_stone_bricks",
    "chisel:array/stone",
    "chisel:braid/stone",
    "chisel:chaotic_bricks/stone",
    "chisel:chaotic_medium/stone",
    "chisel:chaotic_small/stone",
    "chisel:circular/stone",
    "chisel:cracked/stone",
    "chisel:cracked_bricks/stone",
    "chisel:cut/stone",
    "chisel:dent/stone",
    "chisel:encased_bricks/stone",
    "chisel:french/stone",
    "chisel:jellybean/stone",
    "chisel:large_tile/stone",
    "chisel:largeornate/stone",
    "chisel:layer/stone",
    "chisel:mosaic/stone",
    "chisel:ornate/stone",
    "chisel:panel/stone",
    "chisel:pillar/stone",
    "chisel:poison/stone",
    "chisel:prism/stone",
    "chisel:raw/stone",
    "chisel:road/stone",
    "chisel:slant/stone",
    "chisel:small_bricks/stone",
    "chisel:soft_bricks/stone",
    "chisel:solid_bricks/stone",
    "chisel:sunken/stone",
    "chisel:tiles_medium/stone",
    "chisel:tiles_small/stone",
    "chisel:triple_bricks/stone",
    "chisel:twist/stone",
    "chisel:weaver/stone",
    "chisel:zag/stone",
];

/// The `sandstone` group: the four vanilla sandstone forms first, then the thirty-five
/// styles in `GeneratedRegister` order. `VanillaChisel.java:10` registers `sandstone`,
/// `chiseled_sandstone`, `cut_sandstone` and `smooth_sandstone` before `GeneratedRegister`
/// runs; `EzReg.java` adds `minecraft:sandstone` again (dropped as a duplicate), so the
/// styles follow the four vanilla members.
pub const SANDSTONE_FAMILY: [&str; 39] = [
    "minecraft:sandstone",
    "minecraft:chiseled_sandstone",
    "minecraft:cut_sandstone",
    "minecraft:smooth_sandstone",
    "chisel:array/sandstone",
    "chisel:bevel_creeper/sandstone",
    "chisel:braid/sandstone",
    "chisel:chaotic_bricks/sandstone",
    "chisel:chaotic_medium/sandstone",
    "chisel:chaotic_small/sandstone",
    "chisel:circular/sandstone",
    "chisel:cracked/sandstone",
    "chisel:cracked_bricks/sandstone",
    "chisel:cut/sandstone",
    "chisel:dent/sandstone",
    "chisel:encased_bricks/sandstone",
    "chisel:french/sandstone",
    "chisel:glyphs/sandstone",
    "chisel:jellybean/sandstone",
    "chisel:large_tile/sandstone",
    "chisel:layer/sandstone",
    "chisel:mosaic/sandstone",
    "chisel:ornate/sandstone",
    "chisel:panel/sandstone",
    "chisel:pillar/sandstone",
    "chisel:prism/sandstone",
    "chisel:raw/sandstone",
    "chisel:road/sandstone",
    "chisel:slant/sandstone",
    "chisel:small/sandstone",
    "chisel:small_bricks/sandstone",
    "chisel:soft_bricks/sandstone",
    "chisel:solid_bricks/sandstone",
    "chisel:tiles_medium/sandstone",
    "chisel:tiles_small/sandstone",
    "chisel:triple_bricks/sandstone",
    "chisel:twist/sandstone",
    "chisel:weaver/sandstone",
    "chisel:zag/sandstone",
];

/// The `red_sandstone` group: the four vanilla red-sandstone forms first, then the
/// thirty-five styles in `GeneratedRegister` order. `VanillaChisel.java:13` registers
/// `red_sandstone`, `chiseled_red_sandstone`, `cut_red_sandstone` and
/// `smooth_red_sandstone` before `GeneratedRegister` runs; `EzReg.java` adds
/// `minecraft:red_sandstone` again (dropped as a duplicate), so the styles follow the four
/// vanilla members. The style list is this material's own (`bevel_skeleton`, not sandstone's
/// `bevel_creeper`).
pub const RED_SANDSTONE_FAMILY: [&str; 39] = [
    "minecraft:red_sandstone",
    "minecraft:chiseled_red_sandstone",
    "minecraft:cut_red_sandstone",
    "minecraft:smooth_red_sandstone",
    "chisel:array/red_sandstone",
    "chisel:bevel_skeleton/red_sandstone",
    "chisel:braid/red_sandstone",
    "chisel:chaotic_bricks/red_sandstone",
    "chisel:chaotic_medium/red_sandstone",
    "chisel:chaotic_small/red_sandstone",
    "chisel:circular/red_sandstone",
    "chisel:cracked/red_sandstone",
    "chisel:cracked_bricks/red_sandstone",
    "chisel:cut/red_sandstone",
    "chisel:dent/red_sandstone",
    "chisel:encased_bricks/red_sandstone",
    "chisel:french/red_sandstone",
    "chisel:glyphs/red_sandstone",
    "chisel:jellybean/red_sandstone",
    "chisel:large_tile/red_sandstone",
    "chisel:layer/red_sandstone",
    "chisel:mosaic/red_sandstone",
    "chisel:ornate/red_sandstone",
    "chisel:panel/red_sandstone",
    "chisel:pillar/red_sandstone",
    "chisel:prism/red_sandstone",
    "chisel:raw/red_sandstone",
    "chisel:road/red_sandstone",
    "chisel:slant/red_sandstone",
    "chisel:small/red_sandstone",
    "chisel:small_bricks/red_sandstone",
    "chisel:soft_bricks/red_sandstone",
    "chisel:solid_bricks/red_sandstone",
    "chisel:tiles_medium/red_sandstone",
    "chisel:tiles_small/red_sandstone",
    "chisel:triple_bricks/red_sandstone",
    "chisel:twist/red_sandstone",
    "chisel:weaver/red_sandstone",
    "chisel:zag/red_sandstone",
];

/// The `deepslate` group: the seven vanilla deepslate forms first, then the thirty-five
/// styles in `GeneratedRegister` order. `VanillaChisel.java:25` registers `deepslate`,
/// `polished_deepslate`, `deepslate_bricks`, `cracked_deepslate_bricks`, `deepslate_tiles`,
/// `cracked_deepslate_tiles` and `chiseled_deepslate` before `GeneratedRegister` runs;
/// `EzReg.java` adds `minecraft:deepslate` again (dropped as a duplicate), so the styles
/// follow the seven vanilla members. The style list is this material's own (it shares
/// `largeornate`, `poison` and `sunken` with stone, but its own order).
pub const DEEPSLATE_FAMILY: [&str; 42] = [
    "minecraft:deepslate",
    "minecraft:polished_deepslate",
    "minecraft:deepslate_bricks",
    "minecraft:cracked_deepslate_bricks",
    "minecraft:deepslate_tiles",
    "minecraft:cracked_deepslate_tiles",
    "minecraft:chiseled_deepslate",
    "chisel:array/deepslate",
    "chisel:braid/deepslate",
    "chisel:chaotic_bricks/deepslate",
    "chisel:chaotic_medium/deepslate",
    "chisel:chaotic_small/deepslate",
    "chisel:circular/deepslate",
    "chisel:cracked/deepslate",
    "chisel:cracked_bricks/deepslate",
    "chisel:cut/deepslate",
    "chisel:dent/deepslate",
    "chisel:encased_bricks/deepslate",
    "chisel:french/deepslate",
    "chisel:jellybean/deepslate",
    "chisel:large_tile/deepslate",
    "chisel:largeornate/deepslate",
    "chisel:layer/deepslate",
    "chisel:mosaic/deepslate",
    "chisel:ornate/deepslate",
    "chisel:panel/deepslate",
    "chisel:pillar/deepslate",
    "chisel:poison/deepslate",
    "chisel:prism/deepslate",
    "chisel:raw/deepslate",
    "chisel:road/deepslate",
    "chisel:slant/deepslate",
    "chisel:small_bricks/deepslate",
    "chisel:soft_bricks/deepslate",
    "chisel:solid_bricks/deepslate",
    "chisel:sunken/deepslate",
    "chisel:tiles_medium/deepslate",
    "chisel:tiles_small/deepslate",
    "chisel:triple_bricks/deepslate",
    "chisel:twist/deepslate",
    "chisel:weaver/deepslate",
    "chisel:zag/deepslate",
];

/// Every group this slice carries. A conversion is looked up per family, so a member of one
/// material can never step into another's styles.
pub const FAMILIES: [&[&str]; 65] = [
    &ANDESITE_FAMILY,
    &BLACKSTONE_FAMILY,
    &NETHER_BRICK_FAMILY,
    &WHITE_WOOL_FAMILY,
    &BLACK_WOOL_FAMILY,
    &BLUE_WOOL_FAMILY,
    &BROWN_WOOL_FAMILY,
    &CYAN_WOOL_FAMILY,
    &GREEN_WOOL_FAMILY,
    &GRAY_WOOL_FAMILY,
    &LIGHT_BLUE_WOOL_FAMILY,
    &LIGHT_GRAY_WOOL_FAMILY,
    &LIME_WOOL_FAMILY,
    &MAGENTA_WOOL_FAMILY,
    &ORANGE_WOOL_FAMILY,
    &PINK_WOOL_FAMILY,
    &PURPLE_WOOL_FAMILY,
    &RED_WOOL_FAMILY,
    &YELLOW_WOOL_FAMILY,
    &LAPIS_BLOCK_FAMILY,
    &DIAMOND_BLOCK_FAMILY,
    &DIRT_FAMILY,
    &ACACIA_PLANKS_FAMILY,
    &BIRCH_PLANKS_FAMILY,
    &CRIMSON_PLANKS_FAMILY,
    &DARK_OAK_PLANKS_FAMILY,
    &EMERALD_BLOCK_FAMILY,
    &GOLD_BLOCK_FAMILY,
    &JUNGLE_PLANKS_FAMILY,
    &OAK_PLANKS_FAMILY,
    &SPRUCE_PLANKS_FAMILY,
    &IRON_BLOCK_FAMILY,
    &GLASS_FAMILY,
    &REDSTONE_BLOCK_FAMILY,
    &BLACK_CONCRETE_FAMILY,
    &BLUE_CONCRETE_FAMILY,
    &BROWN_CONCRETE_FAMILY,
    &BRICKS_FAMILY,
    &COBBLESTONE_FAMILY,
    &CYAN_CONCRETE_FAMILY,
    &DIORITE_FAMILY,
    &END_STONE_FAMILY,
    &GLOWSTONE_FAMILY,
    &GRANITE_FAMILY,
    &GRAY_CONCRETE_FAMILY,
    &GREEN_CONCRETE_FAMILY,
    &ICE_FAMILY,
    &LIGHT_BLUE_CONCRETE_FAMILY,
    &LIGHT_GRAY_CONCRETE_FAMILY,
    &LIME_CONCRETE_FAMILY,
    &MAGENTA_CONCRETE_FAMILY,
    &ORANGE_CONCRETE_FAMILY,
    &PINK_CONCRETE_FAMILY,
    &PRISMARINE_FAMILY,
    &PURPLE_CONCRETE_FAMILY,
    &PURPUR_FAMILY,
    &QUARTZ_FAMILY,
    &RED_CONCRETE_FAMILY,
    &WHITE_CONCRETE_FAMILY,
    &YELLOW_CONCRETE_FAMILY,
    &COAL_BLOCK_FAMILY,
    &STONE_FAMILY,
    &SANDSTONE_FAMILY,
    &RED_SANDSTONE_FAMILY,
    &DEEPSLATE_FAMILY,
];

/// The member after `current` in its own family, wrapping from the last to the first.
///
/// `None` when `current` is in no carried group: upstream leaves such a block alone (the
/// group lookup is empty, so `canMine` does nothing but still refuses the break).
#[must_use]
pub fn next_variant(current: &str) -> Option<&'static str> {
    FAMILIES.iter().find_map(|family| next_in(family, current))
}

/// Whether a chisel carrying `chosen` writes it over `target`.
///
/// This is upstream's second branch (`ChiselItem.canMine`): with a block in its bundle the
/// chisel does not walk the group at all, it writes that block. The two ids are compared on
/// their **last path segment** (`chisel:panel/andesite` answers `andesite`), and either one
/// containing the other is a match, so `minecraft:polished_andesite` and
/// `minecraft:andesite_slab` both take an `andesite` lock. A target whose segment names a
/// stair never matches: upstream refuses stairs outright.
#[must_use]
pub fn lock_matches(target: &str, chosen: &str) -> bool {
    let (target, chosen) = (segment(target), segment(chosen));
    if target.is_empty() || chosen.is_empty() {
        return false;
    }
    if target.contains("stairs") {
        return false;
    }
    target.contains(chosen) || chosen.contains(target)
}

/// The last `/`-separated segment of an id's path (`chisel:panel/andesite` answers `andesite`).
fn segment(id: &str) -> &str {
    let path = id.split_once(':').map_or(id, |(_, path)| path);
    path.rsplit('/').next().unwrap_or(path)
}

/// The member after `current` within `family`, or `None` when `current` is not in it.
fn next_in(family: &[&'static str], current: &str) -> Option<&'static str> {
    let index = family.iter().position(|member| *member == current)?;
    let next = (index + 1) % family.len();
    family.get(next).copied()
}

/// Whether a typed command asks for the creative-catalog readback (`/chisel creativetabs`).
///
/// The readback runs on the client, where both the shared catalog and the Search list are
/// readable; words after the subcommand are ignored.
#[must_use]
pub fn catalog_request(command: &str) -> bool {
    let mut words = command.split_whitespace();
    words.next() == Some("chisel") && words.next() == Some("creativetabs")
}

/// The lists one creative-catalog readback read from the host.
#[derive(Debug, Default)]
pub struct CatalogInputs<'a> {
    /// Every visible tab in the pre-hook catalog.
    pub tabs: usize,
    /// The chisel tab's display items, pre-hook; None when the tab is absent.
    pub tab: Option<&'a [String]>,
    /// The chisel tab's display items after code-hook edits; None when unavailable.
    pub built: Option<&'a [String]>,
    /// The tab ids showing `chisel:chisel`, in tab order.
    pub showing_chisel: &'a [String],
    /// The tab ids showing `minecraft:flint` (the control item), in tab order.
    pub showing_control: &'a [String],
    /// The unfiltered Search list.
    pub search: &'a [String],
}

/// The parsed summary the readback command prints.
#[derive(Debug, PartialEq, Eq)]
pub struct CatalogReadback {
    /// The number of visible tabs.
    pub tabs: usize,
    /// The chisel tab's item count, or None when the tab is absent.
    pub tab_items: Option<usize>,
    /// The chisel tab's first item.
    pub first: String,
    /// The chisel tab's second item.
    pub second: String,
    /// The chisel tab's last item.
    pub last: String,
    /// The built chisel tab's item count, or None when unavailable.
    pub built_items: Option<usize>,
    /// The built chisel tab's first item.
    pub built_first: String,
    /// The tabs showing `chisel:chisel`.
    pub showing_chisel: Vec<String>,
    /// The tabs showing `minecraft:flint`.
    pub showing_control: Vec<String>,
    /// The Search list's size.
    pub search: usize,
    /// How many Search entries are `chisel:chisel`.
    pub search_chisel: usize,
    /// How many Search entries are `chisel:array/andesite`.
    pub search_andesite: usize,
}

impl CatalogReadback {
    /// The lines the command sends to the chat HUD: one fact per line, so the harness
    /// greps a parsed value instead of a sentence.
    #[must_use]
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("chisel:creative tabs {}", self.tabs)];
        lines.push(match self.tab_items {
            Some(items) => format!(
                "chisel:creative tab {items} first {} second {} last {}",
                self.first, self.second, self.last
            ),
            None => "chisel:creative tab absent".to_owned(),
        });
        lines.push(match self.built_items {
            Some(items) => format!("chisel:creative built {items} first {}", self.built_first),
            None => "chisel:creative built absent".to_owned(),
        });
        lines.push(format!(
            "chisel:creative showing chisel:chisel {}",
            id_list(&self.showing_chisel)
        ));
        lines.push(format!(
            "chisel:creative showing minecraft:flint {}",
            id_list(&self.showing_control)
        ));
        lines.push(format!(
            "chisel:creative search {} chisel {} andesite {}",
            self.search, self.search_chisel, self.search_andesite
        ));
        lines
    }
}

/// A comma-joined id list, `-` when empty (so a line always has its field).
fn id_list(ids: &[String]) -> String {
    if ids.is_empty() {
        "-".to_owned()
    } else {
        ids.join(",")
    }
}

/// Summarise one catalog read: counts, the chisel tab's head/second/last, and the Search
/// list's membership of the chisel and of the andesite array.
#[must_use]
pub fn readback(inputs: &CatalogInputs<'_>) -> CatalogReadback {
    let head = |items: Option<&[String]>| match items {
        Some(items) => (
            items.first().cloned().unwrap_or_default(),
            items.get(1).cloned().unwrap_or_default(),
            items.last().cloned().unwrap_or_default(),
        ),
        None => (String::new(), String::new(), String::new()),
    };
    let (first, second, last) = head(inputs.tab);
    let (built_first, _, _) = head(inputs.built);
    CatalogReadback {
        tabs: inputs.tabs,
        tab_items: inputs.tab.map(<[String]>::len),
        first,
        second,
        last,
        built_items: inputs.built.map(<[String]>::len),
        built_first,
        showing_chisel: inputs.showing_chisel.to_vec(),
        showing_control: inputs.showing_control.to_vec(),
        search: inputs.search.len(),
        search_chisel: inputs
            .search
            .iter()
            .filter(|id| id.as_str() == "chisel:chisel")
            .count(),
        search_andesite: inputs
            .search
            .iter()
            .filter(|id| id.as_str() == "chisel:array/andesite")
            .count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 32 styles of the `andesite` family, in `GeneratedRegister` order: the group
    /// without its two vanilla members.
    const CARRIED: [&str; 32] = [
        "chisel:array/andesite",
        "chisel:braid/andesite",
        "chisel:chaotic_bricks/andesite",
        "chisel:chaotic_medium/andesite",
        "chisel:chaotic_small/andesite",
        "chisel:circular/andesite",
        "chisel:cracked/andesite",
        "chisel:cracked_bricks/andesite",
        "chisel:cut/andesite",
        "chisel:dent/andesite",
        "chisel:encased_bricks/andesite",
        "chisel:french/andesite",
        "chisel:jellybean/andesite",
        "chisel:large_tile/andesite",
        "chisel:layer/andesite",
        "chisel:mosaic/andesite",
        "chisel:ornate/andesite",
        "chisel:panel/andesite",
        "chisel:pillar/andesite",
        "chisel:prism/andesite",
        "chisel:raw/andesite",
        "chisel:road/andesite",
        "chisel:slant/andesite",
        "chisel:small_bricks/andesite",
        "chisel:soft_bricks/andesite",
        "chisel:solid_bricks/andesite",
        "chisel:tiles_medium/andesite",
        "chisel:tiles_small/andesite",
        "chisel:triple_bricks/andesite",
        "chisel:twist/andesite",
        "chisel:weaver/andesite",
        "chisel:zag/andesite",
    ];

    #[test]
    fn vanilla_andesite_converts_to_its_polished_form() {
        assert_eq!(
            next_variant("minecraft:andesite"),
            Some("minecraft:polished_andesite")
        );
    }

    #[test]
    fn the_first_chisel_style_follows_the_vanilla_pair() {
        assert_eq!(
            next_variant("minecraft:polished_andesite"),
            Some("chisel:array/andesite")
        );
        assert_eq!(
            next_variant("chisel:array/andesite"),
            Some("chisel:braid/andesite")
        );
    }

    #[test]
    fn the_last_member_wraps_to_the_first() {
        assert_eq!(
            next_variant("chisel:zag/andesite"),
            Some("minecraft:andesite")
        );
    }

    #[test]
    fn a_block_outside_the_family_is_refused() {
        for block in [
            "minecraft:gravel",
            "minecraft:air",
            "minecraft:netherrack",
            "chisel:array/netherrack", // the same style, a family this slice does not carry
            "chisel:array/andesite_",  // a near miss, not the id
            // Upstream's lang names "Blackstone Zag" but the jar registers no such block.
            "chisel:zag/blackstone",
            "",
        ] {
            assert_eq!(
                next_variant(block),
                None,
                "{block} is not in the andesite group"
            );
        }
    }

    #[test]
    fn the_group_is_the_upstream_registration_order() {
        assert_eq!(
            ANDESITE_FAMILY.len(),
            34,
            "two vanilla members plus 32 styles"
        );
        assert_eq!(
            &ANDESITE_FAMILY[..2],
            &["minecraft:andesite", "minecraft:polished_andesite"]
        );
        assert_eq!(&ANDESITE_FAMILY[2..], &CARRIED);
    }

    #[test]
    fn every_member_appears_once() {
        let unique: std::collections::BTreeSet<&str> = ANDESITE_FAMILY.iter().copied().collect();
        assert_eq!(
            unique.len(),
            ANDESITE_FAMILY.len(),
            "the group has no duplicate"
        );
    }

    #[test]
    fn walking_the_group_visits_every_member_and_returns() {
        let mut seen = Vec::new();
        let mut current = ANDESITE_FAMILY[0];
        for _ in 0..ANDESITE_FAMILY.len() {
            seen.push(current);
            current = next_variant(current).expect("every member has a successor");
        }
        assert_eq!(current, ANDESITE_FAMILY[0], "the walk wraps after 34 steps");
        assert_eq!(
            seen, ANDESITE_FAMILY,
            "the walk visits each member once, in order"
        );
    }

    /// The five vanilla blackstone forms `VanillaChisel` puts in the group, in its order,
    /// then the one style `GeneratedRegister` adds.
    const BLACKSTONE_VANILLA: [&str; 5] = [
        "minecraft:blackstone",
        "minecraft:polished_blackstone",
        "minecraft:chiseled_polished_blackstone",
        "minecraft:polished_blackstone_bricks",
        "minecraft:cracked_polished_blackstone_bricks",
    ];

    #[test]
    fn the_blackstone_group_is_the_upstream_registration_order() {
        assert_eq!(
            BLACKSTONE_FAMILY.len(),
            6,
            "five vanilla members plus the one carried style"
        );
        assert_eq!(&BLACKSTONE_FAMILY[..5], &BLACKSTONE_VANILLA);
        assert_eq!(BLACKSTONE_FAMILY[5], "chisel:pillar/blackstone");
    }

    #[test]
    fn vanilla_blackstone_walks_its_vanilla_forms() {
        for pair in BLACKSTONE_VANILLA.windows(2) {
            assert_eq!(
                next_variant(pair[0]),
                Some(pair[1]),
                "{} should become {}",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(
            next_variant("minecraft:cracked_polished_blackstone_bricks"),
            Some("chisel:pillar/blackstone"),
            "the vanilla forms lead into the one carried style"
        );
    }

    #[test]
    fn the_blackstone_style_wraps_to_vanilla() {
        assert_eq!(
            next_variant("chisel:pillar/blackstone"),
            Some("minecraft:blackstone")
        );
    }

    #[test]
    fn a_conversion_never_leaves_its_own_family() {
        for family in FAMILIES {
            for member in family {
                let next = next_variant(member).expect("every member has a successor");
                assert!(
                    family.contains(&next),
                    "{member} converted to {next}, which is in another family"
                );
            }
        }
        // The two directions that a single shared table would get wrong.
        assert_eq!(
            next_variant("chisel:pillar/blackstone"),
            Some("minecraft:blackstone"),
            "a blackstone style must not step into the andesite group"
        );
        assert_eq!(
            next_variant("chisel:zag/andesite"),
            Some("minecraft:andesite"),
            "an andesite style must not step into the blackstone group"
        );
    }

    #[test]
    fn no_block_belongs_to_two_families() {
        let total: usize = FAMILIES.iter().map(|family| family.len()).sum();
        let unique: std::collections::BTreeSet<&str> = FAMILIES
            .iter()
            .flat_map(|family| family.iter().copied())
            .collect();
        assert_eq!(
            unique.len(),
            total,
            "a block appears in more than one family"
        );
        assert_eq!(
            FAMILIES.len(),
            65,
            "andesite, blackstone, nether_brick, white_wool, black_wool, blue_wool, brown_wool, cyan_wool, green_wool, gray_wool, light_blue_wool, light_gray_wool, lime_wool, magenta_wool, orange_wool, pink_wool, purple_wool, red_wool, yellow_wool, lapis_block, diamond_block, dirt, acacia_planks, birch_planks, crimson_planks, dark_oak_planks, emerald_block, gold_block, jungle_planks, oak_planks, spruce_planks, iron_block, glass, redstone_block, black_concrete, blue_concrete, brown_concrete, bricks, cobblestone, cyan_concrete, diorite, end_stone, glowstone, granite, gray_concrete, green_concrete, ice, light_blue_concrete, light_gray_concrete, lime_concrete, magenta_concrete, orange_concrete, pink_concrete, prismarine, purple_concrete, purpur, quartz, red_concrete, white_concrete, yellow_concrete, coal_block, stone, sandstone, red_sandstone and deepslate"
        );
    }

    #[test]
    fn a_held_block_locks_the_conversion_to_its_material() {
        // `ChiselItem.canMine`'s second branch: the bundle's front block replaces the walk.
        for (target, chosen) in [
            ("chisel:array/andesite", "chisel:panel/andesite"),
            ("minecraft:andesite", "chisel:pillar/andesite"),
            ("minecraft:polished_andesite", "chisel:panel/andesite"),
            ("chisel:zag/andesite", "minecraft:polished_andesite"),
        ] {
            assert!(
                lock_matches(target, chosen),
                "{target} should take a lock on {chosen}"
            );
        }
    }

    #[test]
    fn a_lock_matches_by_containment_either_way() {
        // The comparison is `contains`, not equality, on the last path segment.
        assert!(
            lock_matches("minecraft:andesite_slab", "chisel:panel/andesite"),
            "a slab's segment contains the lock's"
        );
        assert!(
            lock_matches("minecraft:polished_andesite", "minecraft:andesite"),
            "a polished variant's segment contains the lock's"
        );
        assert!(
            lock_matches("chisel:array/andesite", "minecraft:andesite"),
            "the lock's segment is contained by the target's"
        );
    }

    #[test]
    fn a_lock_of_another_material_matches_nothing() {
        for (target, chosen) in [
            ("minecraft:blackstone", "chisel:panel/andesite"),
            ("chisel:pillar/andesite", "minecraft:blackstone"),
            ("minecraft:dirt", "minecraft:andesite"),
            ("minecraft:andesite", "minecraft:blackstone"),
            ("", "chisel:panel/andesite"),
            ("minecraft:andesite", ""),
            ("", ""),
        ] {
            assert!(
                !lock_matches(target, chosen),
                "{target} must not take a lock on {chosen}"
            );
        }
    }

    /// The `nether_bricks` vanilla group (`VanillaChisel`), in its order.
    const NETHER_BRICK_VANILLA: [&str; 3] = [
        "minecraft:nether_bricks",
        "minecraft:chiseled_nether_bricks",
        "minecraft:cracked_nether_bricks",
    ];

    #[test]
    fn the_nether_brick_group_is_the_upstream_registration_order() {
        assert_eq!(
            NETHER_BRICK_FAMILY.len(),
            6,
            "three vanilla members plus three styles"
        );
        assert_eq!(&NETHER_BRICK_FAMILY[..3], &NETHER_BRICK_VANILLA);
        assert_eq!(
            &NETHER_BRICK_FAMILY[3..],
            &[
                "chisel:mosaic/nether_brick",
                "chisel:pillar/nether_brick",
                "chisel:slant/nether_brick",
            ]
        );
    }

    #[test]
    fn vanilla_nether_bricks_walk_their_vanilla_forms() {
        for pair in NETHER_BRICK_VANILLA.windows(2) {
            assert_eq!(
                next_variant(pair[0]),
                Some(pair[1]),
                "{} should become {}",
                pair[0],
                pair[1]
            );
        }
        assert_eq!(
            next_variant("minecraft:cracked_nether_bricks"),
            Some("chisel:mosaic/nether_brick"),
            "the vanilla forms lead into the first carried style"
        );
    }

    #[test]
    fn the_last_nether_brick_style_wraps_to_vanilla() {
        assert_eq!(
            next_variant("chisel:slant/nether_brick"),
            Some("minecraft:nether_bricks")
        );
        assert_eq!(
            next_variant("chisel:pillar/nether_brick"),
            Some("chisel:slant/nether_brick")
        );
    }

    #[test]
    fn a_nether_brick_lock_matches_by_singular_plural_containment() {
        // The carried styles are `.../nether_brick` (singular) and the vanilla blocks are
        // `nether_bricks` (plural): containment either way is what lets a lock cross.
        assert!(lock_matches(
            "minecraft:nether_bricks",
            "chisel:pillar/nether_brick"
        ));
        assert!(lock_matches(
            "chisel:mosaic/nether_brick",
            "minecraft:nether_bricks"
        ));
        assert!(!lock_matches(
            "minecraft:nether_bricks",
            "chisel:panel/andesite"
        ));
    }

    #[test]
    fn the_white_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            WHITE_WOOL_FAMILY.len(),
            3,
            "the vanilla block plus its two styles"
        );
        assert_eq!(
            WHITE_WOOL_FAMILY,
            [
                "minecraft:white_wool",
                "chisel:legacy/white_wool",
                "chisel:llama/white_wool",
            ]
        );
    }

    #[test]
    fn vanilla_white_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:white_wool"),
            Some("chisel:legacy/white_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/white_wool"),
            Some("chisel:llama/white_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/white_wool"),
            Some("minecraft:white_wool"),
            "the last white-wool style wraps to vanilla white wool"
        );
        // Every wool is carried now; a block outside every family is left alone.
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_black_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            BLACK_WOOL_FAMILY,
            [
                "minecraft:black_wool",
                "chisel:legacy/black_wool",
                "chisel:llama/black_wool",
            ]
        );
    }

    #[test]
    fn vanilla_black_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:black_wool"),
            Some("chisel:legacy/black_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/black_wool"),
            Some("chisel:llama/black_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/black_wool"),
            Some("minecraft:black_wool"),
            "the last black-wool style wraps to vanilla black wool"
        );
        // White wool is its own family: the walk must never cross colours.
        assert_eq!(
            next_variant("minecraft:white_wool"),
            Some("chisel:legacy/white_wool")
        );
    }

    #[test]
    fn the_blue_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            BLUE_WOOL_FAMILY,
            [
                "minecraft:blue_wool",
                "chisel:legacy/blue_wool",
                "chisel:llama/blue_wool",
            ]
        );
    }

    #[test]
    fn vanilla_blue_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:blue_wool"),
            Some("chisel:legacy/blue_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/blue_wool"),
            Some("chisel:llama/blue_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/blue_wool"),
            Some("minecraft:blue_wool"),
            "the last blue-wool style wraps to vanilla blue wool"
        );
        // Black wool is its own family: the walk must never cross colours.
        assert_eq!(
            next_variant("minecraft:black_wool"),
            Some("chisel:legacy/black_wool")
        );
        // A block outside every family is left alone.
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_brown_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            BROWN_WOOL_FAMILY,
            [
                "minecraft:brown_wool",
                "chisel:legacy/brown_wool",
                "chisel:llama/brown_wool",
            ]
        );
    }

    #[test]
    fn vanilla_brown_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:brown_wool"),
            Some("chisel:legacy/brown_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/brown_wool"),
            Some("chisel:llama/brown_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/brown_wool"),
            Some("minecraft:brown_wool"),
            "the last brown-wool style wraps to vanilla brown wool"
        );
        // Blue wool is its own family: the walk must never cross colours.
        assert_eq!(
            next_variant("minecraft:blue_wool"),
            Some("chisel:legacy/blue_wool")
        );
    }

    #[test]
    fn the_cyan_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            CYAN_WOOL_FAMILY,
            [
                "minecraft:cyan_wool",
                "chisel:legacy/cyan_wool",
                "chisel:llama/cyan_wool",
            ]
        );
    }

    #[test]
    fn vanilla_cyan_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:cyan_wool"),
            Some("chisel:legacy/cyan_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/cyan_wool"),
            Some("chisel:llama/cyan_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/cyan_wool"),
            Some("minecraft:cyan_wool"),
            "the last cyan-wool style wraps to vanilla cyan wool"
        );
        // Brown wool is its own family: the walk never crosses colours.
        assert_eq!(
            next_variant("minecraft:brown_wool"),
            Some("chisel:legacy/brown_wool")
        );
        // A block outside every family is left alone.
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_green_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            GREEN_WOOL_FAMILY,
            [
                "minecraft:green_wool",
                "chisel:legacy/green_wool",
                "chisel:llama/green_wool",
            ]
        );
    }

    #[test]
    fn vanilla_green_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:green_wool"),
            Some("chisel:legacy/green_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/green_wool"),
            Some("chisel:llama/green_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/green_wool"),
            Some("minecraft:green_wool"),
            "the last green-wool style wraps to vanilla green wool"
        );
        // Cyan wool is its own family: the walk never crosses colours.
        assert_eq!(
            next_variant("minecraft:cyan_wool"),
            Some("chisel:legacy/cyan_wool")
        );
    }

    #[test]
    fn the_gray_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            GRAY_WOOL_FAMILY,
            [
                "minecraft:gray_wool",
                "chisel:legacy/gray_wool",
                "chisel:llama/gray_wool",
            ]
        );
    }

    #[test]
    fn vanilla_gray_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:gray_wool"),
            Some("chisel:legacy/gray_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/gray_wool"),
            Some("chisel:llama/gray_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/gray_wool"),
            Some("minecraft:gray_wool"),
            "the last gray-wool style wraps to vanilla gray wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:green_wool"),
            Some("chisel:legacy/green_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_light_blue_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            LIGHT_BLUE_WOOL_FAMILY,
            [
                "minecraft:light_blue_wool",
                "chisel:legacy/light_blue_wool",
                "chisel:llama/light_blue_wool",
            ]
        );
    }

    #[test]
    fn vanilla_light_blue_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:light_blue_wool"),
            Some("chisel:legacy/light_blue_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/light_blue_wool"),
            Some("chisel:llama/light_blue_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/light_blue_wool"),
            Some("minecraft:light_blue_wool"),
            "the last light_blue-wool style wraps to vanilla light_blue wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:gray_wool"),
            Some("chisel:legacy/gray_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_light_gray_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            LIGHT_GRAY_WOOL_FAMILY,
            [
                "minecraft:light_gray_wool",
                "chisel:legacy/light_gray_wool",
                "chisel:llama/light_gray_wool",
            ]
        );
    }

    #[test]
    fn vanilla_light_gray_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:light_gray_wool"),
            Some("chisel:legacy/light_gray_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/light_gray_wool"),
            Some("chisel:llama/light_gray_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/light_gray_wool"),
            Some("minecraft:light_gray_wool"),
            "the last light_gray-wool style wraps to vanilla light_gray wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:light_blue_wool"),
            Some("chisel:legacy/light_blue_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn a_stair_is_never_locked() {
        // Upstream refuses `compare[1].contains("stairs")` before it compares anything; a
        // slab of the same material is not refused, so this is the stair rule alone.
        assert!(!lock_matches(
            "minecraft:andesite_stairs",
            "chisel:panel/andesite"
        ));
        assert!(lock_matches(
            "minecraft:andesite_slab",
            "chisel:panel/andesite"
        ));
    }

    #[test]
    fn the_lime_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            LIME_WOOL_FAMILY,
            [
                "minecraft:lime_wool",
                "chisel:legacy/lime_wool",
                "chisel:llama/lime_wool",
            ]
        );
    }

    #[test]
    fn vanilla_lime_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:lime_wool"),
            Some("chisel:legacy/lime_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/lime_wool"),
            Some("chisel:llama/lime_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/lime_wool"),
            Some("minecraft:lime_wool"),
            "the last lime-wool style wraps to vanilla lime wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:light_gray_wool"),
            Some("chisel:legacy/light_gray_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_magenta_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            MAGENTA_WOOL_FAMILY,
            [
                "minecraft:magenta_wool",
                "chisel:legacy/magenta_wool",
                "chisel:llama/magenta_wool",
            ]
        );
    }

    #[test]
    fn vanilla_magenta_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:magenta_wool"),
            Some("chisel:legacy/magenta_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/magenta_wool"),
            Some("chisel:llama/magenta_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/magenta_wool"),
            Some("minecraft:magenta_wool"),
            "the last magenta-wool style wraps to vanilla magenta wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:lime_wool"),
            Some("chisel:legacy/lime_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_orange_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            ORANGE_WOOL_FAMILY,
            [
                "minecraft:orange_wool",
                "chisel:legacy/orange_wool",
                "chisel:llama/orange_wool",
            ]
        );
    }

    #[test]
    fn vanilla_orange_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:orange_wool"),
            Some("chisel:legacy/orange_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/orange_wool"),
            Some("chisel:llama/orange_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/orange_wool"),
            Some("minecraft:orange_wool"),
            "the last orange-wool style wraps to vanilla orange wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:magenta_wool"),
            Some("chisel:legacy/magenta_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_pink_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            PINK_WOOL_FAMILY,
            [
                "minecraft:pink_wool",
                "chisel:legacy/pink_wool",
                "chisel:llama/pink_wool",
            ]
        );
    }

    #[test]
    fn vanilla_pink_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:pink_wool"),
            Some("chisel:legacy/pink_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/pink_wool"),
            Some("chisel:llama/pink_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/pink_wool"),
            Some("minecraft:pink_wool"),
            "the last pink-wool style wraps to vanilla pink wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:orange_wool"),
            Some("chisel:legacy/orange_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_purple_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            PURPLE_WOOL_FAMILY,
            [
                "minecraft:purple_wool",
                "chisel:legacy/purple_wool",
                "chisel:llama/purple_wool",
            ]
        );
    }

    #[test]
    fn vanilla_purple_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:purple_wool"),
            Some("chisel:legacy/purple_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/purple_wool"),
            Some("chisel:llama/purple_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/purple_wool"),
            Some("minecraft:purple_wool"),
            "the last purple-wool style wraps to vanilla purple wool"
        );
        // Another carried wool is its own family, and an uncarried one is no family at all.
        assert_eq!(
            next_variant("minecraft:pink_wool"),
            Some("chisel:legacy/pink_wool")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_red_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            RED_WOOL_FAMILY,
            [
                "minecraft:red_wool",
                "chisel:legacy/red_wool",
                "chisel:llama/red_wool",
            ]
        );
    }

    #[test]
    fn vanilla_red_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:red_wool"),
            Some("chisel:legacy/red_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/red_wool"),
            Some("chisel:llama/red_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/red_wool"),
            Some("minecraft:red_wool"),
            "the last red-wool style wraps to vanilla red wool"
        );
        // Another carried wool is its own family: the walk never crosses colours.
        assert_eq!(
            next_variant("minecraft:purple_wool"),
            Some("chisel:legacy/purple_wool")
        );
    }

    #[test]
    fn the_yellow_wool_group_is_the_upstream_registration_order() {
        assert_eq!(
            YELLOW_WOOL_FAMILY,
            [
                "minecraft:yellow_wool",
                "chisel:legacy/yellow_wool",
                "chisel:llama/yellow_wool",
            ]
        );
    }

    #[test]
    fn vanilla_yellow_wool_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:yellow_wool"),
            Some("chisel:legacy/yellow_wool")
        );
        assert_eq!(
            next_variant("chisel:legacy/yellow_wool"),
            Some("chisel:llama/yellow_wool")
        );
        assert_eq!(
            next_variant("chisel:llama/yellow_wool"),
            Some("minecraft:yellow_wool"),
            "the last yellow-wool style wraps to vanilla yellow wool"
        );
        // Another carried wool is its own family: the walk never crosses colours.
        assert_eq!(
            next_variant("minecraft:red_wool"),
            Some("chisel:legacy/red_wool")
        );
    }

    #[test]
    fn the_lapis_block_group_is_the_upstream_registration_order() {
        assert_eq!(
            LAPIS_BLOCK_FAMILY,
            [
                "minecraft:lapis_block",
                "chisel:chunky/lapis_block",
                "chisel:large_tile/lapis_block",
                "chisel:masonry/lapis_block",
                "chisel:ornate/lapis_block",
                "chisel:ornatelayer/lapis_block",
                "chisel:panel/lapis_block",
                "chisel:panelclassic/lapis_block",
                "chisel:smooth/lapis_block",
                "chisel:zelda/lapis_block",
            ]
        );
    }

    #[test]
    fn vanilla_lapis_block_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:lapis_block"),
            Some("chisel:chunky/lapis_block")
        );
        assert_eq!(
            next_variant("chisel:ornate/lapis_block"),
            Some("chisel:ornatelayer/lapis_block")
        );
        assert_eq!(
            next_variant("chisel:zelda/lapis_block"),
            Some("minecraft:lapis_block"),
            "the last lapis style wraps to vanilla lapis"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:nether_bricks"),
            Some("minecraft:chiseled_nether_bricks")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_diamond_block_group_is_the_upstream_registration_order() {
        assert_eq!(
            DIAMOND_BLOCK_FAMILY,
            [
                "minecraft:diamond_block",
                "chisel:bismuth/diamond_block",
                "chisel:cells/diamond_block",
                "chisel:crushed/diamond_block",
                "chisel:embossed/diamond_block",
                "chisel:four/diamond_block",
                "chisel:fourornate/diamond_block",
                "chisel:gem/diamond_block",
                "chisel:ornatelayer/diamond_block",
                "chisel:simple/diamond_block",
                "chisel:space/diamond_block",
                "chisel:spaceblack/diamond_block",
                "chisel:zelda/diamond_block",
            ]
        );
    }

    #[test]
    fn vanilla_diamond_block_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:diamond_block"),
            Some("chisel:bismuth/diamond_block")
        );
        assert_eq!(
            next_variant("chisel:fourornate/diamond_block"),
            Some("chisel:gem/diamond_block")
        );
        assert_eq!(
            next_variant("chisel:zelda/diamond_block"),
            Some("minecraft:diamond_block"),
            "the last diamond style wraps to vanilla diamond"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:lapis_block"),
            Some("chisel:chunky/lapis_block")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_dirt_group_is_the_upstream_registration_order() {
        assert_eq!(
            DIRT_FAMILY,
            [
                "minecraft:dirt",
                "chisel:bricks/dirt",
                "chisel:bricks2/dirt",
                "chisel:bricks3/dirt",
                "chisel:chunky/dirt",
                "chisel:cobble/dirt",
                "chisel:happy/dirt",
                "chisel:horizontal/dirt",
                "chisel:layer/dirt",
                "chisel:panel/dirt",
                "chisel:reinforced/dirt",
                "chisel:reinforcedcobble/dirt",
                "chisel:vertical/dirt",
            ]
        );
    }

    #[test]
    fn vanilla_dirt_walks_its_styles_and_wraps() {
        assert_eq!(next_variant("minecraft:dirt"), Some("chisel:bricks/dirt"));
        assert_eq!(
            next_variant("chisel:bricks/dirt"),
            Some("chisel:bricks2/dirt")
        );
        assert_eq!(
            next_variant("chisel:vertical/dirt"),
            Some("minecraft:dirt"),
            "the last dirt style wraps to vanilla dirt"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:diamond_block"),
            Some("chisel:bismuth/diamond_block")
        );
    }

    #[test]
    fn the_acacia_planks_group_is_the_upstream_registration_order() {
        assert_eq!(
            ACACIA_PLANKS_FAMILY,
            [
                "minecraft:acacia_planks",
                "chisel:braid/acacia_planks",
                "chisel:crude_horizontal/acacia_planks",
                "chisel:crude_paneling/acacia_planks",
                "chisel:crude_vertical/acacia_planks",
                "chisel:encased/acacia_planks",
                "chisel:encased_large/acacia_planks",
                "chisel:encased_smooth/acacia_planks",
                "chisel:large/acacia_planks",
                "chisel:log_bordered/acacia_planks",
                "chisel:paneling/acacia_planks",
                "chisel:shipping_crate/acacia_planks",
                "chisel:smooth/acacia_planks",
                "chisel:stacked/acacia_planks",
                "chisel:vertical/acacia_planks",
            ]
        );
    }

    #[test]
    fn vanilla_acacia_planks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:acacia_planks"),
            Some("chisel:braid/acacia_planks")
        );
        assert_eq!(
            next_variant("chisel:encased/acacia_planks"),
            Some("chisel:encased_large/acacia_planks")
        );
        assert_eq!(
            next_variant("chisel:vertical/acacia_planks"),
            Some("minecraft:acacia_planks"),
            "the last acacia-planks style wraps to vanilla acacia planks"
        );
        // Another carried family still walks its own members.
        assert_eq!(next_variant("minecraft:dirt"), Some("chisel:bricks/dirt"));
    }

    #[test]
    fn the_birch_planks_group_is_the_upstream_registration_order() {
        assert_eq!(
            BIRCH_PLANKS_FAMILY,
            [
                "minecraft:birch_planks",
                "chisel:braid/birch_planks",
                "chisel:crude_horizontal/birch_planks",
                "chisel:crude_paneling/birch_planks",
                "chisel:crude_vertical/birch_planks",
                "chisel:encased/birch_planks",
                "chisel:encased_large/birch_planks",
                "chisel:encased_smooth/birch_planks",
                "chisel:large/birch_planks",
                "chisel:log_bordered/birch_planks",
                "chisel:paneling/birch_planks",
                "chisel:shipping_crate/birch_planks",
                "chisel:smooth/birch_planks",
                "chisel:stacked/birch_planks",
                "chisel:vertical/birch_planks",
            ]
        );
    }

    #[test]
    fn vanilla_birch_planks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:birch_planks"),
            Some("chisel:braid/birch_planks")
        );
        assert_eq!(
            next_variant("chisel:crude_horizontal/birch_planks"),
            Some("chisel:crude_paneling/birch_planks")
        );
        assert_eq!(
            next_variant("chisel:vertical/birch_planks"),
            Some("minecraft:birch_planks"),
            "the last birch-planks style wraps to vanilla birch planks"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:acacia_planks"),
            Some("chisel:braid/acacia_planks")
        );
    }

    #[test]
    fn the_crimson_planks_group_is_the_upstream_registration_order() {
        assert_eq!(
            CRIMSON_PLANKS_FAMILY,
            [
                "minecraft:crimson_planks",
                "chisel:braid/crimson_planks",
                "chisel:crude_horizontal/crimson_planks",
                "chisel:crude_paneling/crimson_planks",
                "chisel:crude_vertical/crimson_planks",
                "chisel:encased/crimson_planks",
                "chisel:encased_large/crimson_planks",
                "chisel:encased_smooth/crimson_planks",
                "chisel:large/crimson_planks",
                "chisel:log_bordered/crimson_planks",
                "chisel:paneling/crimson_planks",
                "chisel:shipping_crate/crimson_planks",
                "chisel:smooth/crimson_planks",
                "chisel:stacked/crimson_planks",
                "chisel:vertical/crimson_planks",
            ]
        );
    }

    #[test]
    fn vanilla_crimson_planks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:crimson_planks"),
            Some("chisel:braid/crimson_planks")
        );
        assert_eq!(
            next_variant("chisel:crude_horizontal/crimson_planks"),
            Some("chisel:crude_paneling/crimson_planks")
        );
        assert_eq!(
            next_variant("chisel:vertical/crimson_planks"),
            Some("minecraft:crimson_planks"),
            "the last crimson-planks style wraps to vanilla crimson planks"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:birch_planks"),
            Some("chisel:braid/birch_planks")
        );
    }

    #[test]
    fn the_dark_oak_planks_group_is_the_upstream_registration_order() {
        assert_eq!(
            DARK_OAK_PLANKS_FAMILY,
            [
                "minecraft:dark_oak_planks",
                "chisel:braid/dark_oak_planks",
                "chisel:crude_horizontal/dark_oak_planks",
                "chisel:crude_paneling/dark_oak_planks",
                "chisel:crude_vertical/dark_oak_planks",
                "chisel:encased/dark_oak_planks",
                "chisel:encased_large/dark_oak_planks",
                "chisel:encased_smooth/dark_oak_planks",
                "chisel:large/dark_oak_planks",
                "chisel:log_bordered/dark_oak_planks",
                "chisel:paneling/dark_oak_planks",
                "chisel:shipping_crate/dark_oak_planks",
                "chisel:smooth/dark_oak_planks",
                "chisel:stacked/dark_oak_planks",
                "chisel:vertical/dark_oak_planks",
            ]
        );
    }

    #[test]
    fn vanilla_dark_oak_planks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:dark_oak_planks"),
            Some("chisel:braid/dark_oak_planks")
        );
        assert_eq!(
            next_variant("chisel:crude_horizontal/dark_oak_planks"),
            Some("chisel:crude_paneling/dark_oak_planks")
        );
        assert_eq!(
            next_variant("chisel:vertical/dark_oak_planks"),
            Some("minecraft:dark_oak_planks"),
            "the last dark-oak-planks style wraps to vanilla dark oak planks"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:crimson_planks"),
            Some("chisel:braid/crimson_planks")
        );
    }

    #[test]
    fn the_emerald_block_group_is_the_upstream_registration_order() {
        assert_eq!(
            EMERALD_BLOCK_FAMILY,
            [
                "minecraft:emerald_block",
                "chisel:bismuth/emerald_block",
                "chisel:cells/emerald_block",
                "chisel:chunky/emerald_block",
                "chisel:circular/emerald_block",
                "chisel:four/emerald_block",
                "chisel:fourornate/emerald_block",
                "chisel:goldborder/emerald_block",
                "chisel:masonry/emerald_block",
                "chisel:ornate/emerald_block",
                "chisel:panel/emerald_block",
                "chisel:panelclassic/emerald_block",
                "chisel:prism/emerald_block",
                "chisel:smooth/emerald_block",
                "chisel:zelda/emerald_block",
            ]
        );
    }

    #[test]
    fn vanilla_emerald_block_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:emerald_block"),
            Some("chisel:bismuth/emerald_block")
        );
        assert_eq!(
            next_variant("chisel:fourornate/emerald_block"),
            Some("chisel:goldborder/emerald_block")
        );
        assert_eq!(
            next_variant("chisel:zelda/emerald_block"),
            Some("minecraft:emerald_block"),
            "the last emerald style wraps to vanilla emerald"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:dark_oak_planks"),
            Some("chisel:braid/dark_oak_planks")
        );
    }

    #[test]
    fn the_gold_block_group_is_the_upstream_registration_order() {
        assert_eq!(
            GOLD_BLOCK_FAMILY,
            [
                "minecraft:gold_block",
                "chisel:brick/gold_block",
                "chisel:cart/gold_block",
                "chisel:coin_heads/gold_block",
                "chisel:coin_tails/gold_block",
                "chisel:crate_dark/gold_block",
                "chisel:crate_light/gold_block",
                "chisel:largeingot/gold_block",
                "chisel:plates/gold_block",
                "chisel:rivets/gold_block",
                "chisel:simple/gold_block",
                "chisel:smallingot/gold_block",
                "chisel:space/gold_block",
                "chisel:spaceblack/gold_block",
                "chisel:star/gold_block",
            ]
        );
    }

    #[test]
    fn vanilla_gold_block_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:gold_block"),
            Some("chisel:brick/gold_block")
        );
        assert_eq!(
            next_variant("chisel:brick/gold_block"),
            Some("chisel:cart/gold_block")
        );
        assert_eq!(
            next_variant("chisel:star/gold_block"),
            Some("minecraft:gold_block"),
            "the last gold style wraps to vanilla gold"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:emerald_block"),
            Some("chisel:bismuth/emerald_block")
        );
    }

    #[test]
    fn the_jungle_planks_group_is_the_upstream_registration_order() {
        assert_eq!(
            JUNGLE_PLANKS_FAMILY,
            [
                "minecraft:jungle_planks",
                "chisel:braid/jungle_planks",
                "chisel:crude_horizontal/jungle_planks",
                "chisel:crude_paneling/jungle_planks",
                "chisel:crude_vertical/jungle_planks",
                "chisel:encased/jungle_planks",
                "chisel:encased_large/jungle_planks",
                "chisel:encased_smooth/jungle_planks",
                "chisel:large/jungle_planks",
                "chisel:log_bordered/jungle_planks",
                "chisel:paneling/jungle_planks",
                "chisel:shipping_crate/jungle_planks",
                "chisel:smooth/jungle_planks",
                "chisel:stacked/jungle_planks",
                "chisel:vertical/jungle_planks",
            ]
        );
    }

    #[test]
    fn vanilla_jungle_planks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:jungle_planks"),
            Some("chisel:braid/jungle_planks")
        );
        assert_eq!(
            next_variant("chisel:crude_horizontal/jungle_planks"),
            Some("chisel:crude_paneling/jungle_planks")
        );
        assert_eq!(
            next_variant("chisel:vertical/jungle_planks"),
            Some("minecraft:jungle_planks"),
            "the last jungle-planks style wraps to vanilla jungle planks"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:dark_oak_planks"),
            Some("chisel:braid/dark_oak_planks")
        );
    }

    #[test]
    fn the_oak_planks_group_is_the_upstream_registration_order() {
        assert_eq!(
            OAK_PLANKS_FAMILY,
            [
                "minecraft:oak_planks",
                "chisel:braid/oak_planks",
                "chisel:crude_horizontal/oak_planks",
                "chisel:crude_paneling/oak_planks",
                "chisel:crude_vertical/oak_planks",
                "chisel:encased/oak_planks",
                "chisel:encased_large/oak_planks",
                "chisel:encased_smooth/oak_planks",
                "chisel:large/oak_planks",
                "chisel:log_bordered/oak_planks",
                "chisel:paneling/oak_planks",
                "chisel:shipping_crate/oak_planks",
                "chisel:smooth/oak_planks",
                "chisel:stacked/oak_planks",
                "chisel:vertical/oak_planks",
            ]
        );
    }

    #[test]
    fn vanilla_oak_planks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:oak_planks"),
            Some("chisel:braid/oak_planks")
        );
        assert_eq!(
            next_variant("chisel:crude_horizontal/oak_planks"),
            Some("chisel:crude_paneling/oak_planks")
        );
        assert_eq!(
            next_variant("chisel:vertical/oak_planks"),
            Some("minecraft:oak_planks"),
            "the last oak-planks style wraps to vanilla oak planks"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:jungle_planks"),
            Some("chisel:braid/jungle_planks")
        );
    }

    #[test]
    fn the_spruce_planks_group_is_the_upstream_registration_order() {
        assert_eq!(
            SPRUCE_PLANKS_FAMILY,
            [
                "minecraft:spruce_planks",
                "chisel:braid/spruce_planks",
                "chisel:crude_horizontal/spruce_planks",
                "chisel:crude_paneling/spruce_planks",
                "chisel:crude_vertical/spruce_planks",
                "chisel:encased/spruce_planks",
                "chisel:encased_large/spruce_planks",
                "chisel:encased_smooth/spruce_planks",
                "chisel:large/spruce_planks",
                "chisel:log_bordered/spruce_planks",
                "chisel:paneling/spruce_planks",
                "chisel:shipping_crate/spruce_planks",
                "chisel:smooth/spruce_planks",
                "chisel:stacked/spruce_planks",
                "chisel:vertical/spruce_planks",
            ]
        );
    }

    #[test]
    fn vanilla_spruce_planks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:spruce_planks"),
            Some("chisel:braid/spruce_planks")
        );
        assert_eq!(
            next_variant("chisel:stacked/spruce_planks"),
            Some("chisel:vertical/spruce_planks")
        );
        assert_eq!(
            next_variant("chisel:vertical/spruce_planks"),
            Some("minecraft:spruce_planks"),
            "the last spruce-planks style wraps to vanilla spruce planks"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:oak_planks"),
            Some("chisel:braid/oak_planks")
        );
    }

    #[test]
    fn the_iron_block_group_is_the_upstream_registration_order() {
        assert_eq!(
            IRON_BLOCK_FAMILY,
            [
                "minecraft:iron_block",
                "chisel:brick/iron_block",
                "chisel:coin_heads/iron_block",
                "chisel:coin_tails/iron_block",
                "chisel:crate_dark/iron_block",
                "chisel:crate_light/iron_block",
                "chisel:gears/iron_block",
                "chisel:largeingot/iron_block",
                "chisel:moon/iron_block",
                "chisel:plates/iron_block",
                "chisel:rivets/iron_block",
                "chisel:simple/iron_block",
                "chisel:smallingot/iron_block",
                "chisel:space/iron_block",
                "chisel:spaceblack/iron_block",
                "chisel:vents/iron_block",
            ]
        );
    }

    #[test]
    fn vanilla_iron_block_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:iron_block"),
            Some("chisel:brick/iron_block")
        );
        assert_eq!(
            next_variant("chisel:coin_heads/iron_block"),
            Some("chisel:coin_tails/iron_block")
        );
        assert_eq!(
            next_variant("chisel:vents/iron_block"),
            Some("minecraft:iron_block"),
            "the last iron-block style wraps to vanilla iron block"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:spruce_planks"),
            Some("chisel:braid/spruce_planks")
        );
    }

    #[test]
    fn the_glass_group_is_the_upstream_registration_order() {
        assert_eq!(
            GLASS_FAMILY,
            [
                "minecraft:glass",
                "chisel:bubble/glass",
                "chisel:chinese/glass",
                "chisel:chinese2/glass",
                "chisel:chrono/glass",
                "chisel:dungeon/glass",
                "chisel:ironfencemodern/glass",
                "chisel:japanese/glass",
                "chisel:japanese2/glass",
                "chisel:light/glass",
                "chisel:noborder/glass",
                "chisel:ornatesteel/glass",
                "chisel:ornatesteel_old/glass",
                "chisel:screen/glass",
                "chisel:shale/glass",
                "chisel:steelframe/glass",
                "chisel:stone/glass",
                "chisel:streak/glass",
                "chisel:thick/glass",
                "chisel:thin/glass",
            ]
        );
    }

    #[test]
    fn vanilla_glass_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:glass"),
            Some("chisel:bubble/glass"),
            "vanilla glass steps to the first glass style"
        );
        assert_eq!(
            next_variant("chisel:bubble/glass"),
            Some("chisel:chinese/glass")
        );
        assert_eq!(
            next_variant("chisel:thin/glass"),
            Some("minecraft:glass"),
            "the last glass style wraps to vanilla glass"
        );
        // Another carried family still walks its own members.
        assert_eq!(
            next_variant("minecraft:iron_block"),
            Some("chisel:brick/iron_block")
        );
    }

    #[test]
    fn the_redstone_block_group_is_the_upstream_registration_order() {
        assert_eq!(
            REDSTONE_BLOCK_FAMILY,
            [
                "minecraft:redstone_block",
                "chisel:array/redstone_block",
                "chisel:braid/redstone_block",
                "chisel:chaotic_medium/redstone_block",
                "chisel:chaotic_small/redstone_block",
                "chisel:circular/redstone_block",
                "chisel:cracked/redstone_block",
                "chisel:cracked_bricks/redstone_block",
                "chisel:dent/redstone_block",
                "chisel:encased_bricks/redstone_block",
                "chisel:french/redstone_block",
                "chisel:jellybean/redstone_block",
                "chisel:large_tile/redstone_block",
                "chisel:layer/redstone_block",
                "chisel:mosaic/redstone_block",
                "chisel:ornate/redstone_block",
                "chisel:panel/redstone_block",
                "chisel:pillar/redstone_block",
                "chisel:prism/redstone_block",
                "chisel:road/redstone_block",
                "chisel:slant/redstone_block",
                "chisel:small_bricks/redstone_block",
                "chisel:soft_bricks/redstone_block",
                "chisel:solid_bricks/redstone_block",
                "chisel:tiles_medium/redstone_block",
                "chisel:tiles_small/redstone_block",
                "chisel:triple_bricks/redstone_block",
                "chisel:twist/redstone_block",
            ]
        );
    }

    #[test]
    fn vanilla_redstone_block_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:redstone_block"),
            Some("chisel:array/redstone_block")
        );
        assert_eq!(
            next_variant("chisel:panel/redstone_block"),
            Some("chisel:pillar/redstone_block")
        );
        assert_eq!(
            next_variant("chisel:twist/redstone_block"),
            Some("minecraft:redstone_block"),
            "the last redstone style wraps to vanilla redstone"
        );
        // Another carried family still walks its own members.
        assert_eq!(next_variant("minecraft:glass"), Some("chisel:bubble/glass"));
    }

    #[test]
    fn the_black_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            BLACK_CONCRETE_FAMILY,
            [
                "minecraft:black_concrete",
                "chisel:array/black_concrete",
                "chisel:braid/black_concrete",
                "chisel:chaotic_bricks/black_concrete",
                "chisel:chaotic_medium/black_concrete",
                "chisel:chaotic_small/black_concrete",
                "chisel:circular/black_concrete",
                "chisel:cracked/black_concrete",
                "chisel:cracked_bricks/black_concrete",
                "chisel:cut/black_concrete",
                "chisel:dent/black_concrete",
                "chisel:encased_bricks/black_concrete",
                "chisel:french/black_concrete",
                "chisel:jellybean/black_concrete",
                "chisel:large_tile/black_concrete",
                "chisel:layer/black_concrete",
                "chisel:mosaic/black_concrete",
                "chisel:ornate/black_concrete",
                "chisel:panel/black_concrete",
                "chisel:pillar/black_concrete",
                "chisel:prism/black_concrete",
                "chisel:raw/black_concrete",
                "chisel:road/black_concrete",
                "chisel:slant/black_concrete",
                "chisel:small_bricks/black_concrete",
                "chisel:soft_bricks/black_concrete",
                "chisel:solid_bricks/black_concrete",
                "chisel:tiles_medium/black_concrete",
                "chisel:tiles_small/black_concrete",
                "chisel:triple_bricks/black_concrete",
                "chisel:twist/black_concrete",
                "chisel:weaver/black_concrete",
                "chisel:zag/black_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_black_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:black_concrete"),
            Some("chisel:array/black_concrete")
        );
        assert_eq!(
            next_variant("chisel:array/black_concrete"),
            Some("chisel:braid/black_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/black_concrete"),
            Some("minecraft:black_concrete"),
            "the last black-concrete style wraps to vanilla black concrete"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:redstone_block"),
            Some("chisel:array/redstone_block")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_blue_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            BLUE_CONCRETE_FAMILY,
            [
                "minecraft:blue_concrete",
                "chisel:array/blue_concrete",
                "chisel:braid/blue_concrete",
                "chisel:chaotic_bricks/blue_concrete",
                "chisel:chaotic_medium/blue_concrete",
                "chisel:chaotic_small/blue_concrete",
                "chisel:circular/blue_concrete",
                "chisel:cracked/blue_concrete",
                "chisel:cracked_bricks/blue_concrete",
                "chisel:cut/blue_concrete",
                "chisel:dent/blue_concrete",
                "chisel:encased_bricks/blue_concrete",
                "chisel:french/blue_concrete",
                "chisel:jellybean/blue_concrete",
                "chisel:large_tile/blue_concrete",
                "chisel:layer/blue_concrete",
                "chisel:mosaic/blue_concrete",
                "chisel:ornate/blue_concrete",
                "chisel:panel/blue_concrete",
                "chisel:pillar/blue_concrete",
                "chisel:prism/blue_concrete",
                "chisel:raw/blue_concrete",
                "chisel:road/blue_concrete",
                "chisel:slant/blue_concrete",
                "chisel:small_bricks/blue_concrete",
                "chisel:soft_bricks/blue_concrete",
                "chisel:solid_bricks/blue_concrete",
                "chisel:tiles_medium/blue_concrete",
                "chisel:tiles_small/blue_concrete",
                "chisel:triple_bricks/blue_concrete",
                "chisel:twist/blue_concrete",
                "chisel:weaver/blue_concrete",
                "chisel:zag/blue_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_blue_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:blue_concrete"),
            Some("chisel:array/blue_concrete")
        );
        assert_eq!(
            next_variant("chisel:array/blue_concrete"),
            Some("chisel:braid/blue_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/blue_concrete"),
            Some("minecraft:blue_concrete"),
            "the last blue-concrete style wraps to vanilla blue concrete"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:black_concrete"),
            Some("chisel:array/black_concrete")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_brown_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            BROWN_CONCRETE_FAMILY,
            [
                "minecraft:brown_concrete",
                "chisel:array/brown_concrete",
                "chisel:braid/brown_concrete",
                "chisel:chaotic_bricks/brown_concrete",
                "chisel:chaotic_medium/brown_concrete",
                "chisel:chaotic_small/brown_concrete",
                "chisel:circular/brown_concrete",
                "chisel:cracked/brown_concrete",
                "chisel:cracked_bricks/brown_concrete",
                "chisel:cut/brown_concrete",
                "chisel:dent/brown_concrete",
                "chisel:encased_bricks/brown_concrete",
                "chisel:french/brown_concrete",
                "chisel:jellybean/brown_concrete",
                "chisel:large_tile/brown_concrete",
                "chisel:layer/brown_concrete",
                "chisel:mosaic/brown_concrete",
                "chisel:ornate/brown_concrete",
                "chisel:panel/brown_concrete",
                "chisel:pillar/brown_concrete",
                "chisel:prism/brown_concrete",
                "chisel:raw/brown_concrete",
                "chisel:road/brown_concrete",
                "chisel:slant/brown_concrete",
                "chisel:small_bricks/brown_concrete",
                "chisel:soft_bricks/brown_concrete",
                "chisel:solid_bricks/brown_concrete",
                "chisel:tiles_medium/brown_concrete",
                "chisel:tiles_small/brown_concrete",
                "chisel:triple_bricks/brown_concrete",
                "chisel:twist/brown_concrete",
                "chisel:weaver/brown_concrete",
                "chisel:zag/brown_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_brown_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:brown_concrete"),
            Some("chisel:array/brown_concrete")
        );
        assert_eq!(
            next_variant("chisel:array/brown_concrete"),
            Some("chisel:braid/brown_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/brown_concrete"),
            Some("minecraft:brown_concrete"),
            "the last brown-concrete style wraps to vanilla brown concrete"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:blue_concrete"),
            Some("chisel:array/blue_concrete")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_bricks_group_is_the_upstream_registration_order() {
        assert_eq!(
            BRICKS_FAMILY,
            [
                "minecraft:bricks",
                "chisel:array/bricks",
                "chisel:braid/bricks",
                "chisel:chaotic_bricks/bricks",
                "chisel:chaotic_medium/bricks",
                "chisel:chaotic_small/bricks",
                "chisel:circular/bricks",
                "chisel:cracked/bricks",
                "chisel:cracked_bricks/bricks",
                "chisel:cut/bricks",
                "chisel:dent/bricks",
                "chisel:encased_bricks/bricks",
                "chisel:french/bricks",
                "chisel:jellybean/bricks",
                "chisel:large_tile/bricks",
                "chisel:layer/bricks",
                "chisel:mosaic/bricks",
                "chisel:ornate/bricks",
                "chisel:panel/bricks",
                "chisel:pillar/bricks",
                "chisel:prism/bricks",
                "chisel:raw/bricks",
                "chisel:road/bricks",
                "chisel:slant/bricks",
                "chisel:small_bricks/bricks",
                "chisel:soft_bricks/bricks",
                "chisel:solid_bricks/bricks",
                "chisel:tiles_medium/bricks",
                "chisel:tiles_small/bricks",
                "chisel:triple_bricks/bricks",
                "chisel:twist/bricks",
                "chisel:weaver/bricks",
                "chisel:zag/bricks",
            ]
        );
    }

    #[test]
    fn vanilla_bricks_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:bricks"),
            Some("chisel:array/bricks"),
            "the vanilla block leads into the family's first style"
        );
        assert_eq!(
            next_variant("chisel:array/bricks"),
            Some("chisel:braid/bricks")
        );
        assert_eq!(
            next_variant("chisel:zag/bricks"),
            Some("minecraft:bricks"),
            "the last bricks style wraps to vanilla bricks"
        );
        // Another carried family still walks its own members, and a block in no
        // carried family is no family at all.
        assert_eq!(
            next_variant("minecraft:brown_concrete"),
            Some("chisel:array/brown_concrete")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_cobblestone_group_is_the_upstream_registration_order() {
        assert_eq!(
            COBBLESTONE_FAMILY,
            [
                "minecraft:cobblestone",
                "chisel:array/cobblestone",
                "chisel:braid/cobblestone",
                "chisel:chaotic_bricks/cobblestone",
                "chisel:chaotic_medium/cobblestone",
                "chisel:chaotic_small/cobblestone",
                "chisel:circular/cobblestone",
                "chisel:cracked/cobblestone",
                "chisel:cracked_bricks/cobblestone",
                "chisel:cut/cobblestone",
                "chisel:dent/cobblestone",
                "chisel:encased_bricks/cobblestone",
                "chisel:french/cobblestone",
                "chisel:jellybean/cobblestone",
                "chisel:large_tile/cobblestone",
                "chisel:layer/cobblestone",
                "chisel:mosaic/cobblestone",
                "chisel:ornate/cobblestone",
                "chisel:panel/cobblestone",
                "chisel:pillar/cobblestone",
                "chisel:prism/cobblestone",
                "chisel:raw/cobblestone",
                "chisel:road/cobblestone",
                "chisel:slant/cobblestone",
                "chisel:small_bricks/cobblestone",
                "chisel:soft_bricks/cobblestone",
                "chisel:solid_bricks/cobblestone",
                "chisel:tiles_medium/cobblestone",
                "chisel:tiles_small/cobblestone",
                "chisel:triple_bricks/cobblestone",
                "chisel:twist/cobblestone",
                "chisel:weaver/cobblestone",
                "chisel:zag/cobblestone",
            ]
        );
    }

    #[test]
    fn vanilla_cobblestone_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:cobblestone"),
            Some("chisel:array/cobblestone"),
            "the vanilla block leads into the family's first style"
        );
        assert_eq!(
            next_variant("chisel:array/cobblestone"),
            Some("chisel:braid/cobblestone")
        );
        assert_eq!(
            next_variant("chisel:zag/cobblestone"),
            Some("minecraft:cobblestone"),
            "the last cobblestone style wraps to vanilla cobblestone"
        );
        // Another carried family still walks its own members, and a block in no
        // carried family is no family at all.
        assert_eq!(
            next_variant("minecraft:bricks"),
            Some("chisel:array/bricks")
        );
        assert_eq!(next_variant("minecraft:mossy_cobblestone"), None);
    }

    #[test]
    fn the_cyan_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            CYAN_CONCRETE_FAMILY,
            [
                "minecraft:cyan_concrete",
                "chisel:array/cyan_concrete",
                "chisel:braid/cyan_concrete",
                "chisel:chaotic_bricks/cyan_concrete",
                "chisel:chaotic_medium/cyan_concrete",
                "chisel:chaotic_small/cyan_concrete",
                "chisel:circular/cyan_concrete",
                "chisel:cracked/cyan_concrete",
                "chisel:cracked_bricks/cyan_concrete",
                "chisel:cut/cyan_concrete",
                "chisel:dent/cyan_concrete",
                "chisel:encased_bricks/cyan_concrete",
                "chisel:french/cyan_concrete",
                "chisel:jellybean/cyan_concrete",
                "chisel:large_tile/cyan_concrete",
                "chisel:layer/cyan_concrete",
                "chisel:mosaic/cyan_concrete",
                "chisel:ornate/cyan_concrete",
                "chisel:panel/cyan_concrete",
                "chisel:pillar/cyan_concrete",
                "chisel:prism/cyan_concrete",
                "chisel:raw/cyan_concrete",
                "chisel:road/cyan_concrete",
                "chisel:slant/cyan_concrete",
                "chisel:small_bricks/cyan_concrete",
                "chisel:soft_bricks/cyan_concrete",
                "chisel:solid_bricks/cyan_concrete",
                "chisel:tiles_medium/cyan_concrete",
                "chisel:tiles_small/cyan_concrete",
                "chisel:triple_bricks/cyan_concrete",
                "chisel:twist/cyan_concrete",
                "chisel:weaver/cyan_concrete",
                "chisel:zag/cyan_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_cyan_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:cyan_concrete"),
            Some("chisel:array/cyan_concrete"),
            "the vanilla block leads into the family's first style"
        );
        assert_eq!(
            next_variant("chisel:array/cyan_concrete"),
            Some("chisel:braid/cyan_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/cyan_concrete"),
            Some("minecraft:cyan_concrete"),
            "the last cyan_concrete style wraps to vanilla cyan_concrete"
        );
        // Another carried family still walks its own members, and a block in no
        // carried family is no family at all.
        assert_eq!(
            next_variant("minecraft:cobblestone"),
            Some("chisel:array/cobblestone")
        );
        assert_eq!(next_variant("minecraft:cyan_terracotta"), None);
    }

    #[test]
    fn the_diorite_group_is_the_upstream_registration_order() {
        assert_eq!(
            DIORITE_FAMILY,
            [
                "minecraft:diorite",
                "minecraft:polished_diorite",
                "chisel:array/diorite",
                "chisel:braid/diorite",
                "chisel:chaotic_bricks/diorite",
                "chisel:chaotic_medium/diorite",
                "chisel:chaotic_small/diorite",
                "chisel:circular/diorite",
                "chisel:cracked/diorite",
                "chisel:cracked_bricks/diorite",
                "chisel:cut/diorite",
                "chisel:dent/diorite",
                "chisel:encased_bricks/diorite",
                "chisel:french/diorite",
                "chisel:jellybean/diorite",
                "chisel:large_tile/diorite",
                "chisel:layer/diorite",
                "chisel:mosaic/diorite",
                "chisel:ornate/diorite",
                "chisel:panel/diorite",
                "chisel:pillar/diorite",
                "chisel:prism/diorite",
                "chisel:raw/diorite",
                "chisel:road/diorite",
                "chisel:slant/diorite",
                "chisel:small_bricks/diorite",
                "chisel:soft_bricks/diorite",
                "chisel:solid_bricks/diorite",
                "chisel:tiles_medium/diorite",
                "chisel:tiles_small/diorite",
                "chisel:triple_bricks/diorite",
                "chisel:twist/diorite",
                "chisel:weaver/diorite",
                "chisel:zag/diorite",
            ]
        );
    }

    #[test]
    fn vanilla_diorite_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:diorite"),
            Some("minecraft:polished_diorite"),
            "upstream's VanillaChisel registers diorite then polished diorite"
        );
        assert_eq!(
            next_variant("minecraft:polished_diorite"),
            Some("chisel:array/diorite"),
            "the polished block leads into the family's first style"
        );
        assert_eq!(
            next_variant("chisel:array/diorite"),
            Some("chisel:braid/diorite")
        );
        assert_eq!(
            next_variant("chisel:zag/diorite"),
            Some("minecraft:diorite"),
            "the last diorite style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and a block in no
        // carried family is no family at all.
        assert_eq!(
            next_variant("minecraft:cyan_concrete"),
            Some("chisel:array/cyan_concrete")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_end_stone_group_is_the_upstream_registration_order() {
        assert_eq!(
            END_STONE_FAMILY,
            [
                "minecraft:end_stone",
                "minecraft:end_stone_bricks",
                "chisel:array/end_stone",
                "chisel:braid/end_stone",
                "chisel:chaotic_bricks/end_stone",
                "chisel:chaotic_medium/end_stone",
                "chisel:chaotic_small/end_stone",
                "chisel:circular/end_stone",
                "chisel:cracked/end_stone",
                "chisel:cracked_bricks/end_stone",
                "chisel:cut/end_stone",
                "chisel:dent/end_stone",
                "chisel:encased_bricks/end_stone",
                "chisel:french/end_stone",
                "chisel:jellybean/end_stone",
                "chisel:large_tile/end_stone",
                "chisel:layer/end_stone",
                "chisel:mosaic/end_stone",
                "chisel:ornate/end_stone",
                "chisel:panel/end_stone",
                "chisel:pillar/end_stone",
                "chisel:prism/end_stone",
                "chisel:raw/end_stone",
                "chisel:road/end_stone",
                "chisel:slant/end_stone",
                "chisel:small_bricks/end_stone",
                "chisel:soft_bricks/end_stone",
                "chisel:solid_bricks/end_stone",
                "chisel:tiles_medium/end_stone",
                "chisel:tiles_small/end_stone",
                "chisel:triple_bricks/end_stone",
                "chisel:twist/end_stone",
                "chisel:weaver/end_stone",
                "chisel:zag/end_stone",
            ]
        );
    }

    #[test]
    fn vanilla_end_stone_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:end_stone"),
            Some("minecraft:end_stone_bricks"),
            "upstream's VanillaChisel registers end_stone then end_stone_bricks"
        );
        assert_eq!(
            next_variant("minecraft:end_stone_bricks"),
            Some("chisel:array/end_stone"),
            "the bricks lead into the family's first style"
        );
        assert_eq!(
            next_variant("chisel:array/end_stone"),
            Some("chisel:braid/end_stone")
        );
        assert_eq!(
            next_variant("chisel:zag/end_stone"),
            Some("minecraft:end_stone"),
            "the last end_stone style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and a block in no
        // carried family is no family at all.
        assert_eq!(
            next_variant("minecraft:diorite"),
            Some("minecraft:polished_diorite")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_glowstone_group_is_the_upstream_registration_order() {
        assert_eq!(
            GLOWSTONE_FAMILY,
            [
                "minecraft:glowstone",
                "chisel:array/glowstone",
                "chisel:bismuth/glowstone",
                "chisel:braid/glowstone",
                "chisel:chaotic_medium/glowstone",
                "chisel:chaotic_small/glowstone",
                "chisel:circular/glowstone",
                "chisel:cracked/glowstone",
                "chisel:cracked_bricks/glowstone",
                "chisel:dent/glowstone",
                "chisel:encased_bricks/glowstone",
                "chisel:french/glowstone",
                "chisel:jellybean/glowstone",
                "chisel:large_tile/glowstone",
                "chisel:large_tile_bismuth/glowstone",
                "chisel:layer/glowstone",
                "chisel:mosaic/glowstone",
                "chisel:neon/glowstone",
                "chisel:neon_panel/glowstone",
                "chisel:ornate/glowstone",
                "chisel:panel/glowstone",
                "chisel:pillar/glowstone",
                "chisel:prism/glowstone",
                "chisel:road/glowstone",
                "chisel:slant/glowstone",
                "chisel:small_bricks/glowstone",
                "chisel:soft_bricks/glowstone",
                "chisel:solid_bricks/glowstone",
                "chisel:tiles_medium/glowstone",
                "chisel:tiles_medium_bismuth/glowstone",
                "chisel:tiles_small/glowstone",
                "chisel:triple_bricks/glowstone",
                "chisel:twist/glowstone",
            ]
        );
    }

    #[test]
    fn vanilla_glowstone_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:glowstone"),
            Some("chisel:array/glowstone"),
            "upstream's VanillaChisel has no glowstone pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/glowstone"),
            Some("chisel:bismuth/glowstone")
        );
        assert_eq!(
            next_variant("chisel:twist/glowstone"),
            Some("minecraft:glowstone"),
            "the last glowstone style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and a block in no
        // carried family is no family at all.
        assert_eq!(
            next_variant("minecraft:diorite"),
            Some("minecraft:polished_diorite")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_granite_group_is_the_upstream_registration_order() {
        assert_eq!(
            GRANITE_FAMILY,
            [
                "minecraft:granite",
                "minecraft:polished_granite",
                "chisel:array/granite",
                "chisel:braid/granite",
                "chisel:chaotic_bricks/granite",
                "chisel:chaotic_medium/granite",
                "chisel:chaotic_small/granite",
                "chisel:circular/granite",
                "chisel:cracked/granite",
                "chisel:cracked_bricks/granite",
                "chisel:cut/granite",
                "chisel:dent/granite",
                "chisel:encased_bricks/granite",
                "chisel:french/granite",
                "chisel:jellybean/granite",
                "chisel:large_tile/granite",
                "chisel:layer/granite",
                "chisel:mosaic/granite",
                "chisel:ornate/granite",
                "chisel:panel/granite",
                "chisel:pillar/granite",
                "chisel:prism/granite",
                "chisel:raw/granite",
                "chisel:road/granite",
                "chisel:slant/granite",
                "chisel:small_bricks/granite",
                "chisel:soft_bricks/granite",
                "chisel:solid_bricks/granite",
                "chisel:tiles_medium/granite",
                "chisel:tiles_small/granite",
                "chisel:triple_bricks/granite",
                "chisel:twist/granite",
                "chisel:weaver/granite",
                "chisel:zag/granite",
            ]
        );
    }

    #[test]
    fn vanilla_granite_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:granite"),
            Some("minecraft:polished_granite"),
            "upstream's VanillaChisel registers granite then polished granite"
        );
        assert_eq!(
            next_variant("minecraft:polished_granite"),
            Some("chisel:array/granite"),
            "the polished block leads into the family's first style"
        );
        assert_eq!(
            next_variant("chisel:array/granite"),
            Some("chisel:braid/granite")
        );
        assert_eq!(
            next_variant("chisel:zag/granite"),
            Some("minecraft:granite"),
            "the last granite style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and a block in no
        // carried family is no family at all.
        assert_eq!(
            next_variant("minecraft:diorite"),
            Some("minecraft:polished_diorite")
        );
        assert_eq!(next_variant("minecraft:gravel"), None);
    }

    #[test]
    fn the_gray_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            GRAY_CONCRETE_FAMILY,
            [
                "minecraft:gray_concrete",
                "chisel:array/gray_concrete",
                "chisel:braid/gray_concrete",
                "chisel:chaotic_bricks/gray_concrete",
                "chisel:chaotic_medium/gray_concrete",
                "chisel:chaotic_small/gray_concrete",
                "chisel:circular/gray_concrete",
                "chisel:cracked/gray_concrete",
                "chisel:cracked_bricks/gray_concrete",
                "chisel:cut/gray_concrete",
                "chisel:dent/gray_concrete",
                "chisel:encased_bricks/gray_concrete",
                "chisel:french/gray_concrete",
                "chisel:jellybean/gray_concrete",
                "chisel:large_tile/gray_concrete",
                "chisel:layer/gray_concrete",
                "chisel:mosaic/gray_concrete",
                "chisel:ornate/gray_concrete",
                "chisel:panel/gray_concrete",
                "chisel:pillar/gray_concrete",
                "chisel:prism/gray_concrete",
                "chisel:raw/gray_concrete",
                "chisel:road/gray_concrete",
                "chisel:slant/gray_concrete",
                "chisel:small_bricks/gray_concrete",
                "chisel:soft_bricks/gray_concrete",
                "chisel:solid_bricks/gray_concrete",
                "chisel:tiles_medium/gray_concrete",
                "chisel:tiles_small/gray_concrete",
                "chisel:triple_bricks/gray_concrete",
                "chisel:twist/gray_concrete",
                "chisel:weaver/gray_concrete",
                "chisel:zag/gray_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_gray_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:gray_concrete"),
            Some("chisel:array/gray_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/gray_concrete"),
            Some("chisel:braid/gray_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/gray_concrete"),
            Some("minecraft:gray_concrete"),
            "the last gray-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:granite"),
            Some("minecraft:polished_granite")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_green_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            GREEN_CONCRETE_FAMILY,
            [
                "minecraft:green_concrete",
                "chisel:array/green_concrete",
                "chisel:braid/green_concrete",
                "chisel:chaotic_bricks/green_concrete",
                "chisel:chaotic_medium/green_concrete",
                "chisel:chaotic_small/green_concrete",
                "chisel:circular/green_concrete",
                "chisel:cracked/green_concrete",
                "chisel:cracked_bricks/green_concrete",
                "chisel:cut/green_concrete",
                "chisel:dent/green_concrete",
                "chisel:encased_bricks/green_concrete",
                "chisel:french/green_concrete",
                "chisel:jellybean/green_concrete",
                "chisel:large_tile/green_concrete",
                "chisel:layer/green_concrete",
                "chisel:mosaic/green_concrete",
                "chisel:ornate/green_concrete",
                "chisel:panel/green_concrete",
                "chisel:pillar/green_concrete",
                "chisel:prism/green_concrete",
                "chisel:raw/green_concrete",
                "chisel:road/green_concrete",
                "chisel:slant/green_concrete",
                "chisel:small_bricks/green_concrete",
                "chisel:soft_bricks/green_concrete",
                "chisel:solid_bricks/green_concrete",
                "chisel:tiles_medium/green_concrete",
                "chisel:tiles_small/green_concrete",
                "chisel:triple_bricks/green_concrete",
                "chisel:twist/green_concrete",
                "chisel:weaver/green_concrete",
                "chisel:zag/green_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_green_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:green_concrete"),
            Some("chisel:array/green_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/green_concrete"),
            Some("chisel:braid/green_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/green_concrete"),
            Some("minecraft:green_concrete"),
            "the last green-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:granite"),
            Some("minecraft:polished_granite")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_ice_group_is_the_upstream_registration_order() {
        assert_eq!(
            ICE_FAMILY,
            [
                "minecraft:ice",
                "chisel:array/ice",
                "chisel:braid/ice",
                "chisel:chaotic_bricks/ice",
                "chisel:chaotic_medium/ice",
                "chisel:chaotic_small/ice",
                "chisel:circular/ice",
                "chisel:cracked/ice",
                "chisel:cracked_bricks/ice",
                "chisel:cut/ice",
                "chisel:dent/ice",
                "chisel:encased_bricks/ice",
                "chisel:french/ice",
                "chisel:jellybean/ice",
                "chisel:large_tile/ice",
                "chisel:layer/ice",
                "chisel:mosaic/ice",
                "chisel:ornate/ice",
                "chisel:panel/ice",
                "chisel:pillar/ice",
                "chisel:prism/ice",
                "chisel:raw/ice",
                "chisel:road/ice",
                "chisel:slant/ice",
                "chisel:small_bricks/ice",
                "chisel:soft_bricks/ice",
                "chisel:solid_bricks/ice",
                "chisel:tiles_medium/ice",
                "chisel:tiles_small/ice",
                "chisel:triple_bricks/ice",
                "chisel:twist/ice",
                "chisel:weaver/ice",
                "chisel:zag/ice",
            ]
        );
    }

    #[test]
    fn vanilla_ice_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:ice"),
            Some("chisel:array/ice"),
            "upstream's VanillaChisel has no ice pair: EzReg's base block leads into the first style"
        );
        assert_eq!(next_variant("chisel:array/ice"), Some("chisel:braid/ice"));
        assert_eq!(
            next_variant("chisel:zag/ice"),
            Some("minecraft:ice"),
            "the last ice style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and packed ice is no family at all.
        assert_eq!(
            next_variant("minecraft:granite"),
            Some("minecraft:polished_granite")
        );
        assert_eq!(next_variant("minecraft:packed_ice"), None);
    }

    #[test]
    fn the_light_blue_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            LIGHT_BLUE_CONCRETE_FAMILY,
            [
                "minecraft:light_blue_concrete",
                "chisel:array/light_blue_concrete",
                "chisel:braid/light_blue_concrete",
                "chisel:chaotic_bricks/light_blue_concrete",
                "chisel:chaotic_medium/light_blue_concrete",
                "chisel:chaotic_small/light_blue_concrete",
                "chisel:circular/light_blue_concrete",
                "chisel:cracked/light_blue_concrete",
                "chisel:cracked_bricks/light_blue_concrete",
                "chisel:cut/light_blue_concrete",
                "chisel:dent/light_blue_concrete",
                "chisel:encased_bricks/light_blue_concrete",
                "chisel:french/light_blue_concrete",
                "chisel:jellybean/light_blue_concrete",
                "chisel:large_tile/light_blue_concrete",
                "chisel:layer/light_blue_concrete",
                "chisel:mosaic/light_blue_concrete",
                "chisel:ornate/light_blue_concrete",
                "chisel:panel/light_blue_concrete",
                "chisel:pillar/light_blue_concrete",
                "chisel:prism/light_blue_concrete",
                "chisel:raw/light_blue_concrete",
                "chisel:road/light_blue_concrete",
                "chisel:slant/light_blue_concrete",
                "chisel:small_bricks/light_blue_concrete",
                "chisel:soft_bricks/light_blue_concrete",
                "chisel:solid_bricks/light_blue_concrete",
                "chisel:tiles_medium/light_blue_concrete",
                "chisel:tiles_small/light_blue_concrete",
                "chisel:triple_bricks/light_blue_concrete",
                "chisel:twist/light_blue_concrete",
                "chisel:weaver/light_blue_concrete",
                "chisel:zag/light_blue_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_light_blue_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:light_blue_concrete"),
            Some("chisel:array/light_blue_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/light_blue_concrete"),
            Some("chisel:braid/light_blue_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/light_blue_concrete"),
            Some("minecraft:light_blue_concrete"),
            "the last light-blue-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:granite"),
            Some("minecraft:polished_granite")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_light_gray_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            LIGHT_GRAY_CONCRETE_FAMILY,
            [
                "minecraft:light_gray_concrete",
                "chisel:array/light_gray_concrete",
                "chisel:braid/light_gray_concrete",
                "chisel:chaotic_bricks/light_gray_concrete",
                "chisel:chaotic_medium/light_gray_concrete",
                "chisel:chaotic_small/light_gray_concrete",
                "chisel:circular/light_gray_concrete",
                "chisel:cracked/light_gray_concrete",
                "chisel:cracked_bricks/light_gray_concrete",
                "chisel:cut/light_gray_concrete",
                "chisel:dent/light_gray_concrete",
                "chisel:encased_bricks/light_gray_concrete",
                "chisel:french/light_gray_concrete",
                "chisel:jellybean/light_gray_concrete",
                "chisel:large_tile/light_gray_concrete",
                "chisel:layer/light_gray_concrete",
                "chisel:mosaic/light_gray_concrete",
                "chisel:ornate/light_gray_concrete",
                "chisel:panel/light_gray_concrete",
                "chisel:pillar/light_gray_concrete",
                "chisel:prism/light_gray_concrete",
                "chisel:raw/light_gray_concrete",
                "chisel:road/light_gray_concrete",
                "chisel:slant/light_gray_concrete",
                "chisel:small_bricks/light_gray_concrete",
                "chisel:soft_bricks/light_gray_concrete",
                "chisel:solid_bricks/light_gray_concrete",
                "chisel:tiles_medium/light_gray_concrete",
                "chisel:tiles_small/light_gray_concrete",
                "chisel:triple_bricks/light_gray_concrete",
                "chisel:twist/light_gray_concrete",
                "chisel:weaver/light_gray_concrete",
                "chisel:zag/light_gray_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_light_gray_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:light_gray_concrete"),
            Some("chisel:array/light_gray_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/light_gray_concrete"),
            Some("chisel:braid/light_gray_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/light_gray_concrete"),
            Some("minecraft:light_gray_concrete"),
            "the last light-gray-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:granite"),
            Some("minecraft:polished_granite")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_lime_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            LIME_CONCRETE_FAMILY,
            [
                "minecraft:lime_concrete",
                "chisel:array/lime_concrete",
                "chisel:braid/lime_concrete",
                "chisel:chaotic_bricks/lime_concrete",
                "chisel:chaotic_medium/lime_concrete",
                "chisel:chaotic_small/lime_concrete",
                "chisel:circular/lime_concrete",
                "chisel:cracked/lime_concrete",
                "chisel:cracked_bricks/lime_concrete",
                "chisel:cut/lime_concrete",
                "chisel:dent/lime_concrete",
                "chisel:encased_bricks/lime_concrete",
                "chisel:french/lime_concrete",
                "chisel:jellybean/lime_concrete",
                "chisel:large_tile/lime_concrete",
                "chisel:layer/lime_concrete",
                "chisel:mosaic/lime_concrete",
                "chisel:ornate/lime_concrete",
                "chisel:panel/lime_concrete",
                "chisel:pillar/lime_concrete",
                "chisel:prism/lime_concrete",
                "chisel:raw/lime_concrete",
                "chisel:road/lime_concrete",
                "chisel:slant/lime_concrete",
                "chisel:small_bricks/lime_concrete",
                "chisel:soft_bricks/lime_concrete",
                "chisel:solid_bricks/lime_concrete",
                "chisel:tiles_medium/lime_concrete",
                "chisel:tiles_small/lime_concrete",
                "chisel:triple_bricks/lime_concrete",
                "chisel:twist/lime_concrete",
                "chisel:weaver/lime_concrete",
                "chisel:zag/lime_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_lime_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:lime_concrete"),
            Some("chisel:array/lime_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/lime_concrete"),
            Some("chisel:braid/lime_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/lime_concrete"),
            Some("minecraft:lime_concrete"),
            "the last lime-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:granite"),
            Some("minecraft:polished_granite")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_magenta_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            MAGENTA_CONCRETE_FAMILY,
            [
                "minecraft:magenta_concrete",
                "chisel:array/magenta_concrete",
                "chisel:braid/magenta_concrete",
                "chisel:chaotic_bricks/magenta_concrete",
                "chisel:chaotic_medium/magenta_concrete",
                "chisel:chaotic_small/magenta_concrete",
                "chisel:circular/magenta_concrete",
                "chisel:cracked/magenta_concrete",
                "chisel:cracked_bricks/magenta_concrete",
                "chisel:cut/magenta_concrete",
                "chisel:dent/magenta_concrete",
                "chisel:encased_bricks/magenta_concrete",
                "chisel:french/magenta_concrete",
                "chisel:jellybean/magenta_concrete",
                "chisel:large_tile/magenta_concrete",
                "chisel:layer/magenta_concrete",
                "chisel:mosaic/magenta_concrete",
                "chisel:ornate/magenta_concrete",
                "chisel:panel/magenta_concrete",
                "chisel:pillar/magenta_concrete",
                "chisel:prism/magenta_concrete",
                "chisel:raw/magenta_concrete",
                "chisel:road/magenta_concrete",
                "chisel:slant/magenta_concrete",
                "chisel:small_bricks/magenta_concrete",
                "chisel:soft_bricks/magenta_concrete",
                "chisel:solid_bricks/magenta_concrete",
                "chisel:tiles_medium/magenta_concrete",
                "chisel:tiles_small/magenta_concrete",
                "chisel:triple_bricks/magenta_concrete",
                "chisel:twist/magenta_concrete",
                "chisel:weaver/magenta_concrete",
                "chisel:zag/magenta_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_magenta_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:magenta_concrete"),
            Some("chisel:array/magenta_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/magenta_concrete"),
            Some("chisel:braid/magenta_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/magenta_concrete"),
            Some("minecraft:magenta_concrete"),
            "the last magenta-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:lime_concrete"),
            Some("chisel:array/lime_concrete")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_orange_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            ORANGE_CONCRETE_FAMILY,
            [
                "minecraft:orange_concrete",
                "chisel:array/orange_concrete",
                "chisel:braid/orange_concrete",
                "chisel:chaotic_bricks/orange_concrete",
                "chisel:chaotic_medium/orange_concrete",
                "chisel:chaotic_small/orange_concrete",
                "chisel:circular/orange_concrete",
                "chisel:cracked/orange_concrete",
                "chisel:cracked_bricks/orange_concrete",
                "chisel:cut/orange_concrete",
                "chisel:dent/orange_concrete",
                "chisel:encased_bricks/orange_concrete",
                "chisel:french/orange_concrete",
                "chisel:jellybean/orange_concrete",
                "chisel:large_tile/orange_concrete",
                "chisel:layer/orange_concrete",
                "chisel:mosaic/orange_concrete",
                "chisel:ornate/orange_concrete",
                "chisel:panel/orange_concrete",
                "chisel:pillar/orange_concrete",
                "chisel:prism/orange_concrete",
                "chisel:raw/orange_concrete",
                "chisel:road/orange_concrete",
                "chisel:slant/orange_concrete",
                "chisel:small_bricks/orange_concrete",
                "chisel:soft_bricks/orange_concrete",
                "chisel:solid_bricks/orange_concrete",
                "chisel:tiles_medium/orange_concrete",
                "chisel:tiles_small/orange_concrete",
                "chisel:triple_bricks/orange_concrete",
                "chisel:twist/orange_concrete",
                "chisel:weaver/orange_concrete",
                "chisel:zag/orange_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_orange_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:orange_concrete"),
            Some("chisel:array/orange_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/orange_concrete"),
            Some("chisel:braid/orange_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/orange_concrete"),
            Some("minecraft:orange_concrete"),
            "the last orange-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:magenta_concrete"),
            Some("chisel:array/magenta_concrete")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_pink_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            PINK_CONCRETE_FAMILY,
            [
                "minecraft:pink_concrete",
                "chisel:array/pink_concrete",
                "chisel:braid/pink_concrete",
                "chisel:chaotic_bricks/pink_concrete",
                "chisel:chaotic_medium/pink_concrete",
                "chisel:chaotic_small/pink_concrete",
                "chisel:circular/pink_concrete",
                "chisel:cracked/pink_concrete",
                "chisel:cracked_bricks/pink_concrete",
                "chisel:cut/pink_concrete",
                "chisel:dent/pink_concrete",
                "chisel:encased_bricks/pink_concrete",
                "chisel:french/pink_concrete",
                "chisel:jellybean/pink_concrete",
                "chisel:large_tile/pink_concrete",
                "chisel:layer/pink_concrete",
                "chisel:mosaic/pink_concrete",
                "chisel:ornate/pink_concrete",
                "chisel:panel/pink_concrete",
                "chisel:pillar/pink_concrete",
                "chisel:prism/pink_concrete",
                "chisel:raw/pink_concrete",
                "chisel:road/pink_concrete",
                "chisel:slant/pink_concrete",
                "chisel:small_bricks/pink_concrete",
                "chisel:soft_bricks/pink_concrete",
                "chisel:solid_bricks/pink_concrete",
                "chisel:tiles_medium/pink_concrete",
                "chisel:tiles_small/pink_concrete",
                "chisel:triple_bricks/pink_concrete",
                "chisel:twist/pink_concrete",
                "chisel:weaver/pink_concrete",
                "chisel:zag/pink_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_pink_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:pink_concrete"),
            Some("chisel:array/pink_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/pink_concrete"),
            Some("chisel:braid/pink_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/pink_concrete"),
            Some("minecraft:pink_concrete"),
            "the last pink-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:orange_concrete"),
            Some("chisel:array/orange_concrete")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_prismarine_group_is_the_upstream_registration_order() {
        assert_eq!(
            PRISMARINE_FAMILY,
            [
                "minecraft:prismarine",
                "chisel:array/prismarine",
                "chisel:braid/prismarine",
                "chisel:chaotic_bricks/prismarine",
                "chisel:chaotic_medium/prismarine",
                "chisel:chaotic_small/prismarine",
                "chisel:circular/prismarine",
                "chisel:cracked/prismarine",
                "chisel:cracked_bricks/prismarine",
                "chisel:cut/prismarine",
                "chisel:dent/prismarine",
                "chisel:encased_bricks/prismarine",
                "chisel:french/prismarine",
                "chisel:jellybean/prismarine",
                "chisel:large_tile/prismarine",
                "chisel:layer/prismarine",
                "chisel:mosaic/prismarine",
                "chisel:ornate/prismarine",
                "chisel:panel/prismarine",
                "chisel:pillar/prismarine",
                "chisel:prism/prismarine",
                "chisel:raw/prismarine",
                "chisel:road/prismarine",
                "chisel:slant/prismarine",
                "chisel:small_bricks/prismarine",
                "chisel:soft_bricks/prismarine",
                "chisel:solid_bricks/prismarine",
                "chisel:tiles_medium/prismarine",
                "chisel:tiles_small/prismarine",
                "chisel:triple_bricks/prismarine",
                "chisel:twist/prismarine",
                "chisel:weaver/prismarine",
                "chisel:zag/prismarine",
            ]
        );
    }

    #[test]
    fn vanilla_prismarine_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:prismarine"),
            Some("chisel:array/prismarine"),
            "upstream's VanillaChisel has no prismarine pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/prismarine"),
            Some("chisel:braid/prismarine")
        );
        assert_eq!(
            next_variant("chisel:zag/prismarine"),
            Some("minecraft:prismarine"),
            "the last prismarine style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:pink_concrete"),
            Some("chisel:array/pink_concrete")
        );
        assert_eq!(next_variant("minecraft:quartz"), None);
    }

    #[test]
    fn the_purple_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            PURPLE_CONCRETE_FAMILY,
            [
                "minecraft:purple_concrete",
                "chisel:array/purple_concrete",
                "chisel:braid/purple_concrete",
                "chisel:chaotic_bricks/purple_concrete",
                "chisel:chaotic_medium/purple_concrete",
                "chisel:chaotic_small/purple_concrete",
                "chisel:circular/purple_concrete",
                "chisel:cracked/purple_concrete",
                "chisel:cracked_bricks/purple_concrete",
                "chisel:cut/purple_concrete",
                "chisel:dent/purple_concrete",
                "chisel:encased_bricks/purple_concrete",
                "chisel:french/purple_concrete",
                "chisel:jellybean/purple_concrete",
                "chisel:large_tile/purple_concrete",
                "chisel:layer/purple_concrete",
                "chisel:mosaic/purple_concrete",
                "chisel:ornate/purple_concrete",
                "chisel:panel/purple_concrete",
                "chisel:pillar/purple_concrete",
                "chisel:prism/purple_concrete",
                "chisel:raw/purple_concrete",
                "chisel:road/purple_concrete",
                "chisel:slant/purple_concrete",
                "chisel:small_bricks/purple_concrete",
                "chisel:soft_bricks/purple_concrete",
                "chisel:solid_bricks/purple_concrete",
                "chisel:tiles_medium/purple_concrete",
                "chisel:tiles_small/purple_concrete",
                "chisel:triple_bricks/purple_concrete",
                "chisel:twist/purple_concrete",
                "chisel:weaver/purple_concrete",
                "chisel:zag/purple_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_purple_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:purple_concrete"),
            Some("chisel:array/purple_concrete"),
            "upstream's VanillaChisel has no concrete pair: EzReg's base block leads into the first style"
        );
        assert_eq!(
            next_variant("chisel:array/purple_concrete"),
            Some("chisel:braid/purple_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/purple_concrete"),
            Some("minecraft:purple_concrete"),
            "the last purple-concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // concrete is no family at all.
        assert_eq!(
            next_variant("minecraft:prismarine"),
            Some("chisel:array/prismarine")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_purpur_group_is_the_upstream_registration_order() {
        assert_eq!(
            PURPUR_FAMILY,
            [
                "minecraft:purpur_block",
                "minecraft:purpur_pillar",
                "chisel:array/purpur",
                "chisel:braid/purpur",
                "chisel:chaotic_bricks/purpur",
                "chisel:chaotic_medium/purpur",
                "chisel:chaotic_small/purpur",
                "chisel:circular/purpur",
                "chisel:cracked/purpur",
                "chisel:cracked_bricks/purpur",
                "chisel:cut/purpur",
                "chisel:dent/purpur",
                "chisel:encased_bricks/purpur",
                "chisel:french/purpur",
                "chisel:jellybean/purpur",
                "chisel:large_tile/purpur",
                "chisel:layer/purpur",
                "chisel:mosaic/purpur",
                "chisel:ornate/purpur",
                "chisel:panel/purpur",
                "chisel:pillar/purpur",
                "chisel:prism/purpur",
                "chisel:raw/purpur",
                "chisel:road/purpur",
                "chisel:slant/purpur",
                "chisel:small_bricks/purpur",
                "chisel:soft_bricks/purpur",
                "chisel:solid_bricks/purpur",
                "chisel:tiles_medium/purpur",
                "chisel:tiles_small/purpur",
                "chisel:triple_bricks/purpur",
                "chisel:twist/purpur",
                "chisel:weaver/purpur",
                "chisel:zag/purpur",
            ]
        );
    }

    #[test]
    fn vanilla_purpur_walks_its_pair_and_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:purpur_block"),
            Some("minecraft:purpur_pillar"),
            "VanillaChisel registers the pair purpur_block, purpur_pillar before the styles"
        );
        assert_eq!(
            next_variant("minecraft:purpur_pillar"),
            Some("chisel:array/purpur")
        );
        assert_eq!(
            next_variant("chisel:array/purpur"),
            Some("chisel:braid/purpur")
        );
        assert_eq!(
            next_variant("chisel:zag/purpur"),
            Some("minecraft:purpur_block"),
            "the last purpur style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:prismarine"),
            Some("chisel:array/prismarine")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_quartz_group_is_the_upstream_registration_order() {
        assert_eq!(
            QUARTZ_FAMILY,
            [
                "minecraft:quartz_block",
                "minecraft:chiseled_quartz_block",
                "minecraft:quartz_bricks",
                "minecraft:quartz_pillar",
                "minecraft:smooth_quartz",
                "chisel:array/quartz",
                "chisel:braid/quartz",
                "chisel:chaotic_bricks/quartz",
                "chisel:chaotic_medium/quartz",
                "chisel:chaotic_small/quartz",
                "chisel:circular/quartz",
                "chisel:cracked/quartz",
                "chisel:cracked_bricks/quartz",
                "chisel:cut/quartz",
                "chisel:dent/quartz",
                "chisel:encased_bricks/quartz",
                "chisel:french/quartz",
                "chisel:jellybean/quartz",
                "chisel:large_tile/quartz",
                "chisel:layer/quartz",
                "chisel:mosaic/quartz",
                "chisel:ornate/quartz",
                "chisel:panel/quartz",
                "chisel:pillar/quartz",
                "chisel:prism/quartz",
                "chisel:raw/quartz",
                "chisel:road/quartz",
                "chisel:slant/quartz",
                "chisel:small_bricks/quartz",
                "chisel:soft_bricks/quartz",
                "chisel:solid_bricks/quartz",
                "chisel:tiles_medium/quartz",
                "chisel:tiles_small/quartz",
                "chisel:triple_bricks/quartz",
                "chisel:twist/quartz",
                "chisel:weaver/quartz",
                "chisel:zag/quartz",
            ]
        );
    }

    #[test]
    fn vanilla_quartz_walks_its_five_forms_and_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block"),
            "VanillaChisel registers the five quartz forms before the styles"
        );
        assert_eq!(
            next_variant("minecraft:chiseled_quartz_block"),
            Some("minecraft:quartz_bricks")
        );
        assert_eq!(
            next_variant("minecraft:quartz_bricks"),
            Some("minecraft:quartz_pillar")
        );
        assert_eq!(
            next_variant("minecraft:quartz_pillar"),
            Some("minecraft:smooth_quartz")
        );
        assert_eq!(
            next_variant("minecraft:smooth_quartz"),
            Some("chisel:array/quartz")
        );
        assert_eq!(
            next_variant("chisel:array/quartz"),
            Some("chisel:braid/quartz")
        );
        assert_eq!(
            next_variant("chisel:zag/quartz"),
            Some("minecraft:quartz_block"),
            "the last quartz style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:purpur_block"),
            Some("minecraft:purpur_pillar")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_red_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            RED_CONCRETE_FAMILY,
            [
                "minecraft:red_concrete",
                "chisel:array/red_concrete",
                "chisel:braid/red_concrete",
                "chisel:chaotic_bricks/red_concrete",
                "chisel:chaotic_medium/red_concrete",
                "chisel:chaotic_small/red_concrete",
                "chisel:circular/red_concrete",
                "chisel:cracked/red_concrete",
                "chisel:cracked_bricks/red_concrete",
                "chisel:cut/red_concrete",
                "chisel:dent/red_concrete",
                "chisel:encased_bricks/red_concrete",
                "chisel:french/red_concrete",
                "chisel:jellybean/red_concrete",
                "chisel:large_tile/red_concrete",
                "chisel:layer/red_concrete",
                "chisel:mosaic/red_concrete",
                "chisel:ornate/red_concrete",
                "chisel:panel/red_concrete",
                "chisel:pillar/red_concrete",
                "chisel:prism/red_concrete",
                "chisel:raw/red_concrete",
                "chisel:road/red_concrete",
                "chisel:slant/red_concrete",
                "chisel:small_bricks/red_concrete",
                "chisel:soft_bricks/red_concrete",
                "chisel:solid_bricks/red_concrete",
                "chisel:tiles_medium/red_concrete",
                "chisel:tiles_small/red_concrete",
                "chisel:triple_bricks/red_concrete",
                "chisel:twist/red_concrete",
                "chisel:weaver/red_concrete",
                "chisel:zag/red_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_red_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:red_concrete"),
            Some("chisel:array/red_concrete"),
            "EzReg adds the vanilla base block before the styles"
        );
        assert_eq!(
            next_variant("chisel:array/red_concrete"),
            Some("chisel:braid/red_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/red_concrete"),
            Some("minecraft:red_concrete"),
            "the last red_concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_white_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            WHITE_CONCRETE_FAMILY,
            [
                "minecraft:white_concrete",
                "chisel:array/white_concrete",
                "chisel:braid/white_concrete",
                "chisel:chaotic_bricks/white_concrete",
                "chisel:chaotic_medium/white_concrete",
                "chisel:chaotic_small/white_concrete",
                "chisel:circular/white_concrete",
                "chisel:cracked/white_concrete",
                "chisel:cracked_bricks/white_concrete",
                "chisel:cut/white_concrete",
                "chisel:dent/white_concrete",
                "chisel:encased_bricks/white_concrete",
                "chisel:french/white_concrete",
                "chisel:jellybean/white_concrete",
                "chisel:large_tile/white_concrete",
                "chisel:layer/white_concrete",
                "chisel:mosaic/white_concrete",
                "chisel:ornate/white_concrete",
                "chisel:panel/white_concrete",
                "chisel:pillar/white_concrete",
                "chisel:prism/white_concrete",
                "chisel:raw/white_concrete",
                "chisel:road/white_concrete",
                "chisel:slant/white_concrete",
                "chisel:small_bricks/white_concrete",
                "chisel:soft_bricks/white_concrete",
                "chisel:solid_bricks/white_concrete",
                "chisel:tiles_medium/white_concrete",
                "chisel:tiles_small/white_concrete",
                "chisel:triple_bricks/white_concrete",
                "chisel:twist/white_concrete",
                "chisel:weaver/white_concrete",
                "chisel:zag/white_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_white_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:white_concrete"),
            Some("chisel:array/white_concrete"),
            "EzReg adds the vanilla base block before the styles"
        );
        assert_eq!(
            next_variant("chisel:array/white_concrete"),
            Some("chisel:braid/white_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/white_concrete"),
            Some("minecraft:white_concrete"),
            "the last white_concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_yellow_concrete_group_is_the_upstream_registration_order() {
        assert_eq!(
            YELLOW_CONCRETE_FAMILY,
            [
                "minecraft:yellow_concrete",
                "chisel:array/yellow_concrete",
                "chisel:braid/yellow_concrete",
                "chisel:chaotic_bricks/yellow_concrete",
                "chisel:chaotic_medium/yellow_concrete",
                "chisel:chaotic_small/yellow_concrete",
                "chisel:circular/yellow_concrete",
                "chisel:cracked/yellow_concrete",
                "chisel:cracked_bricks/yellow_concrete",
                "chisel:cut/yellow_concrete",
                "chisel:dent/yellow_concrete",
                "chisel:encased_bricks/yellow_concrete",
                "chisel:french/yellow_concrete",
                "chisel:jellybean/yellow_concrete",
                "chisel:large_tile/yellow_concrete",
                "chisel:layer/yellow_concrete",
                "chisel:mosaic/yellow_concrete",
                "chisel:ornate/yellow_concrete",
                "chisel:panel/yellow_concrete",
                "chisel:pillar/yellow_concrete",
                "chisel:prism/yellow_concrete",
                "chisel:raw/yellow_concrete",
                "chisel:road/yellow_concrete",
                "chisel:slant/yellow_concrete",
                "chisel:small_bricks/yellow_concrete",
                "chisel:soft_bricks/yellow_concrete",
                "chisel:solid_bricks/yellow_concrete",
                "chisel:tiles_medium/yellow_concrete",
                "chisel:tiles_small/yellow_concrete",
                "chisel:triple_bricks/yellow_concrete",
                "chisel:twist/yellow_concrete",
                "chisel:weaver/yellow_concrete",
                "chisel:zag/yellow_concrete",
            ]
        );
    }

    #[test]
    fn vanilla_yellow_concrete_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:yellow_concrete"),
            Some("chisel:array/yellow_concrete"),
            "EzReg adds the vanilla base block before the styles"
        );
        assert_eq!(
            next_variant("chisel:array/yellow_concrete"),
            Some("chisel:braid/yellow_concrete")
        );
        assert_eq!(
            next_variant("chisel:zag/yellow_concrete"),
            Some("minecraft:yellow_concrete"),
            "the last yellow_concrete style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_coal_block_group_is_the_upstream_registration_order() {
        assert_eq!(
            COAL_BLOCK_FAMILY,
            [
                "minecraft:coal_block",
                "chisel:array/coal_block",
                "chisel:braid/coal_block",
                "chisel:chaotic_bricks/coal_block",
                "chisel:chaotic_medium/coal_block",
                "chisel:chaotic_small/coal_block",
                "chisel:circular/coal_block",
                "chisel:cracked/coal_block",
                "chisel:cracked_bricks/coal_block",
                "chisel:cut/coal_block",
                "chisel:dent/coal_block",
                "chisel:encased_bricks/coal_block",
                "chisel:french/coal_block",
                "chisel:jellybean/coal_block",
                "chisel:large_bricks/coal_block",
                "chisel:large_tile/coal_block",
                "chisel:masonry/coal_block",
                "chisel:mosaic/coal_block",
                "chisel:ornate/coal_block",
                "chisel:panel/coal_block",
                "chisel:pillar/coal_block",
                "chisel:prism/coal_block",
                "chisel:raw/coal_block",
                "chisel:road/coal_block",
                "chisel:slant/coal_block",
                "chisel:small_bricks/coal_block",
                "chisel:soft_bricks/coal_block",
                "chisel:solid_bricks/coal_block",
                "chisel:tiles_medium/coal_block",
                "chisel:tiles_small/coal_block",
                "chisel:triple_bricks/coal_block",
                "chisel:twist/coal_block",
                "chisel:weaver/coal_block",
                "chisel:zag/coal_block",
            ]
        );
    }

    #[test]
    fn vanilla_coal_block_walks_its_styles_and_wraps() {
        assert_eq!(
            next_variant("minecraft:coal_block"),
            Some("chisel:array/coal_block"),
            "EzReg adds the vanilla base block before the styles"
        );
        assert_eq!(
            next_variant("chisel:array/coal_block"),
            Some("chisel:braid/coal_block")
        );
        assert_eq!(
            next_variant("chisel:zag/coal_block"),
            Some("minecraft:coal_block"),
            "the last coal_block style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_stone_group_is_the_upstream_registration_order() {
        assert_eq!(
            STONE_FAMILY,
            [
                "minecraft:stone",
                "minecraft:smooth_stone",
                "minecraft:stone_bricks",
                "minecraft:chiseled_stone_bricks",
                "minecraft:cracked_stone_bricks",
                "minecraft:mossy_stone_bricks",
                "chisel:array/stone",
                "chisel:braid/stone",
                "chisel:chaotic_bricks/stone",
                "chisel:chaotic_medium/stone",
                "chisel:chaotic_small/stone",
                "chisel:circular/stone",
                "chisel:cracked/stone",
                "chisel:cracked_bricks/stone",
                "chisel:cut/stone",
                "chisel:dent/stone",
                "chisel:encased_bricks/stone",
                "chisel:french/stone",
                "chisel:jellybean/stone",
                "chisel:large_tile/stone",
                "chisel:largeornate/stone",
                "chisel:layer/stone",
                "chisel:mosaic/stone",
                "chisel:ornate/stone",
                "chisel:panel/stone",
                "chisel:pillar/stone",
                "chisel:poison/stone",
                "chisel:prism/stone",
                "chisel:raw/stone",
                "chisel:road/stone",
                "chisel:slant/stone",
                "chisel:small_bricks/stone",
                "chisel:soft_bricks/stone",
                "chisel:solid_bricks/stone",
                "chisel:sunken/stone",
                "chisel:tiles_medium/stone",
                "chisel:tiles_small/stone",
                "chisel:triple_bricks/stone",
                "chisel:twist/stone",
                "chisel:weaver/stone",
                "chisel:zag/stone",
            ]
        );
    }

    #[test]
    fn vanilla_stone_walks_its_vanilla_members_and_styles() {
        assert_eq!(
            next_variant("minecraft:stone"),
            Some("minecraft:smooth_stone")
        );
        assert_eq!(
            next_variant("minecraft:smooth_stone"),
            Some("minecraft:stone_bricks")
        );
        assert_eq!(
            next_variant("minecraft:stone_bricks"),
            Some("minecraft:chiseled_stone_bricks")
        );
        assert_eq!(
            next_variant("minecraft:chiseled_stone_bricks"),
            Some("minecraft:cracked_stone_bricks")
        );
        assert_eq!(
            next_variant("minecraft:cracked_stone_bricks"),
            Some("minecraft:mossy_stone_bricks")
        );
        assert_eq!(
            next_variant("minecraft:mossy_stone_bricks"),
            Some("chisel:array/stone"),
            "the last vanilla member enters the styles"
        );
        assert_eq!(
            next_variant("chisel:array/stone"),
            Some("chisel:braid/stone")
        );
        assert_eq!(
            next_variant("chisel:zag/stone"),
            Some("minecraft:stone"),
            "the last stone style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and an uncarried
        // material is no family at all.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_sandstone_group_is_the_upstream_registration_order() {
        assert_eq!(
            SANDSTONE_FAMILY,
            [
                "minecraft:sandstone",
                "minecraft:chiseled_sandstone",
                "minecraft:cut_sandstone",
                "minecraft:smooth_sandstone",
                "chisel:array/sandstone",
                "chisel:bevel_creeper/sandstone",
                "chisel:braid/sandstone",
                "chisel:chaotic_bricks/sandstone",
                "chisel:chaotic_medium/sandstone",
                "chisel:chaotic_small/sandstone",
                "chisel:circular/sandstone",
                "chisel:cracked/sandstone",
                "chisel:cracked_bricks/sandstone",
                "chisel:cut/sandstone",
                "chisel:dent/sandstone",
                "chisel:encased_bricks/sandstone",
                "chisel:french/sandstone",
                "chisel:glyphs/sandstone",
                "chisel:jellybean/sandstone",
                "chisel:large_tile/sandstone",
                "chisel:layer/sandstone",
                "chisel:mosaic/sandstone",
                "chisel:ornate/sandstone",
                "chisel:panel/sandstone",
                "chisel:pillar/sandstone",
                "chisel:prism/sandstone",
                "chisel:raw/sandstone",
                "chisel:road/sandstone",
                "chisel:slant/sandstone",
                "chisel:small/sandstone",
                "chisel:small_bricks/sandstone",
                "chisel:soft_bricks/sandstone",
                "chisel:solid_bricks/sandstone",
                "chisel:tiles_medium/sandstone",
                "chisel:tiles_small/sandstone",
                "chisel:triple_bricks/sandstone",
                "chisel:twist/sandstone",
                "chisel:weaver/sandstone",
                "chisel:zag/sandstone",
            ]
        );
    }

    #[test]
    fn vanilla_sandstone_walks_its_vanilla_members_and_styles() {
        assert_eq!(
            next_variant("minecraft:sandstone"),
            Some("minecraft:chiseled_sandstone")
        );
        assert_eq!(
            next_variant("minecraft:chiseled_sandstone"),
            Some("minecraft:cut_sandstone")
        );
        assert_eq!(
            next_variant("minecraft:cut_sandstone"),
            Some("minecraft:smooth_sandstone")
        );
        assert_eq!(
            next_variant("minecraft:smooth_sandstone"),
            Some("chisel:array/sandstone"),
            "the last vanilla member enters the styles"
        );
        assert_eq!(
            next_variant("chisel:array/sandstone"),
            Some("chisel:bevel_creeper/sandstone")
        );
        assert_eq!(
            next_variant("chisel:bevel_creeper/sandstone"),
            Some("chisel:braid/sandstone")
        );
        assert_eq!(
            next_variant("chisel:zag/sandstone"),
            Some("minecraft:sandstone"),
            "the last sandstone style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, another sandstone-coloured
        // material is no family at all, and neither is a block outside every family.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(next_variant("minecraft:obsidian"), None);
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_red_sandstone_group_is_the_upstream_registration_order() {
        assert_eq!(
            RED_SANDSTONE_FAMILY,
            [
                "minecraft:red_sandstone",
                "minecraft:chiseled_red_sandstone",
                "minecraft:cut_red_sandstone",
                "minecraft:smooth_red_sandstone",
                "chisel:array/red_sandstone",
                "chisel:bevel_skeleton/red_sandstone",
                "chisel:braid/red_sandstone",
                "chisel:chaotic_bricks/red_sandstone",
                "chisel:chaotic_medium/red_sandstone",
                "chisel:chaotic_small/red_sandstone",
                "chisel:circular/red_sandstone",
                "chisel:cracked/red_sandstone",
                "chisel:cracked_bricks/red_sandstone",
                "chisel:cut/red_sandstone",
                "chisel:dent/red_sandstone",
                "chisel:encased_bricks/red_sandstone",
                "chisel:french/red_sandstone",
                "chisel:glyphs/red_sandstone",
                "chisel:jellybean/red_sandstone",
                "chisel:large_tile/red_sandstone",
                "chisel:layer/red_sandstone",
                "chisel:mosaic/red_sandstone",
                "chisel:ornate/red_sandstone",
                "chisel:panel/red_sandstone",
                "chisel:pillar/red_sandstone",
                "chisel:prism/red_sandstone",
                "chisel:raw/red_sandstone",
                "chisel:road/red_sandstone",
                "chisel:slant/red_sandstone",
                "chisel:small/red_sandstone",
                "chisel:small_bricks/red_sandstone",
                "chisel:soft_bricks/red_sandstone",
                "chisel:solid_bricks/red_sandstone",
                "chisel:tiles_medium/red_sandstone",
                "chisel:tiles_small/red_sandstone",
                "chisel:triple_bricks/red_sandstone",
                "chisel:twist/red_sandstone",
                "chisel:weaver/red_sandstone",
                "chisel:zag/red_sandstone",
            ]
        );
    }

    #[test]
    fn vanilla_red_sandstone_walks_its_vanilla_members_and_styles() {
        assert_eq!(
            next_variant("minecraft:red_sandstone"),
            Some("minecraft:chiseled_red_sandstone")
        );
        assert_eq!(
            next_variant("minecraft:chiseled_red_sandstone"),
            Some("minecraft:cut_red_sandstone")
        );
        assert_eq!(
            next_variant("minecraft:cut_red_sandstone"),
            Some("minecraft:smooth_red_sandstone")
        );
        assert_eq!(
            next_variant("minecraft:smooth_red_sandstone"),
            Some("chisel:array/red_sandstone"),
            "the last vanilla member enters the styles"
        );
        assert_eq!(
            next_variant("chisel:array/red_sandstone"),
            Some("chisel:bevel_skeleton/red_sandstone")
        );
        assert_eq!(
            next_variant("chisel:bevel_skeleton/red_sandstone"),
            Some("chisel:braid/red_sandstone")
        );
        assert_eq!(
            next_variant("chisel:zag/red_sandstone"),
            Some("minecraft:red_sandstone"),
            "the last red_sandstone style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, the neighbouring sandstone
        // material is its own family, and a block outside every family is none.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(
            next_variant("minecraft:sandstone"),
            Some("minecraft:chiseled_sandstone")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    #[test]
    fn the_deepslate_group_is_the_upstream_registration_order() {
        assert_eq!(
            DEEPSLATE_FAMILY,
            [
                "minecraft:deepslate",
                "minecraft:polished_deepslate",
                "minecraft:deepslate_bricks",
                "minecraft:cracked_deepslate_bricks",
                "minecraft:deepslate_tiles",
                "minecraft:cracked_deepslate_tiles",
                "minecraft:chiseled_deepslate",
                "chisel:array/deepslate",
                "chisel:braid/deepslate",
                "chisel:chaotic_bricks/deepslate",
                "chisel:chaotic_medium/deepslate",
                "chisel:chaotic_small/deepslate",
                "chisel:circular/deepslate",
                "chisel:cracked/deepslate",
                "chisel:cracked_bricks/deepslate",
                "chisel:cut/deepslate",
                "chisel:dent/deepslate",
                "chisel:encased_bricks/deepslate",
                "chisel:french/deepslate",
                "chisel:jellybean/deepslate",
                "chisel:large_tile/deepslate",
                "chisel:largeornate/deepslate",
                "chisel:layer/deepslate",
                "chisel:mosaic/deepslate",
                "chisel:ornate/deepslate",
                "chisel:panel/deepslate",
                "chisel:pillar/deepslate",
                "chisel:poison/deepslate",
                "chisel:prism/deepslate",
                "chisel:raw/deepslate",
                "chisel:road/deepslate",
                "chisel:slant/deepslate",
                "chisel:small_bricks/deepslate",
                "chisel:soft_bricks/deepslate",
                "chisel:solid_bricks/deepslate",
                "chisel:sunken/deepslate",
                "chisel:tiles_medium/deepslate",
                "chisel:tiles_small/deepslate",
                "chisel:triple_bricks/deepslate",
                "chisel:twist/deepslate",
                "chisel:weaver/deepslate",
                "chisel:zag/deepslate",
            ]
        );
    }

    #[test]
    fn vanilla_deepslate_walks_its_vanilla_members_and_styles() {
        assert_eq!(
            next_variant("minecraft:deepslate"),
            Some("minecraft:polished_deepslate")
        );
        assert_eq!(
            next_variant("minecraft:polished_deepslate"),
            Some("minecraft:deepslate_bricks")
        );
        assert_eq!(
            next_variant("minecraft:deepslate_bricks"),
            Some("minecraft:cracked_deepslate_bricks")
        );
        assert_eq!(
            next_variant("minecraft:cracked_deepslate_bricks"),
            Some("minecraft:deepslate_tiles")
        );
        assert_eq!(
            next_variant("minecraft:deepslate_tiles"),
            Some("minecraft:cracked_deepslate_tiles")
        );
        assert_eq!(
            next_variant("minecraft:cracked_deepslate_tiles"),
            Some("minecraft:chiseled_deepslate")
        );
        assert_eq!(
            next_variant("minecraft:chiseled_deepslate"),
            Some("chisel:array/deepslate"),
            "the last vanilla member enters the styles"
        );
        assert_eq!(
            next_variant("chisel:array/deepslate"),
            Some("chisel:braid/deepslate")
        );
        assert_eq!(
            next_variant("chisel:zag/deepslate"),
            Some("minecraft:deepslate"),
            "the last deepslate style wraps to the group's first vanilla member"
        );
        // Another carried family still walks its own members, and a block outside every
        // family is none.
        assert_eq!(
            next_variant("minecraft:quartz_block"),
            Some("minecraft:chiseled_quartz_block")
        );
        assert_eq!(next_variant("minecraft:netherrack"), None);
    }

    // ---- the jar's tool tags: the carried data files beside the code ----
    //
    // The five tag files are the jar's own lists, carried beside the families they name.
    // The game reads them (the mineable tags for speed, the needs_* tags for drops,
    // `c:glass_blocks` for other mods), so a test here pins what the package ships.

    /// The five carried tag files, by their path in the package.
    const TOOL_TAGS: [&str; 5] = [
        "data/minecraft/tags/block/mineable/axe.json",
        "data/minecraft/tags/block/mineable/shovel.json",
        "data/minecraft/tags/block/needs_stone_tool.json",
        "data/minecraft/tags/block/needs_iron_tool.json",
        "data/c/tags/block/glass_blocks.json",
    ];

    /// The members one carried tag file lists, as a sorted set.
    ///
    /// The generator writes the jar's own list as `{"replace": false, "values": [...]}`
    /// with one id per line (the port has no JSON crate), so the ids are the quoted lines
    /// under `values`. Sorted because a tag is a set: the jar writes `needs_*` style-major
    /// across materials while the families are material-major.
    fn tag_values(relative: &str) -> std::collections::BTreeSet<String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("the carried tag {relative} is missing: {error}"));
        assert!(
            text.contains("\"replace\": false"),
            "{relative} must add to the vanilla tag, never replace it"
        );
        let mut values = std::collections::BTreeSet::new();
        let mut in_values = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with("\"values\"") {
                in_values = true;
            } else if in_values {
                if line.starts_with(']') {
                    break;
                }
                let id = line.trim_end_matches(',').trim_matches('"');
                if id.contains(':') {
                    values.insert(id.to_string());
                }
            }
        }
        values
    }

    /// One family's chisel members (its vanilla members are not in any tag).
    fn styles(family: &[&str]) -> std::collections::BTreeSet<String> {
        family
            .iter()
            .filter(|id| id.starts_with("chisel:"))
            .map(|id| (*id).to_string())
            .collect()
    }

    #[test]
    fn the_shovel_tag_is_every_dirt_style() {
        let tag = tag_values("data/minecraft/tags/block/mineable/shovel.json");
        assert_eq!(tag, styles(&DIRT_FAMILY));
        assert_eq!(tag.len(), 12, "the jar lists twelve dirt styles");
    }

    #[test]
    fn the_axe_tag_is_every_planks_style_but_the_one_acacia_in_the_pickaxe_tag() {
        let mut expected = styles(&ACACIA_PLANKS_FAMILY);
        for family in [
            &BIRCH_PLANKS_FAMILY,
            &CRIMSON_PLANKS_FAMILY,
            &DARK_OAK_PLANKS_FAMILY,
            &JUNGLE_PLANKS_FAMILY,
            &OAK_PLANKS_FAMILY,
            &SPRUCE_PLANKS_FAMILY,
        ] {
            expected.extend(styles(family));
        }
        // `braid/acacia_planks` is the one acacia style the jar puts in `mineable/pickaxe`.
        assert!(expected.remove("chisel:braid/acacia_planks"));
        let tag = tag_values("data/minecraft/tags/block/mineable/axe.json");
        assert_eq!(tag.len(), 97, "the jar lists 97 axe entries");
        assert_eq!(tag, expected);
    }

    #[test]
    fn the_needs_stone_tag_is_every_iron_and_lapis_style() {
        let mut expected = styles(&IRON_BLOCK_FAMILY);
        expected.extend(styles(&LAPIS_BLOCK_FAMILY));
        let tag = tag_values("data/minecraft/tags/block/needs_stone_tool.json");
        assert_eq!(tag.len(), 24, "the jar lists 24 needs_stone_tool entries");
        assert_eq!(tag, expected);
    }

    #[test]
    fn the_needs_iron_tag_is_every_diamond_emerald_and_gold_style() {
        let mut expected = styles(&DIAMOND_BLOCK_FAMILY);
        expected.extend(styles(&EMERALD_BLOCK_FAMILY));
        expected.extend(styles(&GOLD_BLOCK_FAMILY));
        let tag = tag_values("data/minecraft/tags/block/needs_iron_tool.json");
        assert_eq!(tag.len(), 40, "the jar lists 40 needs_iron_tool entries");
        assert_eq!(tag, expected);
    }

    #[test]
    fn the_glass_tag_is_every_glass_style_but_the_dungeon_one() {
        let mut expected = styles(&GLASS_FAMILY);
        // The jar's convention tag omits this one style.
        assert!(expected.remove("chisel:dungeon/glass"));
        let tag = tag_values("data/c/tags/block/glass_blocks.json");
        assert_eq!(tag.len(), 18, "the jar lists 18 glass entries");
        assert_eq!(tag, expected);
    }

    #[test]
    fn every_tag_entry_names_a_carried_block() {
        let carried: std::collections::BTreeSet<&str> = FAMILIES
            .iter()
            .flat_map(|family| family.iter().copied())
            .collect();
        for relative in TOOL_TAGS {
            for id in tag_values(relative) {
                assert!(
                    carried.contains(id.as_str()),
                    "{relative}: {id} is not a carried block"
                );
            }
        }
    }

    /// One carried lang file, as key -> text.
    ///
    /// The generator writes `json.dumps(..., indent=2, sort_keys=True)`: one
    /// `"key": "value",` per line, so a line parse is enough and the mod needs
    /// no JSON crate. Only lines that start with a quoted key are read.
    fn lang_values(relative: &str) -> std::collections::BTreeMap<String, String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("the carried lang {relative} is missing: {error}"));
        let mut values = std::collections::BTreeMap::new();
        for line in text.lines().map(str::trim) {
            let Some(rest) = line.strip_prefix('"') else {
                continue;
            };
            let Some((key, value)) = rest.split_once("\": \"") else {
                continue;
            };
            let value = value.strip_suffix(',').unwrap_or(value);
            let value = value.strip_suffix('"').unwrap_or(value);
            values.insert(key.to_string(), value.to_string());
        }
        values
    }

    /// The jar's `es_mx` translation covers exactly the keys the English file
    /// does - every carried style under every spelling the game may ask for,
    /// plus the chisel's three general keys. A key the English file has and the
    /// Spanish one lacks would fall back to English in game; an extra key would
    /// name something this port does not carry.
    #[test]
    fn the_spanish_lang_declares_every_key_the_english_one_does() {
        let english = lang_values("assets/chisel/lang/en_us.json");
        let spanish = lang_values("assets/chisel/lang/es_mx.json");
        assert_eq!(spanish.len(), english.len());
        let missing: Vec<&String> = english
            .keys()
            .filter(|key| !spanish.contains_key(*key))
            .collect();
        assert!(missing.is_empty(), "es_mx lacks {missing:?}");
        let extra: Vec<&String> = spanish
            .keys()
            .filter(|key| !english.contains_key(*key))
            .collect();
        assert!(
            extra.is_empty(),
            "es_mx declares keys en_us does not: {extra:?}"
        );
    }

    /// The Spanish file is a real translation of the carried names, not a copy
    /// of the English one: the jar's own `es_mx` text is pinned for one block.
    #[test]
    fn the_spanish_lang_translates_a_carried_block_name() {
        let english = lang_values("assets/chisel/lang/en_us.json");
        let spanish = lang_values("assets/chisel/lang/es_mx.json");
        for key in ["block.chisel.array/andesite", "item.chisel.array/andesite"] {
            assert_eq!(
                spanish.get(key).map(String::as_str),
                Some("Formación Andesita"),
                "{key}"
            );
            assert_eq!(
                english.get(key).map(String::as_str),
                Some("Array Andesite"),
                "{key}"
            );
        }
        assert_eq!(
            spanish.get("itemGroup.chisel.chisel").map(String::as_str),
            Some("Cincel")
        );
    }

    /// One event of a carried `sounds.json`, as the sound ids it names in file order.
    ///
    /// The file is carried from the jar verbatim (`json.dumps`-style, one event per
    /// `"<event>": {` block, its `"sounds": [` entries one quoted id per line), so a
    /// line parse is enough and the mod needs no JSON crate.
    fn sound_event_names(relative: &str, event: &str) -> Vec<String> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("the carried sounds {relative} is missing: {error}"));
        let mut names = Vec::new();
        let mut current = String::new();
        let mut in_sounds = false;
        for line in text.lines().map(str::trim) {
            if let Some(key) = line.strip_suffix(": {") {
                current = key.trim_matches('"').to_string();
                in_sounds = false;
            } else if line == "\"sounds\": [" {
                in_sounds = true;
            } else if in_sounds && line.starts_with(']') {
                in_sounds = false;
            } else if in_sounds && current == event {
                names.push(line.trim_end_matches(',').trim_matches('"').to_string());
            } else if line == "}" {
                current.clear();
            }
        }
        names
    }

    /// The jar's one sound event is carried with the file it names: a conversion plays
    /// `chisel:chisel_sound`, and a client plays nothing for an event its resources do
    /// not define, so the package must declare it (and ship the `.ogg`).
    #[test]
    fn the_carried_sounds_json_declares_the_chisel_sound() {
        assert_eq!(
            sound_event_names("assets/chisel/sounds.json", "chisel_sound"),
            ["chisel:chisel_sound"]
        );
        let ogg = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/chisel/sounds/chisel_sound.ogg");
        let bytes = std::fs::read(&ogg)
            .unwrap_or_else(|error| panic!("the carried sound file is missing: {error}"));
        assert!(!bytes.is_empty(), "the carried sound file is empty");
        let english = lang_values("assets/chisel/lang/en_us.json");
        assert!(
            english.contains_key("subtitles.chisel.chisel_sound"),
            "the sound's subtitle key is carried"
        );
    }

    /// The readback summarises the lists it read: the tab's count and head/second/tail,
    /// the built catalog's count and head, and the Search list's chisel membership.
    #[test]
    fn the_catalog_readback_summarises_the_tab_and_the_search_list() {
        let tab = vec![
            "chisel:chisel".to_owned(),
            "chisel:array/andesite".to_owned(),
            "chisel:zag/deepslate".to_owned(),
        ];
        let built = tab.clone();
        let showing_chisel = vec!["chisel:chisel".to_owned(), "minecraft:search".to_owned()];
        let showing_control = vec![
            "minecraft:building_blocks".to_owned(),
            "minecraft:search".to_owned(),
        ];
        let search = vec![
            "minecraft:flint".to_owned(),
            "chisel:chisel".to_owned(),
            "chisel:array/andesite".to_owned(),
        ];
        let read = readback(&CatalogInputs {
            tabs: 57,
            tab: Some(&tab),
            built: Some(&built),
            showing_chisel: &showing_chisel,
            showing_control: &showing_control,
            search: &search,
        });
        assert_eq!(read.tabs, 57);
        assert_eq!(read.tab_items, Some(3));
        assert_eq!(read.first, "chisel:chisel");
        assert_eq!(read.second, "chisel:array/andesite");
        assert_eq!(read.last, "chisel:zag/deepslate");
        assert_eq!(read.built_items, Some(3));
        assert_eq!(read.built_first, "chisel:chisel");
        assert_eq!(read.showing_chisel, ["chisel:chisel", "minecraft:search"]);
        assert_eq!(
            read.showing_control,
            ["minecraft:building_blocks", "minecraft:search"]
        );
        assert_eq!(read.search, 3);
        assert_eq!(read.search_chisel, 1);
        assert_eq!(read.search_andesite, 1);
    }

    /// An absent catalog is printed as absent, never as a zero-item tab: the harness must
    /// be able to tell "the tab is missing" from "the tab is empty".
    #[test]
    fn an_absent_catalog_reads_absent() {
        let read = readback(&CatalogInputs::default());
        assert_eq!(read.tab_items, None);
        assert_eq!(read.built_items, None);
        assert_eq!(
            read.lines(),
            [
                "chisel:creative tabs 0",
                "chisel:creative tab absent",
                "chisel:creative built absent",
                "chisel:creative showing chisel:chisel -",
                "chisel:creative showing minecraft:flint -",
                "chisel:creative search 0 chisel 0 andesite 0",
            ]
        );
    }

    /// The readback command is `/chisel creativetabs`, and nothing else.
    #[test]
    fn the_catalog_command_is_recognised() {
        assert!(catalog_request("chisel creativetabs"));
        assert!(catalog_request("  chisel   creativetabs  "));
        assert!(catalog_request("chisel creativetabs now"));
        assert!(!catalog_request("chisel"));
        assert!(!catalog_request("chisel creativetab"));
        assert!(!catalog_request("other creativetabs"));
        assert!(!catalog_request(""));
    }

    /// Every carried item model's `chisel:` parent is a carried block model: the weighted
    /// styles' item models parent their unnumbered base model, which no blockstate names,
    /// and `cargo horizon-mod` refuses a dangling parent.
    #[test]
    fn every_carried_item_model_parent_is_carried() {
        let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/chisel/models");
        let mut pending = vec![models.join("item")];
        let mut checked = 0;
        while let Some(directory) = pending.pop() {
            for entry in std::fs::read_dir(&directory)
                .unwrap_or_else(|error| panic!("cannot read {}: {error}", directory.display()))
            {
                let path = entry.expect("a readable directory entry").path();
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                if path.extension().and_then(std::ffi::OsStr::to_str) != Some("json") {
                    continue;
                }
                let text = std::fs::read_to_string(&path)
                    .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
                let Some(parent) = parent_model(&text) else {
                    continue;
                };
                let Some(path_in_mod) = parent.strip_prefix("chisel:") else {
                    continue;
                };
                let carried = models.join(path_in_mod).with_extension("json");
                assert!(
                    carried.is_file(),
                    "{} parents {parent}, which is not carried",
                    path.display()
                );
                checked += 1;
            }
        }
        assert!(checked > 0, "no item model was checked");
    }

    /// The `parent` of a model document, without a JSON crate: the carried models are the
    /// jar's pretty-printed bytes, so the `"parent": "…"` line is what to read.
    fn parent_model(text: &str) -> Option<String> {
        text.lines().find_map(|line| {
            line.trim()
                .strip_prefix("\"parent\"")
                .and_then(|rest| rest.split('"').nth(1))
                .map(str::to_owned)
        })
    }
}
