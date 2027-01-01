// The botany pot's pure engine: which crop a seed grows, how much soil and a
// harvest tool shorten the growth, when the pot is ready, what bone meal adds
// and how many times a harvest rolls.
//
// Game-free: the build script's block-entity tick, the interaction hook and
// the command are thin adapters over these functions, and the same file is the
// standalone library's `cargo test` target.
//
// Read from Botany Pots 21.1.44 (`BotanyPotBlockEntity.tickPot`,
// `Helpers.getRequiredGrowthTicks` / `determineRollCount`, `BasicCrop`,
// `BasicSoil`, `BasicFertilizer`). See `../FINDINGS.md`.

/// The suffix every botany pot block id ends with (`botanypots:terracotta_botany_pot`).
const POT_SUFFIX: &str = "_botany_pot";

/// The suffix a hopper pot's id ends with (`botanypots:terracotta_hopper_botany_pot`).
const HOPPER_POT_SUFFIX: &str = "_hopper_botany_pot";

/// The suffix a waxed pot's id ends with (`botanypots:terracotta_waxed_botany_pot`).
const WAXED_POT_SUFFIX: &str = "_waxed_botany_pot";

/// A basic pot's slots: soil then seed (`AbstractBotanyPotBlockEntity`).
pub const BASIC_SLOT_COUNT: usize = 2;

/// A hopper pot's slots: soil, seed, tool, and twelve storage slots.
pub const SLOT_COUNT: usize = 15;

/// The soil slot, in both pots.
pub const SOIL_SLOT: usize = 0;
/// The seed slot, in both pots.
pub const SEED_SLOT: usize = 1;
/// The harvest-tool slot: a hopper pot only.
pub const TOOL_SLOT: usize = 2;
/// The first storage slot: a hopper pot's twelve output slots.
pub const STORAGE_FIRST: usize = 3;

/// The twelve storage slots a hopper pot auto-harvests into and exports from
/// (`STORAGE_SLOTS = IntStream.range(3, SLOT_COUNT)`).
#[must_use]
pub fn storage_slots() -> std::ops::Range<usize> {
    STORAGE_FIRST..SLOT_COUNT
}

/// A crop's `grow_time` when its data file does not set one (`BasicCrop.Properties.growTime`).
pub const DEFAULT_GROW_TIME: u32 = 1200;

/// The soil tag `BasicCrop` uses when a crop names none.
pub const DEFAULT_SOIL_TAG: &str = "botanypots:soil/dirt";

/// `minecraft:farmland`'s growth modifier in the jar's own soil data.
pub const FARMLAND_GROWTH_MODIFIER: f32 = 0.10;

/// `Gameplay.efficiency_growth_modifier`: growth added per efficiency level.
pub const EFFICIENCY_GROWTH_MODIFIER: f32 = 0.05;

/// `bone_meal.json`'s ranged growth (`min`..=`max`).
pub const BONE_MEAL_MIN: u32 = 400;
pub const BONE_MEAL_MAX: u32 = 600;
/// `BasicFertilizer`'s default cooldown, in ticks.
pub const BONE_MEAL_COOLDOWN: u32 = 20;
/// Bone meal never grows a pot past `required - 20`.
pub const BONE_MEAL_MARGIN: u32 = 20;

/// A crop's soil ingredient (`BasicCrop.soil`): one item tag, or the
/// `bookshelf:either` of several (`sugar_cane.json` grows on sand **or** dirt).
///
/// The jar states its ingredients as block tags (`bookshelf:block_tag`); the pot
/// holds an item, so the port tests the item tag of the same name. For every tag
/// carried here the 26.3 item tag has exactly the block tag's members.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Soil {
    /// One item tag (`{"tag": "botanypots:soil/dirt"}`).
    Tag(&'static str),
    /// `bookshelf:either`: the soil matches when any ingredient does.
    AnyOf(&'static [Soil]),
}

impl Soil {
    /// Whether a soil in `in_tag` matches this ingredient: the tag itself for
    /// [`Soil::Tag`], any of them for [`Soil::AnyOf`] (`in_tag` answers the
    /// game's merged membership for one tag name).
    #[must_use]
    pub fn accepts(&self, in_tag: &dyn Fn(&str) -> bool) -> bool {
        match *self {
            Self::Tag(tag) => in_tag(tag),
            Self::AnyOf(ingredients) => ingredients.iter().any(|part| part.accepts(in_tag)),
        }
    }
}

/// A crop and what a pot does with its seed (`BlockDerivedCrop` + `BasicCrop`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crop {
    /// The items planted in the seed slot (`BlockDerivedCrop.input`): one, or a
    /// list of alternatives (the torchflower's seeds or the flower itself).
    /// [`crop_for_seed`] accepts any of them and the pot keeps whichever was
    /// planted.
    pub seeds: &'static [&'static str],
    /// The block whose loot table a harvest rolls.
    pub block: &'static str,
    /// The item a mature break of `block` drops (`BlockStateDrops`' state-gated
    /// pool). The SDK's `roll_loot` cannot pass a block state, so the port names
    /// the produce here instead (see `notes.md`, "Gaps").
    pub produce: &'static str,
    /// The `drops` override the crop's data file names (`BasicCrop.drops`'s
    /// `botanypots:loot_table` table id), if any: it replaces the planted
    /// block's own table, so [`produce`](Self::produce) is not topped up.
    pub drops: Option<&'static str>,
    /// The `age` whose state is harvested.
    pub mature_age: u32,
    /// Ticks the crop needs at a growth modifier of 1 (`BasicCrop.growTime`).
    pub grow_time: u32,
    /// The soil ingredient the pot's soil must match (`BasicCrop.soil`).
    pub soil: Soil,
    /// `BasicCrop.baseYield`.
    pub base_yield: f32,
    /// `BasicCrop.yieldScale`.
    pub yield_scale: f32,
}

/// The vanilla crops the jar's own `data/botanypots/recipe/minecraft/crop/`
/// files define, with each one's seed and harvest state.
pub const CROPS: [Crop; 73] = [
    Crop {
        seeds: &["minecraft:wheat_seeds"],
        block: "minecraft:wheat",
        produce: "minecraft:wheat",
        mature_age: 7,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:carrot"],
        block: "minecraft:carrots",
        produce: "minecraft:carrot",
        mature_age: 7,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:potato"],
        block: "minecraft:potatoes",
        produce: "minecraft:potato",
        mature_age: 7,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:beetroot_seeds"],
        block: "minecraft:beetroots",
        produce: "minecraft:beetroot",
        mature_age: 3,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // nether_wart.json: the soul-sand tag (soul sand and soul soil are carried
    // in it), no grow_time override, so BasicCrop's 1200-tick default.
    Crop {
        seeds: &["minecraft:nether_wart"],
        block: "minecraft:nether_wart",
        produce: "minecraft:nether_wart",
        mature_age: 3,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/soul_sand"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // cactus.json: block minecraft:cactus, soil #botanypots:soil/sand (the
    // carried tag is #minecraft:sand), no input (the seed derives from the
    // block) and no grow_time override. 26.3's cactus has a single state (its
    // blockstate has no age property), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:cactus"],
        block: "minecraft:cactus",
        produce: "minecraft:cactus",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/sand"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // sugar_cane.json: block minecraft:sugar_cane, soil a bookshelf:either of
    // #minecraft:sand and #minecraft:dirt, no input (the seed derives from the
    // block) and no grow_time override. 26.3's sugar cane has a single state
    // (its blockstate has no age property), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:sugar_cane"],
        block: "minecraft:sugar_cane",
        produce: "minecraft:sugar_cane",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[Soil::Tag("minecraft:sand"), Soil::Tag("minecraft:dirt")]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // brown_mushroom.json: block minecraft:brown_mushroom, soil a
    // bookshelf:either of #minecraft:mushroom_grow_block and
    // #botanypots:soil/mushroom (netherrack), no input (the seed derives from
    // the block) and no grow_time override. 26.3's brown mushroom has a single
    // state (its blockstate has no age property), so the harvest state is the
    // block. The vanilla tag is declared in this package's data with the four
    // members 26.3 keeps under its renamed #minecraft:overrides_mushroom_light_requirement.
    Crop {
        seeds: &["minecraft:brown_mushroom"],
        block: "minecraft:brown_mushroom",
        produce: "minecraft:brown_mushroom",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:mushroom_grow_block"),
            Soil::Tag("botanypots:soil/mushroom"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // red_mushroom.json: the same shape for minecraft:red_mushroom.
    Crop {
        seeds: &["minecraft:red_mushroom"],
        block: "minecraft:red_mushroom",
        produce: "minecraft:red_mushroom",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:mushroom_grow_block"),
            Soil::Tag("botanypots:soil/mushroom"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // sweet_berry_bush.json: block minecraft:sweet_berry_bush, no soil (the
    // default #botanypots:soil/dirt), no input (the seed derives from the block
    // item minecraft:sweet_berries) and no grow_time override. 26.3's bush ages
    // 0..=3 (its blockstate), so the harvest state is age 3.
    Crop {
        seeds: &["minecraft:sweet_berries"],
        block: "minecraft:sweet_berry_bush",
        produce: "minecraft:sweet_berries",
        mature_age: 3,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // cocoa.json: block minecraft:cocoa, soil a bookshelf:either of
    // #minecraft:jungle_logs and #botanypots:soil/jungle_log (itself
    // #minecraft:jungle_logs in the carried data), no input (the seed derives
    // from the block item minecraft:cocoa_beans) and no grow_time override.
    // 26.3's cocoa ages 0..=2 (its blockstate), so the harvest state is age 2.
    Crop {
        seeds: &["minecraft:cocoa_beans"],
        block: "minecraft:cocoa",
        produce: "minecraft:cocoa_beans",
        mature_age: 2,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:jungle_logs"),
            Soil::Tag("botanypots:soil/jungle_log"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // kelp.json: block minecraft:kelp, soil #botanypots:soil/water (the
    // carried tag holds the water-bucket family, minecraft:water_bucket
    // first), no input (the seed derives from the block item
    // minecraft:kelp) and no grow_time override. 26.3's kelp head ages
    // 0..=25 (the pin's plant_head_bonemeal caps it at (age + 1).min(25)),
    // so the harvest state is age 25.
    Crop {
        seeds: &["minecraft:kelp"],
        block: "minecraft:kelp",
        produce: "minecraft:kelp",
        mature_age: 25,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // lily_pad.json: block minecraft:lily_pad, soil #botanypots:soil/water (the
    // same carried water-bucket tag kelp uses), no input (the seed derives
    // from the block item minecraft:lily_pad) and no grow_time override.
    // 26.3's lily pad has a single state (its blockstate is the "" variant,
    // no age property), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:lily_pad"],
        block: "minecraft:lily_pad",
        produce: "minecraft:lily_pad",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // dandelion.json: block minecraft:dandelion, no soil (the default
    // #botanypots:soil/dirt tag), no input (the seed derives from the block
    // item minecraft:dandelion) and no grow_time override. 26.3's dandelion
    // has a single state (its blockstate is the "" variant, no age property),
    // so the harvest state is the block.
    Crop {
        seeds: &["minecraft:dandelion"],
        block: "minecraft:dandelion",
        produce: "minecraft:dandelion",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // pumpkin.json: block minecraft:pumpkin_stem, display the pumpkin and an
    // explicit drops table (minecraft:blocks/pumpkin) instead of the stem's
    // own; no soil (the default #botanypots:soil/dirt), no input (the seed is
    // the stem block's item, minecraft:pumpkin_seeds) and no grow_time
    // override. 26.3's pumpkin stem ages 0..=7 (its blockstate), so the
    // harvest state is age 7. The stem's table drops only pumpkin seeds, so
    // the override is the only source of a pumpkin.
    Crop {
        seeds: &["minecraft:pumpkin_seeds"],
        block: "minecraft:pumpkin_stem",
        produce: "minecraft:pumpkin_seeds",
        mature_age: 7,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("minecraft:blocks/pumpkin"),
    },
    // torchflower.json: block minecraft:torchflower, input a LIST of two
    // alternatives (minecraft:torchflower_seeds or minecraft:torchflower
    // itself), no soil (the default #botanypots:soil/dirt) and no grow_time
    // override. 26.3's torchflower has a single state (its blockstate is the
    // "" variant, no age property), so the harvest state is the block, and its
    // loot table drops one minecraft:torchflower.
    Crop {
        seeds: &["minecraft:torchflower_seeds", "minecraft:torchflower"],
        block: "minecraft:torchflower",
        produce: "minecraft:torchflower",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // sculk.json: block minecraft:sculk, soil #botanypots:soil/sculk (the
    // carried tag holds minecraft:sculk and minecraft:sculk_catalyst),
    // grow_time 2400 (the first crop with a non-default grow time) and a drops
    // LIST with one botanypots:loot_table entry naming the jar's own
    // botanypots:botanypots/minecraft/crop/sculk_bloom table, carried with the
    // package. 26.3's sculk has a single state (its blockstate has no age
    // property), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:sculk"],
        block: "minecraft:sculk",
        produce: "minecraft:sculk",
        mature_age: 0,
        grow_time: 2400,
        soil: Soil::Tag("botanypots:soil/sculk"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/sculk_bloom"),
    },
    // The coral family: ten files, a block and a fan per colour, all on
    // #botanypots:soil/water (the carried tag holds the water-bucket family),
    // with no input (the seed derives from the block item), no grow_time
    // override (1200) and a drops LIST naming the colour's carried table
    // (botanypots:botanypots/minecraft/crop/<colour>_coral; a fan's file names
    // its block's table). 26.3's coral blocks and fans have a single state, so
    // the harvest state is the block.
    Crop {
        seeds: &["minecraft:fire_coral"],
        block: "minecraft:fire_coral",
        produce: "minecraft:fire_coral",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/fire_coral"),
    },
    Crop {
        seeds: &["minecraft:fire_coral_fan"],
        block: "minecraft:fire_coral_fan",
        produce: "minecraft:fire_coral_fan",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/fire_coral"),
    },
    Crop {
        seeds: &["minecraft:tube_coral"],
        block: "minecraft:tube_coral",
        produce: "minecraft:tube_coral",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/tube_coral"),
    },
    Crop {
        seeds: &["minecraft:tube_coral_fan"],
        block: "minecraft:tube_coral_fan",
        produce: "minecraft:tube_coral_fan",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/tube_coral"),
    },
    Crop {
        seeds: &["minecraft:brain_coral"],
        block: "minecraft:brain_coral",
        produce: "minecraft:brain_coral",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/brain_coral"),
    },
    Crop {
        seeds: &["minecraft:brain_coral_fan"],
        block: "minecraft:brain_coral_fan",
        produce: "minecraft:brain_coral_fan",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/brain_coral"),
    },
    Crop {
        seeds: &["minecraft:bubble_coral"],
        block: "minecraft:bubble_coral",
        produce: "minecraft:bubble_coral",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/bubble_coral"),
    },
    Crop {
        seeds: &["minecraft:bubble_coral_fan"],
        block: "minecraft:bubble_coral_fan",
        produce: "minecraft:bubble_coral_fan",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/bubble_coral"),
    },
    Crop {
        seeds: &["minecraft:horn_coral"],
        block: "minecraft:horn_coral",
        produce: "minecraft:horn_coral",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/horn_coral"),
    },
    Crop {
        seeds: &["minecraft:horn_coral_fan"],
        block: "minecraft:horn_coral_fan",
        produce: "minecraft:horn_coral_fan",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/horn_coral"),
    },
    // sculk_{catalyst,sensor,shrieker}.json: each names its own block, the
    // carried #botanypots:soil/sculk tag, grow_time 6000 (six times
    // BasicCrop's 1200 default) and the carried sculk_bloom table as its
    // drops. 26.3 has no age property on them (catalyst: bloom; sensor:
    // phase; shrieker: can_summon), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:sculk_catalyst"],
        block: "minecraft:sculk_catalyst",
        produce: "minecraft:sculk_catalyst",
        mature_age: 0,
        grow_time: 6000,
        soil: Soil::Tag("botanypots:soil/sculk"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/sculk_bloom"),
    },
    Crop {
        seeds: &["minecraft:sculk_sensor"],
        block: "minecraft:sculk_sensor",
        produce: "minecraft:sculk_sensor",
        mature_age: 0,
        grow_time: 6000,
        soil: Soil::Tag("botanypots:soil/sculk"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/sculk_bloom"),
    },
    Crop {
        seeds: &["minecraft:sculk_shrieker"],
        block: "minecraft:sculk_shrieker",
        produce: "minecraft:sculk_shrieker",
        mature_age: 0,
        grow_time: 6000,
        soil: Soil::Tag("botanypots:soil/sculk"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/sculk_bloom"),
    },
    // sculk_vein.json: block minecraft:sculk_vein, the sculk tag, no grow_time
    // (the 1200 default) and its own carried table (one minecraft:sculk_vein).
    Crop {
        seeds: &["minecraft:sculk_vein"],
        block: "minecraft:sculk_vein",
        produce: "minecraft:sculk_vein",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/sculk"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/sculk_vein"),
    },
    // crimson_fungus.json: block minecraft:crimson_fungus, soil a
    // bookshelf:either of #minecraft:nylium and #botanypots:soil/nether, no
    // input (the seed derives from the block item) and no grow_time override.
    // 26.3's crimson fungus has a single state (its blockstate has no age
    // property), so the harvest state is the block. The vanilla tag is declared
    // in this package's data: 26.3 ships only the BLOCK tag #minecraft:nylium
    // (crimson_nylium, warped_nylium), so the item tag of the same name carries
    // the same two members.
    Crop {
        seeds: &["minecraft:crimson_fungus"],
        block: "minecraft:crimson_fungus",
        produce: "minecraft:crimson_fungus",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:nylium"),
            Soil::Tag("botanypots:soil/nether"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/crimson_fungus"),
    },
    // warped_fungus.json: the same shape for minecraft:warped_fungus, with its
    // own carried table.
    Crop {
        seeds: &["minecraft:warped_fungus"],
        block: "minecraft:warped_fungus",
        produce: "minecraft:warped_fungus",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:nylium"),
            Soil::Tag("botanypots:soil/nether"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/warped_fungus"),
    },
    // melon.json: block minecraft:melon_stem, display the melon and an
    // explicit drops table (minecraft:blocks/melon) instead of the stem's
    // own; no soil (the default #botanypots:soil/dirt), no input (the seed is
    // the stem block's item, minecraft:melon_seeds) and no grow_time
    // override. 26.3's melon stem ages 0..=7 (its blockstate), so the
    // harvest state is age 7. The stem's table drops only melon seeds, so
    // the override is the only source of a melon slice (the vanilla table is
    // a rolls=1 alternatives pool: silk touch gives the melon block, else
    // 3..7 melon slices).
    Crop {
        seeds: &["minecraft:melon_seeds"],
        block: "minecraft:melon_stem",
        produce: "minecraft:melon_seeds",
        mature_age: 7,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("minecraft:blocks/melon"),
    },
    // The eleven dirt flowers: the jar's bare
    // {"block":"minecraft:<flower>"} files. No soil (the default
    // #botanypots:soil/dirt tag), no input (the seed derives from the block
    // item) and no grow_time/yield override. 26.3's flowers each have a
    // single state (no age property), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:allium"],
        block: "minecraft:allium",
        produce: "minecraft:allium",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:azure_bluet"],
        block: "minecraft:azure_bluet",
        produce: "minecraft:azure_bluet",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:blue_orchid"],
        block: "minecraft:blue_orchid",
        produce: "minecraft:blue_orchid",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:cornflower"],
        block: "minecraft:cornflower",
        produce: "minecraft:cornflower",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:lily_of_the_valley"],
        block: "minecraft:lily_of_the_valley",
        produce: "minecraft:lily_of_the_valley",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:orange_tulip"],
        block: "minecraft:orange_tulip",
        produce: "minecraft:orange_tulip",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:oxeye_daisy"],
        block: "minecraft:oxeye_daisy",
        produce: "minecraft:oxeye_daisy",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:pink_tulip"],
        block: "minecraft:pink_tulip",
        produce: "minecraft:pink_tulip",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:poppy"],
        block: "minecraft:poppy",
        produce: "minecraft:poppy",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:red_tulip"],
        block: "minecraft:red_tulip",
        produce: "minecraft:red_tulip",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:white_tulip"],
        block: "minecraft:white_tulip",
        produce: "minecraft:white_tulip",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // wither_rose.json: block minecraft:wither_rose, soil a bookshelf:either
    // of #botanypots:soil/dirt and #botanypots:soil/soul_sand, no input (the
    // seed derives from the block item) and no grow_time override. 26.3's
    // wither rose has a single state, so the harvest state is the block.
    Crop {
        seeds: &["minecraft:wither_rose"],
        block: "minecraft:wither_rose",
        produce: "minecraft:wither_rose",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag(DEFAULT_SOIL_TAG),
            Soil::Tag("botanypots:soil/soul_sand"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // cave_vines.json: block minecraft:cave_vines, no input, no soil override
    // (the default dirt tag) and no grow_time. The pin maps the block's item to
    // minecraft:glow_berries (block_items.rs:52), which is therefore the seed.
    // 26.3's cave_vines blockstate varies only on berries, and the harvest
    // state cannot be passed to roll_loot (the recorded gap), so the produce
    // names the berries its state-gated pool would drop.
    Crop {
        seeds: &["minecraft:glow_berries"],
        block: "minecraft:cave_vines",
        produce: "minecraft:glow_berries",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // twisting_vines.json: block minecraft:twisting_vines, no input (the seed
    // derives from the block item), no grow_time, and soil the
    // bookshelf:either of the vanilla block tag #minecraft:nylium (the port
    // declares its item tag) and #botanypots:soil/nether. 26.3's blockstate has
    // a single variant (no age), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:twisting_vines"],
        block: "minecraft:twisting_vines",
        produce: "minecraft:twisting_vines",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:nylium"),
            Soil::Tag("botanypots:soil/nether"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // weeping_vines.json: the same either soil and shape as the twisting vine,
    // its own block and table.
    Crop {
        seeds: &["minecraft:weeping_vines"],
        block: "minecraft:weeping_vines",
        produce: "minecraft:weeping_vines",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:nylium"),
            Soil::Tag("botanypots:soil/nether"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // glow_lichen.json: block minecraft:glow_lichen, soil
    // #botanypots:soil/moss and a drops override naming the jar's own
    // botanypots:botanypots/minecraft/crop/glow_lichen table. 26.3's block is a
    // multipart of face booleans with no age, so the harvest state is the block.
    Crop {
        seeds: &["minecraft:glow_lichen"],
        block: "minecraft:glow_lichen",
        produce: "minecraft:glow_lichen",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/moss"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/glow_lichen"),
    },
    // short_grass.json / tall_grass.json: bare block rows (no input, so the
    // seed is the block's item; no soil, so the default dirt tag; no grow_time)
    // whose drops override is the jar's
    // botanypots:botanypots/minecraft/crop/grass table. 26.3's short grass is a
    // single state and tall grass varies only on `half`, so the harvest state
    // is the block.
    Crop {
        seeds: &["minecraft:short_grass"],
        block: "minecraft:short_grass",
        produce: "minecraft:short_grass",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/grass"),
    },
    Crop {
        seeds: &["minecraft:tall_grass"],
        block: "minecraft:tall_grass",
        produce: "minecraft:tall_grass",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/grass"),
    },
    // fern.json / large_fern.json: the same bare shape sharing the jar's
    // …/ferns table; large fern varies only on `half`.
    Crop {
        seeds: &["minecraft:fern"],
        block: "minecraft:fern",
        produce: "minecraft:fern",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/ferns"),
    },
    Crop {
        seeds: &["minecraft:large_fern"],
        block: "minecraft:large_fern",
        produce: "minecraft:large_fern",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/ferns"),
    },
    // seagrass.json: block minecraft:seagrass, the carried water-bucket soil tag
    // and the jar's own …/seagrass table. 26.3's seagrass is a single state.
    Crop {
        seeds: &["minecraft:seagrass"],
        block: "minecraft:seagrass",
        produce: "minecraft:seagrass",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/seagrass"),
    },
    // The tall flowers and the azalea pair: the jar's bare
    // {"block":"minecraft:<block>"} files. No soil (the default dirt tag), no
    // input (the seed derives from the block item) and no grow_time/yield
    // override. 26.3's tall flowers vary only on `half` and their table's entry
    // is gated on `half=lower`, which the SDK's roll cannot pass: produce tops
    // the roll up. The azaleas have a single state and an unconditional table.
    Crop {
        seeds: &["minecraft:lilac"],
        block: "minecraft:lilac",
        produce: "minecraft:lilac",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:peony"],
        block: "minecraft:peony",
        produce: "minecraft:peony",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:rose_bush"],
        block: "minecraft:rose_bush",
        produce: "minecraft:rose_bush",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:sunflower"],
        block: "minecraft:sunflower",
        produce: "minecraft:sunflower",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:azalea"],
        block: "minecraft:azalea",
        produce: "minecraft:azalea",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:flowering_azalea"],
        block: "minecraft:flowering_azalea",
        produce: "minecraft:flowering_azalea",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // The nether roots trio: crimson_roots.json, warped_roots.json and
    // nether_sprouts.json are bare block rows (no input, so the seed is the
    // block's item; no grow_time; no drops override) whose soil is a
    // bookshelf:either of #minecraft:nylium and the carried
    // #botanypots:soil/nether. 26.3's three blocks have a single state, so the
    // harvest state is the block. The vanilla tag is declared in this package's
    // data: 26.3 ships only the BLOCK tag #minecraft:nylium (crimson_nylium,
    // warped_nylium), so the item tag of the same name carries those two.
    Crop {
        seeds: &["minecraft:crimson_roots"],
        block: "minecraft:crimson_roots",
        produce: "minecraft:crimson_roots",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:nylium"),
            Soil::Tag("botanypots:soil/nether"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:warped_roots"],
        block: "minecraft:warped_roots",
        produce: "minecraft:warped_roots",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:nylium"),
            Soil::Tag("botanypots:soil/nether"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:nether_sprouts"],
        block: "minecraft:nether_sprouts",
        produce: "minecraft:nether_sprouts",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::AnyOf(&[
            Soil::Tag("minecraft:nylium"),
            Soil::Tag("botanypots:soil/nether"),
        ]),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // The moss-and-dripleaf family: moss_block.json names
    // #botanypots:soil/moss (the carried tag holds #minecraft:dirt,
    // minecraft:stone and #c:stones); pink_petals.json, spore_blossom.json,
    // small_dripleaf.json and big_dripleaf.json are bare block rows on the
    // default dirt tag (no input, so the seed is the block's item; no grow_time;
    // no drops override; the spore blossom's render_options is renderer-only and
    // this port draws no crop). 26.3's five blocks have no age property, so the
    // harvest state is the block.
    Crop {
        seeds: &["minecraft:moss_block"],
        block: "minecraft:moss_block",
        produce: "minecraft:moss_block",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/moss"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:pink_petals"],
        block: "minecraft:pink_petals",
        produce: "minecraft:pink_petals",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:spore_blossom"],
        block: "minecraft:spore_blossom",
        produce: "minecraft:spore_blossom",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:small_dripleaf"],
        block: "minecraft:small_dripleaf",
        produce: "minecraft:small_dripleaf",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    Crop {
        seeds: &["minecraft:big_dripleaf"],
        block: "minecraft:big_dripleaf",
        produce: "minecraft:big_dripleaf",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // The last four minecraft-namespace crop files. bamboo.json is a bare
    // block row (the seed is the block's item, the default dirt tag, no
    // grow_time); 26.3's bamboo varies on age (0..=1) and leaves, and its own
    // table drops one bamboo.
    Crop {
        seeds: &["minecraft:bamboo"],
        block: "minecraft:bamboo",
        produce: "minecraft:bamboo",
        mature_age: 1,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // chorus_flower.json: block minecraft:chorus_flower, soil
    // #botanypots:soil/end (the carried tag holds minecraft:end_stone) and a
    // drops LIST naming the jar's own
    // botanypots:botanypots/minecraft/crop/chorus_flower table, carried with
    // this package (one chorus fruit, a 12.5 % chorus flower). 26.3's chorus
    // flower ages 0..=5, so the harvest state is the last age.
    Crop {
        seeds: &["minecraft:chorus_flower"],
        block: "minecraft:chorus_flower",
        produce: "minecraft:chorus_flower",
        mature_age: 5,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/end"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: Some("botanypots:botanypots/minecraft/crop/chorus_flower"),
    },
    // pitcher_plant.json: block minecraft:pitcher_plant, no soil (the default
    // dirt tag), no grow_time, and input a LIST: the flower or the pod plants
    // it. 26.3's pitcher plant block varies only on half (the age belongs to
    // the pitcher crop), so the harvest state is the block.
    Crop {
        seeds: &["minecraft:pitcher_plant", "minecraft:pitcher_pod"],
        block: "minecraft:pitcher_plant",
        produce: "minecraft:pitcher_plant",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag(DEFAULT_SOIL_TAG),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
    // sea_pickle.json: block minecraft:sea_pickle, the carried water tag and a
    // render_options offset (renderer-only; this port draws no crop). 26.3's
    // sea pickle varies on pickles and waterlogged with no age, so the harvest
    // state is the block.
    Crop {
        seeds: &["minecraft:sea_pickle"],
        block: "minecraft:sea_pickle",
        produce: "minecraft:sea_pickle",
        mature_age: 0,
        grow_time: DEFAULT_GROW_TIME,
        soil: Soil::Tag("botanypots:soil/water"),
        base_yield: 1.0,
        yield_scale: 1.0,
        drops: None,
    },
];

/// Whether `block` is a botany pot of this mod.
#[must_use]
pub fn is_pot(block: &str) -> bool {
    block.starts_with("botanypots:") && block.ends_with(POT_SUFFIX)
}

/// Whether `block` is a waxed pot: the pot that never grows, is never
/// fertilised and never harvests (`PotType.WAXED` — "Does not tick or have
/// any other logic", its `useItemOn` is skipped entirely).
#[must_use]
pub fn is_waxed_pot(block: &str) -> bool {
    block.starts_with("botanypots:") && block.ends_with(WAXED_POT_SUFFIX)
}

/// Whether `block` is a hopper pot: the pot that harvests on its own tick and
/// exports its twelve storage slots downwards (`PotType.HOPPER`).
#[must_use]
pub fn is_hopper_pot(block: &str) -> bool {
    block.starts_with("botanypots:") && block.ends_with(HOPPER_POT_SUFFIX)
}

/// The crop `seed` plants, if this slice knows it: any of a crop's input
/// alternatives plants it (`BlockDerivedCrop.input` is a list).
#[must_use]
pub fn crop_for_seed(seed: &str) -> Option<&'static Crop> {
    CROPS.iter().find(|crop| crop.seeds.contains(&seed))
}

/// The growth modifier `soil` contributes: `minecraft:farmland` +0.10, every
/// other dirt-family item 0 (`BasicSoil`'s default in the jar's data).
#[must_use]
pub fn soil_growth_modifier(soil: &str) -> f32 {
    if soil == "minecraft:farmland" {
        FARMLAND_GROWTH_MODIFIER
    } else {
        0.0
    }
}

/// How a pot-interaction recipe names the held item or a soil: one item id or
/// an item tag (`Ingredient`'s two shapes in the jar's own data).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ingredient {
    /// One exact item id.
    Item(&'static str),
    /// An item tag (`#minecraft:hoes`), matched by the game's merged tag.
    Tag(&'static str),
}

impl Ingredient {
    /// Whether `id` is this ingredient: equal for an item, and in the tag for a
    /// tag (`in_tag` answers the game's membership test for the same item).
    #[must_use]
    pub fn accepts(self, id: &str, in_tag: &dyn Fn(&str) -> bool) -> bool {
        match self {
            Self::Item(want) => id == want,
            Self::Tag(tag) => in_tag(tag),
        }
    }
}

/// What a pot interaction does to the held stack (`damage_held` first,
/// `consume_held` otherwise, as the jar's codec defaults them).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeldUse {
    /// `damage_held`, the default: one durability, as `hurtAndBreak(1)`.
    Damage,
    /// `consume_held`: one item leaves the hand.
    Consume,
    /// Neither flag: the held stack is untouched.
    Keep,
}

/// One carried pot interaction (`BasicPotInteraction`): the held item used on
/// a pot whose soil is one of `soils` replaces that soil with `new_soil`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PotInteraction {
    /// `held_item`.
    pub held: Ingredient,
    /// `soil_item`: one ingredient or a list of them.
    pub soils: &'static [Ingredient],
    /// `new_soil`'s item id.
    pub new_soil: &'static str,
    /// `extra_drops`' compiled item ids (the jar's rooted-dirt table drops one
    /// hanging roots).
    pub extra_drops: &'static [&'static str],
    /// What the interaction does to the held stack.
    pub held_use: HeldUse,
}

/// The six interaction recipes the jar's own data files define, in the jar's
/// file order (no two rules can match one held item and soil together, so the
/// order decides nothing).
pub const POT_INTERACTIONS: [PotInteraction; 6] = [
    // flatten_dirt_path.json
    PotInteraction {
        held: Ingredient::Tag("minecraft:shovels"),
        soils: &[
            Ingredient::Item("minecraft:grass_block"),
            Ingredient::Item("minecraft:dirt"),
            Ingredient::Item("minecraft:podzol"),
            Ingredient::Item("minecraft:coarse_dirt"),
            Ingredient::Item("minecraft:mycelium"),
            Ingredient::Item("minecraft:rooted_dirt"),
        ],
        new_soil: "minecraft:dirt_path",
        extra_drops: &[],
        held_use: HeldUse::Damage,
    },
    // lava_to_obsidian.json
    PotInteraction {
        held: Ingredient::Item("minecraft:water_bucket"),
        soils: &[Ingredient::Item("minecraft:lava_bucket")],
        new_soil: "minecraft:obsidian",
        extra_drops: &[],
        held_use: HeldUse::Damage,
    },
    // till_coarse_dirt.json
    PotInteraction {
        held: Ingredient::Tag("minecraft:hoes"),
        soils: &[Ingredient::Item("minecraft:coarse_dirt")],
        new_soil: "minecraft:dirt",
        extra_drops: &[],
        held_use: HeldUse::Damage,
    },
    // till_farmland.json
    PotInteraction {
        held: Ingredient::Tag("minecraft:hoes"),
        soils: &[Ingredient::Item("minecraft:dirt")],
        new_soil: "minecraft:farmland",
        extra_drops: &[],
        held_use: HeldUse::Damage,
    },
    // till_rooted_dirt.json: its extra_drops names the jar's loot table, whose
    // one pool drops one minecraft:hanging_roots
    PotInteraction {
        held: Ingredient::Tag("minecraft:hoes"),
        soils: &[Ingredient::Item("minecraft:rooted_dirt")],
        new_soil: "minecraft:dirt",
        extra_drops: &["minecraft:hanging_roots"],
        held_use: HeldUse::Damage,
    },
    // water_to_stone.json
    PotInteraction {
        held: Ingredient::Item("minecraft:lava_bucket"),
        soils: &[Ingredient::Item("minecraft:water_bucket")],
        new_soil: "minecraft:stone",
        extra_drops: &[],
        held_use: HeldUse::Damage,
    },
];

impl PotInteraction {
    /// Whether this rule is `held` used on a pot holding `soil`.
    fn matches(
        &self,
        held: &str,
        held_in_tag: &dyn Fn(&str) -> bool,
        soil: &str,
        soil_in_tag: &dyn Fn(&str) -> bool,
    ) -> bool {
        self.held.accepts(held, held_in_tag)
            && self
                .soils
                .iter()
                .any(|test| test.accepts(soil, soil_in_tag))
    }
}

/// The interaction `held` used on a pot holding `soil` matches, if any.
#[must_use]
pub fn pot_interaction(
    held: &str,
    held_in_tag: &dyn Fn(&str) -> bool,
    soil: &str,
    soil_in_tag: &dyn Fn(&str) -> bool,
) -> Option<&'static PotInteraction> {
    POT_INTERACTIONS
        .iter()
        .find(|rule| rule.matches(held, held_in_tag, soil, soil_in_tag))
}

/// Ticks a crop needs with `soil_modifier` added to the global 1.0
/// (`Helpers.getRequiredGrowthTicks`: `floor(cropTime / modifier)`).
#[must_use]
pub fn required_growth_ticks(grow_time: u32, soil_modifier: f32) -> u32 {
    let modifier = 1.0 + soil_modifier.max(0.0);
    let ticks = (f64::from(grow_time) / f64::from(modifier)).floor();
    (ticks.max(1.0) as u32).max(1)
}

/// The growth modifier a harvest tool contributes (`Helpers.efficiencyModifier`):
/// the highest `increase_pot_growth` enchantment level (`minecraft:efficiency`
/// upstream) times `efficiency_growth_modifier` (0.05, `Gameplay.java`), plus
/// the tool stack's `botanypots:growth` attribute value.
#[must_use]
pub fn tool_growth_modifier(efficiency_level: u32, growth_attribute: f32) -> f32 {
    efficiency_level as f32 * EFFICIENCY_GROWTH_MODIFIER + growth_attribute
}

/// Ticks a crop needs with soil and tool modifiers (`Helpers.getRequiredGrowthTicks`).
#[must_use]
pub fn required_growth_ticks_with_tool(
    grow_time: u32,
    soil_modifier: f32,
    tool_modifier: f32,
) -> u32 {
    let modifier = 1.0 + soil_modifier.max(0.0) + tool_modifier.max(0.0);
    let ticks = (f64::from(grow_time) / f64::from(modifier)).floor();
    (ticks.max(1.0) as u32).max(1)
}

/// The comparator strength a pot publishes (`BotanyPotBlockEntity.updateComparatorLevel`):
/// 15 once the crop is ready, otherwise `Mth.ceil(14f * growth / required)`, and 0
/// while the pot holds no crop (`required == 0`).
///
/// The integer ceiling is the same function as upstream's float one:
/// `ceil(14 * growth / required)`.
#[must_use]
pub fn comparator_signal(growth: u32, required: u32, ready: bool) -> i32 {
    if ready {
        return 15;
    }
    if required == 0 {
        return 0;
    }
    let scaled = 14 * u64::from(growth);
    let steps = scaled.div_ceil(u64::from(required));
    i32::try_from(steps).unwrap_or(15).clamp(0, 15)
}

/// What one self-harvest does to the harvest tool (`hurtAndBreak(1)` guarded by
/// `damage_harvest_tool` and the `negate_harvest_damage` tag).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolDamage {
    /// No damage: no tool, or a tool with no durability.
    Unchanged,
    /// The tool took one damage: its new damage value.
    Damaged(u32),
    /// The tool reached its durability and broke: the slot empties.
    Broken,
}

/// One harvest's damage to a tool at `damage` of `max_damage` (0 = undamageable).
#[must_use]
pub fn tool_damage_step(damage: u32, max_damage: u32) -> ToolDamage {
    if max_damage == 0 {
        return ToolDamage::Unchanged;
    }
    let next = damage.saturating_add(1);
    if next >= max_damage {
        ToolDamage::Broken
    } else {
        ToolDamage::Damaged(next)
    }
}

/// The pot's growth counter (`BotanyPotBlockEntity.growthTime`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Growth {
    ticks: u32,
}

impl Growth {
    #[must_use]
    pub const fn new() -> Self {
        Self { ticks: 0 }
    }

    /// A counter loaded from a block entity's saved growth.
    #[must_use]
    pub const fn from_ticks(ticks: u32) -> Self {
        let mut growth = Self::new();
        growth.set_ticks(ticks);
        growth
    }

    pub const fn set_ticks(&mut self, ticks: u32) {
        self.ticks = ticks;
    }

    #[must_use]
    pub const fn ticks(&self) -> u32 {
        self.ticks
    }

    pub const fn reset(&mut self) {
        self.ticks = 0;
    }

    /// The pot's tick: one more tick of growth, never past `required` (the
    /// counter is only read through `is_ready`, so clamping changes nothing
    /// and keeps the menu's 16-bit data slot in range).
    ///
    /// Returns whether the pot is ready to harvest.
    pub const fn tick(&mut self, required: u32) -> bool {
        if self.ticks < required {
            self.ticks += 1;
        }
        self.ticks >= required
    }

    #[must_use]
    pub const fn is_ready(&self, required: u32) -> bool {
        self.ticks >= required
    }
}

/// What one bone meal does to `current` growth (`BasicFertilizer.apply`):
/// `min(current + amount, required - BONE_MEAL_MARGIN)`. `None` when the pot
/// cannot be fertilised (`required <= 20`, or already at the cap).
#[must_use]
pub fn bone_meal_step(current: u32, required: u32, amount: u32) -> Option<u32> {
    if required <= BONE_MEAL_MARGIN {
        return None;
    }
    let cap = required - BONE_MEAL_MARGIN;
    if current >= cap {
        return None;
    }
    Some(current.saturating_add(amount).min(cap))
}

/// The total yield of a harvest (`Helpers.getTotalYield`): the crop's base
/// yield plus each modifier scaled by its `yield_scale`.
#[must_use]
pub fn total_yield(crop: &Crop, soil_modifier: f32, tool_modifier: f32) -> f32 {
    crop.base_yield + crop.yield_scale * (soil_modifier + tool_modifier)
}

/// How many times the harvest rolls (`Helpers.determineRollCount`): `floor`
/// guaranteed rolls, plus one when a `roll` in `[0, 1)` beats the remainder.
#[must_use]
pub fn roll_count(chance: f32, roll: f32) -> u32 {
    if !chance.is_finite() || chance <= 0.0 {
        return 0;
    }
    let guaranteed = chance.floor() as u32;
    let remainder = chance - chance.floor();
    guaranteed + u32::from(roll < remainder)
}

/// A block's loot table id: `minecraft:wheat` -> `minecraft:blocks/wheat`
/// (`LootTable` ids are `<namespace>:blocks/<path>`).
#[must_use]
pub fn loot_table_of(block: &str) -> String {
    match block.split_once(':') {
        Some((namespace, path)) => format!("{namespace}:blocks/{path}"),
        None => format!("minecraft:blocks/{block}"),
    }
}

/// The loot table a harvest rolls (`BasicCrop.drops`): the crop's `drops`
/// override when its data file names one (`botanypots:loot_table`), else the
/// planted block's own table at the mature state.
#[must_use]
pub fn harvest_table(crop: &Crop) -> String {
    match crop.drops {
        Some(table) => table.to_owned(),
        None => loot_table_of(crop.block),
    }
}

/// Whether a harvest tops up [`Crop::produce`]: only when it rolls the planted
/// block's own table, because the top-up stands in for the block state the
/// SDK's `roll_loot` cannot pass; an explicit table is complete as written.
#[must_use]
pub fn tops_up_produce(crop: &Crop) -> bool {
    crop.drops.is_none()
}

/// What one storage slot holds, as the hopper pot's insert rule needs it.
///
/// The glue decides `Merge` by asking the game whether the slot's stack is the
/// drop's item with the same components; a slot holding anything else is
/// `Blocked` and skipped, never overwritten.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// Nothing: the slot takes a whole stack.
    Empty,
    /// The drop's item and components: it merges up to the stack limit.
    Merge { count: u32 },
    /// Another item, or the same item with other components: skipped.
    Blocked,
}

/// Where the items of one harvest drop went, and how many did not fit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Insertion {
    /// `(slot, count)` in the order the rule filled them.
    pub into: Vec<(usize, u32)>,
    /// How many items did not fit. The caller pops them at the pot.
    pub left: u32,
}

/// The hopper pot's insert rule (`IGameplayHelper.addItem`): one pass in slot
/// order — a matching slot is topped up, the first empty slot takes what is
/// left, and a slot holding anything else is skipped. Answers what did not fit.
///
/// Upstream returns the remainder to a `Consumer` that discards it, which loses
/// the harvest when all twelve slots are full; [`Insertion::left`] is what the
/// port pops at the pot instead (see `notes.md`, "Upstream defects fixed").
#[must_use]
pub fn plan_insert(slots: &[Held], count: u32, max: u32) -> Insertion {
    let mut left = count;
    let mut into = Vec::new();
    if max == 0 {
        return Insertion { into, left };
    }
    for (index, slot) in slots.iter().enumerate() {
        if left == 0 {
            break;
        }
        match *slot {
            Held::Blocked => {}
            Held::Merge { count: held } => {
                let room = max.saturating_sub(held);
                let moved = left.min(room);
                if moved > 0 {
                    into.push((index, moved));
                    left -= moved;
                }
            }
            Held::Empty => {
                let moved = left.min(max);
                into.push((index, moved));
                left -= moved;
            }
        }
    }
    Insertion { into, left }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pot_predicate_accepts_only_botany_pots() {
        assert!(is_pot("botanypots:terracotta_botany_pot"));
        assert!(is_pot("botanypots:white_terracotta_hopper_botany_pot"));
        assert!(!is_pot("botanypots:botany_pot_table"));
        assert!(!is_pot("minecraft:flower_pot"));
        assert!(!is_pot("othermod:terracotta_botany_pot"));
    }

    #[test]
    fn the_four_vanilla_crops_map_their_seed_items() {
        assert_eq!(
            crop_for_seed("minecraft:wheat_seeds").map(|crop| crop.block),
            Some("minecraft:wheat")
        );
        assert_eq!(
            crop_for_seed("minecraft:carrot").map(|crop| crop.block),
            Some("minecraft:carrots")
        );
        assert_eq!(
            crop_for_seed("minecraft:potato").map(|crop| crop.block),
            Some("minecraft:potatoes")
        );
        assert_eq!(
            crop_for_seed("minecraft:beetroot_seeds").map(|crop| crop.mature_age),
            Some(3)
        );
        assert!(crop_for_seed("minecraft:stick").is_none());
    }

    #[test]
    fn nether_wart_grows_on_the_soul_sand_tag_at_its_default_grow_time() {
        // nether_wart.json: block minecraft:nether_wart, soil #botanypots:soil/soul_sand,
        // and no grow_time/yield override (BasicCrop's defaults: 1200 ticks, yield 1).
        let crop = crop_for_seed("minecraft:nether_wart").expect("the jar's nether_wart crop");
        assert_eq!(crop.block, "minecraft:nether_wart");
        assert_eq!(crop.produce, "minecraft:nether_wart");
        assert_eq!(crop.mature_age, 3, "the nether wart block's age runs 0..=3");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/soul_sand"));
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:soul_sand")),
            1200,
            "soul sand adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn cactus_grows_on_the_sand_tag_at_its_default_grow_time() {
        // cactus.json: block minecraft:cactus, soil #botanypots:soil/sand, no
        // input (the seed derives from the crop block) and no grow_time/yield
        // override (BasicCrop's defaults: 1200 ticks, yield 1).
        let crop = crop_for_seed("minecraft:cactus").expect("the jar's cactus crop");
        assert_eq!(crop.block, "minecraft:cactus");
        assert_eq!(crop.produce, "minecraft:cactus");
        assert_eq!(
            crop.mature_age, 0,
            "26.3's cactus has a single state: its blockstate has no age property"
        );
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/sand"));
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:sand")),
            1200,
            "sand adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn sugar_cane_grows_on_sand_or_dirt_at_its_default_grow_time() {
        // sugar_cane.json: block minecraft:sugar_cane, soil a bookshelf:either
        // of #minecraft:sand and #minecraft:dirt, no input (the seed derives
        // from the block) and no grow_time/yield override (BasicCrop's
        // defaults: 1200 ticks, yield 1).
        let crop = crop_for_seed("minecraft:sugar_cane").expect("the jar's sugar cane crop");
        assert_eq!(crop.block, "minecraft:sugar_cane");
        assert_eq!(crop.produce, "minecraft:sugar_cane");
        assert_eq!(
            crop.mature_age, 0,
            "26.3's sugar cane has a single state: its blockstate has no age property"
        );
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        // The either ingredient: sand OR dirt matches, stone matches neither.
        let sand = |tag: &str| tag == "minecraft:sand";
        let dirt = |tag: &str| tag == "minecraft:dirt";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&sand), "sugar cane grows on sand");
        assert!(crop.soil.accepts(&dirt), "sugar cane grows on dirt");
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:sand")),
            1200,
            "sand adds no growth modifier, so the default 1200 stands"
        );
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
            1200,
            "dirt adds no growth modifier either"
        );
    }

    #[test]
    fn brown_mushroom_grows_on_mycelium_or_netherrack_at_its_default_grow_time() {
        // brown_mushroom.json: block minecraft:brown_mushroom, soil a
        // bookshelf:either of #minecraft:mushroom_grow_block and
        // #botanypots:soil/mushroom (netherrack), no input (the seed derives
        // from the block) and no grow_time/yield override (BasicCrop's
        // defaults: 1200 ticks, yield 1).
        let crop =
            crop_for_seed("minecraft:brown_mushroom").expect("the jar's brown mushroom crop");
        assert_eq!(crop.block, "minecraft:brown_mushroom");
        assert_eq!(crop.produce, "minecraft:brown_mushroom");
        assert_eq!(
            crop.mature_age, 0,
            "26.3's brown mushroom has a single state: its blockstate has no age property"
        );
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        // The either ingredient: mycelium (the vanilla tag's half) OR
        // netherrack (the botanypots tag's half) matches, stone matches neither.
        let mushroom_grow = |tag: &str| tag == "minecraft:mushroom_grow_block";
        let netherrack = |tag: &str| tag == "botanypots:soil/mushroom";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(
            crop.soil.accepts(&mushroom_grow),
            "mushrooms grow on mycelium"
        );
        assert!(
            crop.soil.accepts(&netherrack),
            "mushrooms grow on netherrack"
        );
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:netherrack")),
            1200,
            "netherrack adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn red_mushroom_grows_on_mycelium_or_netherrack_at_its_default_grow_time() {
        // red_mushroom.json: the same shape as the brown one, block
        // minecraft:red_mushroom: either soil tag, no input, no grow_time.
        let crop = crop_for_seed("minecraft:red_mushroom").expect("the jar's red mushroom crop");
        assert_eq!(crop.block, "minecraft:red_mushroom");
        assert_eq!(crop.produce, "minecraft:red_mushroom");
        assert_eq!(
            crop.mature_age, 0,
            "26.3's red mushroom has a single state: its blockstate has no age property"
        );
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        let mushroom_grow = |tag: &str| tag == "minecraft:mushroom_grow_block";
        let netherrack = |tag: &str| tag == "botanypots:soil/mushroom";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&mushroom_grow));
        assert!(crop.soil.accepts(&netherrack));
        assert!(!crop.soil.accepts(&stone));
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:mycelium")),
            1200,
            "mycelium adds no growth modifier either"
        );
    }

    #[test]
    fn sweet_berry_bush_grows_on_dirt_at_its_default_grow_time() {
        // sweet_berry_bush.json: block minecraft:sweet_berry_bush, no soil (the
        // default #botanypots:soil/dirt), no input (the seed derives from the
        // block item minecraft:sweet_berries) and no grow_time override
        // (BasicCrop's defaults: 1200 ticks, yield 1).
        let crop =
            crop_for_seed("minecraft:sweet_berries").expect("the jar's sweet berry bush crop");
        assert_eq!(crop.block, "minecraft:sweet_berry_bush");
        assert_eq!(crop.produce, "minecraft:sweet_berries");
        assert_eq!(
            crop.mature_age, 3,
            "the sweet berry bush's age runs 0..=3 (its blockstate)"
        );
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag(DEFAULT_SOIL_TAG));
        let dirt = |tag: &str| tag == "botanypots:soil/dirt";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&dirt), "the default dirt tag is its soil");
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
            1200,
            "dirt adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn cocoa_grows_on_jungle_logs_at_its_default_grow_time() {
        // cocoa.json: block minecraft:cocoa, soil a bookshelf:either of
        // #minecraft:jungle_logs and #botanypots:soil/jungle_log (itself
        // #minecraft:jungle_logs in the carried data), no input (the seed
        // derives from the block item minecraft:cocoa_beans) and no
        // grow_time/yield override (BasicCrop's defaults: 1200 ticks, yield 1).
        let crop = crop_for_seed("minecraft:cocoa_beans").expect("the jar's cocoa crop");
        assert_eq!(crop.block, "minecraft:cocoa");
        assert_eq!(crop.produce, "minecraft:cocoa_beans");
        assert_eq!(
            crop.mature_age, 2,
            "26.3's cocoa ages 0..=2 (its blockstate), so age 2 is the harvest state"
        );
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        // The either ingredient: jungle logs (the vanilla tag's half) OR the
        // jar's own jungle-log soil tag match, stone matches neither.
        let jungle_logs = |tag: &str| tag == "minecraft:jungle_logs";
        let jungle_soil = |tag: &str| tag == "botanypots:soil/jungle_log";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(
            crop.soil.accepts(&jungle_logs),
            "cocoa grows on jungle logs"
        );
        assert!(
            crop.soil.accepts(&jungle_soil),
            "cocoa grows on the jar's own jungle-log soil tag"
        );
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:jungle_log")),
            1200,
            "jungle logs add no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn kelp_grows_on_the_water_tag_at_its_default_grow_time() {
        // kelp.json: block minecraft:kelp, soil #botanypots:soil/water (the
        // carried tag holds the water-bucket family, minecraft:water_bucket
        // first), no input (the seed derives from the block item
        // minecraft:kelp) and no grow_time/yield override (BasicCrop's
        // defaults: 1200 ticks, yield 1). 26.3's kelp head ages 0..=25 (the
        // pin's plant_head_bonemeal caps it at (age + 1).min(25)), so the
        // harvest state is age 25.
        let crop = crop_for_seed("minecraft:kelp").expect("the jar's kelp crop");
        assert_eq!(crop.block, "minecraft:kelp");
        assert_eq!(crop.produce, "minecraft:kelp");
        assert_eq!(crop.mature_age, 25, "26.3's kelp ages 0..=25");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/water"));
        let water = |tag: &str| tag == "botanypots:soil/water";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&water), "the water tag is its soil");
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(
                crop.grow_time,
                soil_growth_modifier("minecraft:water_bucket")
            ),
            1200,
            "a water bucket adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn lily_pad_grows_on_the_water_tag_at_its_default_grow_time() {
        // lily_pad.json: block minecraft:lily_pad, soil #botanypots:soil/water
        // (the same carried tag kelp uses, the water-bucket family first), no
        // input (the seed derives from the block item minecraft:lily_pad) and
        // no grow_time/yield override (BasicCrop's defaults: 1200 ticks,
        // yield 1). 26.3's lily pad has a single state (its blockstate is the
        // "" variant, no age property), so the harvest state is the block.
        let crop = crop_for_seed("minecraft:lily_pad").expect("the jar's lily pad crop");
        assert_eq!(crop.block, "minecraft:lily_pad");
        assert_eq!(crop.produce, "minecraft:lily_pad");
        assert_eq!(crop.mature_age, 0, "26.3's lily pad has a single state");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/water"));
        let water = |tag: &str| tag == "botanypots:soil/water";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&water), "the water tag is its soil");
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(
                crop.grow_time,
                soil_growth_modifier("minecraft:water_bucket")
            ),
            1200,
            "a water bucket adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn dandelion_grows_on_dirt_at_its_default_grow_time() {
        // dandelion.json: block minecraft:dandelion, no soil (the default
        // #botanypots:soil/dirt tag), no input (the seed derives from the
        // block item minecraft:dandelion) and no grow_time/yield override
        // (BasicCrop's defaults: 1200 ticks, yield 1). 26.3's dandelion has a
        // single state (its blockstate is the "" variant, no age property),
        // so the harvest state is the block.
        let crop = crop_for_seed("minecraft:dandelion").expect("the jar's dandelion crop");
        assert_eq!(crop.block, "minecraft:dandelion");
        assert_eq!(crop.produce, "minecraft:dandelion");
        assert_eq!(crop.mature_age, 0, "26.3's dandelion has a single state");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag(DEFAULT_SOIL_TAG));
        let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&dirt), "the dirt tag is its soil");
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
            1200,
            "plain dirt adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn a_crop_rolls_its_own_block_loot_table() {
        assert_eq!(loot_table_of("minecraft:wheat"), "minecraft:blocks/wheat");
        assert_eq!(
            loot_table_of("minecraft:beetroots"),
            "minecraft:blocks/beetroots"
        );
        assert_eq!(loot_table_of("wheat"), "minecraft:blocks/wheat");
    }

    #[test]
    fn pumpkin_harvests_the_jar_table_not_the_stem() {
        // pumpkin.json: block minecraft:pumpkin_stem, display the pumpkin and
        // drops {"type":"botanypots:loot_table","table_id":"minecraft:blocks/pumpkin"},
        // no soil (the default #botanypots:soil/dirt) and no grow_time override.
        // 26.3's pumpkin stem ages 0..=7 (its blockstate), so the harvest
        // state is age 7.
        let crop = crop_for_seed("minecraft:pumpkin_seeds").expect("the jar's pumpkin crop");
        assert_eq!(crop.block, "minecraft:pumpkin_stem");
        assert_eq!(
            crop.produce, "minecraft:pumpkin_seeds",
            "the stem's own mature break gives seeds, never the pumpkin"
        );
        assert_eq!(crop.mature_age, 7, "26.3's pumpkin stem ages 0..=7");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag(DEFAULT_SOIL_TAG));
        assert_eq!(crop.drops, Some("minecraft:blocks/pumpkin"));
        assert_eq!(harvest_table(crop), "minecraft:blocks/pumpkin");
        assert!(!tops_up_produce(crop), "an explicit table is complete");
        // The counterfactual: without the override the harvest rolls the
        // stem's own table, whose only entry is minecraft:pumpkin_seeds
        // (26.3 data/minecraft/loot_table/blocks/pumpkin_stem.json), so it can
        // never yield a pumpkin.
        let without_override = Crop {
            drops: None,
            ..*crop
        };
        assert_eq!(
            harvest_table(&without_override),
            "minecraft:blocks/pumpkin_stem"
        );
        assert!(
            tops_up_produce(&without_override),
            "the block's own table keeps the produce top-up"
        );
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
            1200,
            "dirt adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn melon_harvests_the_vanilla_melon_table_not_the_stem() {
        // melon.json: block minecraft:melon_stem, display the melon and
        // drops {"type":"botanypots:loot_table","table_id":"minecraft:blocks/melon"},
        // no soil (the default #botanypots:soil/dirt) and no grow_time override.
        // 26.3's melon stem ages 0..=7 (its blockstate), so the harvest state
        // is age 7. The stem's table drops only melon seeds, so the override is
        // the only source of a melon slice (the vanilla melon table is a
        // rolls=1 alternatives pool: silk touch gives the melon block, else
        // 3..7 melon slices, fortune capped at 9).
        let crop = crop_for_seed("minecraft:melon_seeds").expect("the jar's melon crop");
        assert_eq!(crop.block, "minecraft:melon_stem");
        assert_eq!(
            crop.produce, "minecraft:melon_seeds",
            "the stem's own mature break gives seeds, never a melon slice"
        );
        assert_eq!(crop.mature_age, 7, "26.3's melon stem ages 0..=7");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag(DEFAULT_SOIL_TAG));
        assert_eq!(crop.drops, Some("minecraft:blocks/melon"));
        assert_eq!(harvest_table(crop), "minecraft:blocks/melon");
        assert!(!tops_up_produce(crop), "an explicit table is complete");
        // The counterfactual: without the override the harvest rolls the
        // stem's own table, whose only entry is minecraft:melon_seeds (26.3
        // data/minecraft/loot_table/blocks/melon_stem.json), so it can never
        // yield a melon slice.
        let without_override = Crop {
            drops: None,
            ..*crop
        };
        assert_eq!(
            harvest_table(&without_override),
            "minecraft:blocks/melon_stem"
        );
        assert!(
            tops_up_produce(&without_override),
            "the block's own table keeps the produce top-up"
        );
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
            1200,
            "dirt adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn torchflower_grows_from_either_seed_at_its_default_grow_time() {
        // torchflower.json: block minecraft:torchflower, input a list of two
        // alternatives (the seeds or the flower itself), no soil (the default
        // #botanypots:soil/dirt) and no grow_time/yield override (BasicCrop's
        // defaults: 1200 ticks, yield 1). 26.3's torchflower has a single state
        // (its blockstate is the "" variant, no age property), so the harvest
        // state is the block.
        let crop =
            crop_for_seed("minecraft:torchflower_seeds").expect("the jar's torchflower crop");
        assert_eq!(crop.block, "minecraft:torchflower");
        assert_eq!(crop.produce, "minecraft:torchflower");
        assert_eq!(crop.mature_age, 0, "26.3's torchflower has a single state");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag(DEFAULT_SOIL_TAG));
        // The two input alternatives are one crop: the flower plants it too,
        // and the pot keeps whichever was planted.
        let from_flower =
            crop_for_seed("minecraft:torchflower").expect("the flower plants the same crop");
        assert_eq!(from_flower, crop, "both input alternatives are one crop");
        let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&dirt), "the dirt tag is its soil");
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
            1200,
            "plain dirt adds no growth modifier, so the default 1200 stands"
        );
    }

    #[test]
    fn sculk_grows_on_its_soil_tag_at_the_jar_grow_time() {
        // sculk.json: block minecraft:sculk, soil {"tag":"botanypots:soil/sculk"}
        // (the carried tag holds minecraft:sculk and minecraft:sculk_catalyst),
        // grow_time 2400 (not BasicCrop's 1200 default) and a drops LIST with
        // one botanypots:loot_table entry naming the jar's own
        // botanypots:botanypots/minecraft/crop/sculk_bloom table.
        let crop = crop_for_seed("minecraft:sculk").expect("the jar's sculk crop");
        assert_eq!(crop.block, "minecraft:sculk");
        assert_eq!(crop.produce, "minecraft:sculk");
        assert_eq!(crop.mature_age, 0, "26.3's sculk has a single state");
        assert_eq!(
            crop.grow_time, 2400,
            "sculk.json overrides BasicCrop's 1200"
        );
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/sculk"));
        let sculk_soil = |tag: &str| tag == "botanypots:soil/sculk";
        let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
        assert!(crop.soil.accepts(&sculk_soil), "sculk is in its own tag");
        assert!(
            !crop.soil.accepts(&dirt),
            "the default dirt tag is not its soil"
        );
        assert_eq!(
            crop.drops,
            Some("botanypots:botanypots/minecraft/crop/sculk_bloom")
        );
        assert_eq!(
            harvest_table(crop),
            "botanypots:botanypots/minecraft/crop/sculk_bloom",
            "the jar's bloom table, not the sculk block's own table"
        );
        assert!(
            !tops_up_produce(crop),
            "the bloom table is complete as written"
        );
        assert_eq!(
            required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:sculk")),
            2400,
            "the sculk soil adds no growth modifier, so the 2400 grow_time stands"
        );
    }

    #[test]
    fn fire_coral_grows_on_the_water_tag_and_rolls_its_carried_table() {
        // fire_coral.json: block minecraft:fire_coral, soil
        // {"tag":"botanypots:soil/water"} (the carried tag holds the water-bucket
        // family, minecraft:water_bucket first), no input (the seed derives from
        // the block item) and no grow_time (BasicCrop's 1200 default), drops a
        // LIST naming the jar's own botanypots:botanypots/minecraft/crop/
        // fire_coral table, carried with the package.
        let crop = crop_for_seed("minecraft:fire_coral");
        let crop = crop.expect("the jar's fire coral crop");
        assert_eq!(crop.block, "minecraft:fire_coral");
        assert_eq!(crop.produce, "minecraft:fire_coral");
        assert_eq!(crop.seeds.len(), 1);
        assert_eq!(crop.seeds[0], "minecraft:fire_coral");
        assert_eq!(crop.mature_age, 0);
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/water"));
        let water = |tag: &str| tag == "botanypots:soil/water";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&water), "the water tag is its soil");
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        let table = "botanypots:botanypots/minecraft/crop/fire_coral";
        assert_eq!(crop.drops, Some(table));
        assert_eq!(harvest_table(crop), table);
        assert!(!tops_up_produce(crop), "the table is complete");
        let modifier = soil_growth_modifier("minecraft:water_bucket");
        let required = required_growth_ticks(crop.grow_time, modifier);
        assert_eq!(required, 1200, "the water soil adds no modifier");
    }

    #[test]
    fn every_coral_and_its_fan_compile_to_their_colour_table() {
        // The jar's ten coral crop files: five colours, each a block and a fan,
        // and a fan's file names the same table as its block's (fire_coral_fan
        // -> botanypots:botanypots/minecraft/crop/fire_coral), so the fan pair
        // proves the fan's own crop entry, not a separate table.
        for colour in ["fire", "tube", "brain", "bubble", "horn"] {
            let table = format!("botanypots:botanypots/minecraft/crop/{colour}_coral");
            let block_id = format!("minecraft:{colour}_coral");
            let fan_id = format!("minecraft:{colour}_coral_fan");
            let block = crop_for_seed(&block_id);
            let fan = crop_for_seed(&fan_id);
            let (Some(block), Some(fan)) = (block, fan) else {
                panic!("{colour}: the jar's crop and fan are not compiled");
            };
            for (crop, id) in [(block, &block_id), (fan, &fan_id)] {
                assert_eq!(crop.block, id.as_str());
                assert_eq!(crop.produce, id.as_str());
                assert_eq!(crop.seeds.len(), 1);
                assert_eq!(crop.seeds[0], id.as_str());
                assert_eq!(crop.mature_age, 0);
                assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
                assert_eq!(crop.soil, Soil::Tag("botanypots:soil/water"));
                assert_eq!(crop.drops, Some(table.as_str()));
                assert_eq!(harvest_table(crop), table);
            }
            assert_eq!(fan.drops, block.drops, "the fan names the same table");
            assert_ne!(fan.block, block.block, "the fan is its own crop");
        }
        let water_crops = CROPS
            .iter()
            .filter(|crop| crop.soil == Soil::Tag("botanypots:soil/water"))
            .count();
        assert_eq!(
            water_crops, 14,
            "kelp, lily pad, seagrass, sea pickle and the ten corals"
        );
    }

    #[test]
    fn sculk_family_crops_share_the_bloom_table_at_6000() {
        // sculk_{catalyst,sensor,shrieker}.json: each names its own block, the
        // #botanypots:soil/sculk tag, grow_time 6000 (not the 1200 default) and
        // the carried sculk_bloom table as its drops.
        for id in [
            "minecraft:sculk_catalyst",
            "minecraft:sculk_sensor",
            "minecraft:sculk_shrieker",
        ] {
            let crop = crop_for_seed(id).unwrap_or_else(|| panic!("the jar's {id} crop"));
            assert_eq!(crop.block, id);
            assert_eq!(crop.produce, id);
            assert_eq!(crop.mature_age, 0, "26.3's {id} harvest state is the block");
            assert_eq!(crop.grow_time, 6000, "{id}.json sets grow_time 6000");
            assert_eq!(crop.soil, Soil::Tag("botanypots:soil/sculk"));
            let sculk_soil = |tag: &str| tag == "botanypots:soil/sculk";
            assert!(
                crop.soil.accepts(&sculk_soil),
                "{id} grows on the sculk tag"
            );
            assert_eq!(
                crop.drops,
                Some("botanypots:botanypots/minecraft/crop/sculk_bloom")
            );
            assert_eq!(
                harvest_table(crop),
                "botanypots:botanypots/minecraft/crop/sculk_bloom",
                "the shared bloom table, not the block's own"
            );
            assert!(!tops_up_produce(crop), "the bloom table is complete");
            assert_eq!(
                required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:sculk")),
                6000,
                "the sculk soil adds no growth modifier"
            );
        }
    }

    #[test]
    fn sculk_vein_grows_on_the_sculk_tag_and_rolls_its_own_table() {
        // sculk_vein.json: block minecraft:sculk_vein, the sculk soil tag, no
        // grow_time (the 1200 default) and its own carried table.
        let crop = crop_for_seed("minecraft:sculk_vein").expect("the jar's sculk vein crop");
        assert_eq!(crop.block, "minecraft:sculk_vein");
        assert_eq!(crop.produce, "minecraft:sculk_vein");
        assert_eq!(crop.mature_age, 0);
        assert_eq!(
            crop.grow_time, DEFAULT_GROW_TIME,
            "its file sets no grow_time"
        );
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/sculk"));
        let table = "botanypots:botanypots/minecraft/crop/sculk_vein";
        assert_eq!(crop.drops, Some(table));
        assert_eq!(harvest_table(crop), table);
        assert!(!tops_up_produce(crop), "the table is complete as written");
    }

    #[test]
    fn crimson_fungus_grows_on_nylium_or_the_nether_tag_at_its_default_grow_time() {
        // crimson_fungus.json: block minecraft:crimson_fungus, soil a
        // bookshelf:either of #minecraft:nylium and #botanypots:soil/nether, no
        // input (the seed derives from the block item) and no grow_time override
        // (BasicCrop's 1200 default). 26.3's crimson fungus has a single state
        // (its blockstate has no age property), so the harvest state is the
        // block. The vanilla tag is declared in this package's data: 26.3 ships
        // only the BLOCK tag #minecraft:nylium (crimson_nylium, warped_nylium).
        let crop =
            crop_for_seed("minecraft:crimson_fungus").expect("the jar's crimson fungus crop");
        assert_eq!(crop.block, "minecraft:crimson_fungus");
        assert_eq!(crop.produce, "minecraft:crimson_fungus");
        assert_eq!(crop.mature_age, 0);
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        // The either ingredient: crimson nylium (the vanilla tag's half) OR
        // netherrack (the botanypots tag's half) matches, stone matches neither.
        let nylium = |tag: &str| tag == "minecraft:nylium";
        let nether = |tag: &str| tag == "botanypots:soil/nether";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&nylium), "crimson nylium is a nylium");
        assert!(
            crop.soil.accepts(&nether),
            "netherrack is in the nether tag"
        );
        assert!(!crop.soil.accepts(&stone), "stone is not a soil");
        let table = "botanypots:botanypots/minecraft/crop/crimson_fungus";
        assert_eq!(crop.drops, Some(table));
        assert_eq!(harvest_table(crop), table);
        assert!(!tops_up_produce(crop), "the table is complete as written");
        let modifier = soil_growth_modifier("minecraft:crimson_nylium");
        let required = required_growth_ticks(crop.grow_time, modifier);
        assert_eq!(required, 1200, "nylium adds no growth modifier");
    }

    #[test]
    fn warped_fungus_grows_on_nylium_or_the_nether_tag_at_its_default_grow_time() {
        // warped_fungus.json: the same shape as the crimson one, block
        // minecraft:warped_fungus and its own carried table.
        let crop = crop_for_seed("minecraft:warped_fungus").expect("the jar's warped fungus crop");
        assert_eq!(crop.block, "minecraft:warped_fungus");
        assert_eq!(crop.produce, "minecraft:warped_fungus");
        assert_eq!(crop.mature_age, 0);
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        let nylium = |tag: &str| tag == "minecraft:nylium";
        let nether = |tag: &str| tag == "botanypots:soil/nether";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&nylium));
        assert!(crop.soil.accepts(&nether));
        assert!(!crop.soil.accepts(&stone));
        let table = "botanypots:botanypots/minecraft/crop/warped_fungus";
        assert_eq!(crop.drops, Some(table));
        assert_eq!(harvest_table(crop), table);
        assert!(!tops_up_produce(crop), "the table is complete as written");
        let modifier = soil_growth_modifier("minecraft:warped_nylium");
        let required = required_growth_ticks(crop.grow_time, modifier);
        assert_eq!(required, 1200, "nylium adds no growth modifier");
    }

    #[test]
    fn farmland_is_the_only_soil_with_a_growth_modifier() {
        assert_eq!(soil_growth_modifier("minecraft:farmland"), 0.10);
        assert_eq!(soil_growth_modifier("minecraft:dirt"), 0.0);
        assert_eq!(soil_growth_modifier("minecraft:sand"), 0.0);
    }

    #[test]
    fn the_required_growth_divides_by_the_modifier() {
        assert_eq!(required_growth_ticks(DEFAULT_GROW_TIME, 0.0), 1200);
        assert_eq!(required_growth_ticks(DEFAULT_GROW_TIME, 0.10), 1090);
        assert_eq!(required_growth_ticks(100, 0.0), 100);
        // A modifier that would make the division zero still costs one tick.
        assert_eq!(required_growth_ticks(0, 0.0), 1);
    }

    #[test]
    fn the_tool_modifier_is_five_points_per_efficiency_level_plus_the_attribute() {
        // `Gameplay.efficiency_growth_modifier` is 0.05 per level.
        assert_eq!(tool_growth_modifier(5, 0.0), 0.25);
        assert_eq!(tool_growth_modifier(1, 0.0), 0.05);
        assert_eq!(tool_growth_modifier(0, 0.0), 0.0, "no tool, no modifier");
        assert_eq!(tool_growth_modifier(3, 0.5), 0.65);
    }

    #[test]
    fn required_growth_divides_by_soil_and_tool_modifiers_together() {
        assert_eq!(required_growth_ticks_with_tool(1200, 0.0, 0.0), 1200);
        assert_eq!(required_growth_ticks_with_tool(1200, 0.0, 0.25), 960);
        assert_eq!(required_growth_ticks_with_tool(1200, 0.10, 0.25), 888);
    }

    #[test]
    fn a_self_harvest_damages_the_tool_once_and_breaks_it_at_its_durability() {
        assert_eq!(tool_damage_step(0, 250), ToolDamage::Damaged(1));
        assert_eq!(tool_damage_step(10, 250), ToolDamage::Damaged(11));
        assert_eq!(tool_damage_step(249, 250), ToolDamage::Broken);
        assert_eq!(tool_damage_step(250, 250), ToolDamage::Broken);
        assert_eq!(
            tool_damage_step(0, 0),
            ToolDamage::Unchanged,
            "an undamageable tool takes none"
        );
    }

    #[test]
    fn growth_advances_one_tick_at_a_time_and_stops_at_ready() {
        let mut growth = Growth::new();
        assert_eq!(growth.ticks(), 0);
        assert!(!growth.is_ready(3));
        assert!(!growth.tick(3));
        assert!(!growth.tick(3));
        assert!(growth.tick(3));
        assert_eq!(growth.ticks(), 3);
        // Further ticks do not run the counter past what it needs.
        assert!(growth.tick(3));
        assert_eq!(growth.ticks(), 3);
        growth.reset();
        assert_eq!(growth.ticks(), 0);
    }

    #[test]
    fn bone_meal_adds_a_ranged_amount_and_caps_below_ready() {
        assert_eq!(bone_meal_step(0, 1200, 500), Some(500));
        assert_eq!(bone_meal_step(800, 1200, 500), Some(1180));
        assert_eq!(bone_meal_step(1180, 1200, 500), None);
        assert_eq!(bone_meal_step(0, 20, 500), None);
        assert_eq!(bone_meal_step(0, 21, 500), Some(1));
    }

    #[test]
    fn yield_rolls_are_whole_plus_a_chance() {
        assert_eq!(roll_count(1.0, 0.0), 1);
        assert_eq!(roll_count(1.5, 0.4), 2);
        assert_eq!(roll_count(1.5, 0.6), 1);
        assert_eq!(roll_count(0.5, 0.6), 0);
        assert_eq!(roll_count(0.5, 0.4), 1);
        assert_eq!(roll_count(0.0, 0.0), 0);
    }

    #[test]
    fn total_yield_scales_each_modifier_by_the_crop() {
        let crop = &CROPS[0];
        assert_eq!(total_yield(crop, 0.0, 0.0), 1.0);
        assert_eq!(total_yield(crop, 0.25, 0.25), 1.5);
        let half_scale = Crop {
            yield_scale: 0.5,
            ..*crop
        };
        assert_eq!(total_yield(&half_scale, 0.5, 0.0), 1.25);
    }

    #[test]
    fn every_crop_names_the_produce_a_mature_break_drops() {
        // The crop block's own loot table is state-gated (the recorded
        // `roll_loot` gap), so the port names the produce itself, exactly as
        // the mature state's table pool would.
        assert_eq!(
            crop_for_seed("minecraft:wheat_seeds").unwrap().produce,
            "minecraft:wheat"
        );
        assert_eq!(
            crop_for_seed("minecraft:carrot").unwrap().produce,
            "minecraft:carrot"
        );
        assert_eq!(
            crop_for_seed("minecraft:potato").unwrap().produce,
            "minecraft:potato"
        );
        assert_eq!(
            crop_for_seed("minecraft:beetroot_seeds").unwrap().produce,
            "minecraft:beetroot"
        );
        // Carrots and potatoes plant the item they yield, so only the block
        // and the produce differ for those two; the seed is the produce.
        assert_eq!(
            crop_for_seed("minecraft:carrot").unwrap().seeds,
            &["minecraft:carrot"]
        );
    }

    #[test]
    fn the_hopper_predicate_accepts_only_hopper_pots() {
        assert!(is_hopper_pot("botanypots:terracotta_hopper_botany_pot"));
        assert!(is_hopper_pot(
            "botanypots:white_terracotta_hopper_botany_pot"
        ));
        assert!(!is_hopper_pot("botanypots:terracotta_botany_pot"));
        assert!(!is_hopper_pot("botanypots:terracotta_waxed_botany_pot"));
        assert!(!is_hopper_pot("othermod:terracotta_hopper_botany_pot"));
        // A hopper pot is still a pot, so the readout answers on it.
        assert!(is_pot("botanypots:terracotta_hopper_botany_pot"));
    }

    #[test]
    fn the_waxed_predicate_accepts_only_waxed_pots() {
        assert!(is_waxed_pot("botanypots:terracotta_waxed_botany_pot"));
        assert!(is_waxed_pot("botanypots:white_terracotta_waxed_botany_pot"));
        assert!(!is_waxed_pot("botanypots:terracotta_botany_pot"));
        assert!(!is_waxed_pot("botanypots:terracotta_hopper_botany_pot"));
        assert!(!is_waxed_pot("othermod:terracotta_waxed_botany_pot"));
        // A waxed pot is still a pot, so the readout answers on it.
        assert!(is_pot("botanypots:terracotta_waxed_botany_pot"));
    }

    #[test]
    fn the_hopper_pot_has_fifteen_slots_and_twelve_of_storage() {
        assert_eq!(BASIC_SLOT_COUNT, 2, "the basic pot's soil and seed");
        assert_eq!(SLOT_COUNT, 15, "upstream's AbstractBotanyPotBlockEntity");
        assert_eq!([SOIL_SLOT, SEED_SLOT, TOOL_SLOT], [0, 1, 2]);
        assert_eq!(
            storage_slots().collect::<Vec<_>>(),
            (3..15).collect::<Vec<_>>(),
            "STORAGE_SLOTS is IntStream.range(3, SLOT_COUNT)"
        );
        assert_eq!(storage_slots().len(), 12, "a 4x3 grid");
    }

    #[test]
    fn a_drop_merges_into_a_matching_slot_it_reaches_before_an_empty_one() {
        // `IGameplayHelper.addItem` is one pass in slot order: a matching slot it
        // reaches first is topped up, and the first empty slot it reaches takes the
        // rest. Slots after the drop is placed are never touched.
        let slots = [
            Held::Blocked,
            Held::Merge { count: 60 },
            Held::Empty,
            Held::Empty,
        ];
        let plan = plan_insert(&slots, 8, 64);
        assert_eq!(
            plan.into,
            vec![(1, 4), (2, 4)],
            "4 top up slot 1 to 64, then 4 go into the next empty slot"
        );
        assert_eq!(plan.left, 0);
    }

    #[test]
    fn an_empty_slot_before_a_matching_one_takes_the_whole_drop() {
        // Upstream's single pass, not a merge-everywhere-first rule: the first empty
        // slot wins even when a later slot holds the same item.
        let plan = plan_insert(&[Held::Empty, Held::Merge { count: 60 }], 8, 64);
        assert_eq!(plan.into, vec![(0, 8)]);
        assert_eq!(plan.left, 0);
    }

    #[test]
    fn a_blocked_slot_is_skipped_and_a_full_storage_leaves_the_remainder() {
        let slots = [Held::Blocked, Held::Merge { count: 64 }, Held::Empty];
        let plan = plan_insert(&slots, 65, 64);
        assert_eq!(plan.into, vec![(2, 64)]);
        assert_eq!(
            plan.left, 1,
            "the remainder is what the caller pops at the pot"
        );
    }

    #[test]
    fn nothing_moves_without_room_or_a_drop() {
        assert_eq!(
            plan_insert(&[Held::Empty], 0, 64),
            Insertion {
                into: Vec::new(),
                left: 0
            }
        );
        assert_eq!(
            plan_insert(&[Held::Empty], 5, 0),
            Insertion {
                into: Vec::new(),
                left: 5
            },
            "an item with no stack limit takes nothing"
        );
        assert_eq!(
            plan_insert(&[], 5, 64),
            Insertion {
                into: Vec::new(),
                left: 5
            }
        );
    }

    #[test]
    fn the_comparator_signal_is_fourteen_steps_of_progress_and_fifteen_when_ready() {
        // `BotanyPotBlockEntity.updateComparatorLevel`: 15 once ready, else
        // `Mth.ceil(14f * growth / required)`, and 0 with no crop.
        assert_eq!(comparator_signal(0, 1200, false), 0);
        assert_eq!(comparator_signal(1, 1200, false), 1, "ceil(14/1200)");
        assert_eq!(comparator_signal(600, 1200, false), 7, "exactly half");
        assert_eq!(
            comparator_signal(601, 1200, false),
            8,
            "just over half rounds up"
        );
        assert_eq!(
            comparator_signal(1200, 1200, false),
            14,
            "at required but not flagged ready is still the scaled value"
        );
        assert_eq!(
            comparator_signal(1200, 1200, true),
            15,
            "ready is always 15"
        );
        assert_eq!(comparator_signal(0, 0, false), 0, "no crop reads 0");
        assert_eq!(comparator_signal(5000, 1200, false), 15, "clamped to 15");
    }

    /// The new soil of the interaction `held` on `soil` matches, if any.
    fn soil_after(
        held: &str,
        held_tag: &dyn Fn(&str) -> bool,
        soil: &str,
        soil_tag: &dyn Fn(&str) -> bool,
    ) -> Option<&'static str> {
        pot_interaction(held, held_tag, soil, soil_tag).map(|rule| rule.new_soil)
    }

    #[test]
    fn the_six_carried_pot_interactions_swap_the_soil_they_name() {
        let hoes = |tag: &str| tag == "minecraft:hoes";
        let shovels = |tag: &str| tag == "minecraft:shovels";
        let no_tags = |_: &str| false;
        let hoe = "minecraft:wooden_hoe";
        let shovel = "minecraft:iron_shovel";
        let dirt = "minecraft:dirt";
        let path = "minecraft:dirt_path";
        // Hoe: dirt -> farmland, coarse dirt and rooted dirt -> dirt.
        let tilled = soil_after(hoe, &hoes, dirt, &no_tags);
        assert_eq!(tilled, Some("minecraft:farmland"));
        let tilled = soil_after(hoe, &hoes, "minecraft:coarse_dirt", &no_tags);
        assert_eq!(tilled, Some(dirt));
        let rooted = pot_interaction(hoe, &hoes, "minecraft:rooted_dirt", &no_tags);
        assert_eq!(rooted.map(|rule| rule.new_soil), Some(dirt));
        let extra = rooted.map(|rule| rule.extra_drops);
        assert_eq!(extra, Some(&["minecraft:hanging_roots"][..]));
        // Shovel: the dirt-family blocks flatten to a path.
        let flattened = soil_after(shovel, &shovels, dirt, &no_tags);
        assert_eq!(flattened, Some(path));
        let grass = soil_after(shovel, &shovels, "minecraft:grass_block", &no_tags);
        assert_eq!(grass, Some(path));
        // Buckets: lava in hand on a water soil makes stone, and the reverse
        // makes obsidian.
        let water = "minecraft:water_bucket";
        let lava = "minecraft:lava_bucket";
        let stone = soil_after(lava, &no_tags, water, &no_tags);
        assert_eq!(stone, Some("minecraft:stone"));
        let obsidian = soil_after(water, &no_tags, lava, &no_tags);
        assert_eq!(obsidian, Some("minecraft:obsidian"));
        // Neither a stick nor a mismatched soil does anything.
        let stick = soil_after("minecraft:stick", &no_tags, dirt, &no_tags);
        assert_eq!(stick, None);
        let sand = soil_after(hoe, &hoes, "minecraft:sand", &no_tags);
        assert_eq!(sand, None);
        let farmland = soil_after(hoe, &hoes, "minecraft:farmland", &no_tags);
        assert_eq!(farmland, None);
    }

    #[test]
    fn the_eleven_dirt_flowers_grow_on_dirt_at_their_default_grow_time() {
        // The jar's flower crop files are the bare
        // {"block":"minecraft:<flower>"} shape: no soil (the default
        // #botanypots:soil/dirt tag), no input (the seed derives from the block
        // item) and no grow_time/yield override (BasicCrop's defaults: 1200
        // ticks, yield 1). 26.3's flowers each have a single state (no age
        // property), so the harvest state is the block. The wither rose is the
        // twelfth flower file and names a soil of its own (the next test).
        for flower in [
            "allium",
            "azure_bluet",
            "blue_orchid",
            "cornflower",
            "lily_of_the_valley",
            "orange_tulip",
            "oxeye_daisy",
            "pink_tulip",
            "poppy",
            "red_tulip",
            "white_tulip",
        ] {
            let id = format!("minecraft:{flower}");
            let crop = crop_for_seed(&id).unwrap_or_else(|| panic!("the jar's {id} crop"));
            assert_eq!(crop.block, id.as_str(), "{flower}: the block is its own");
            assert_eq!(
                crop.produce,
                id.as_str(),
                "{flower}: a mature break gives it"
            );
            assert_eq!(crop.mature_age, 0, "{flower}: 26.3 has a single state");
            assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "{flower}: no grow_time");
            assert_eq!(
                crop.soil,
                Soil::Tag(DEFAULT_SOIL_TAG),
                "{flower}: the default dirt tag"
            );
            assert_eq!(crop.seeds.len(), 1, "{flower}: one input");
            assert_eq!(crop.seeds[0], id.as_str(), "{flower}: the seed is itself");
            assert_eq!(crop.drops, None, "{flower}: no drops override");
            assert_eq!(crop.base_yield, 1.0);
            assert_eq!(crop.yield_scale, 1.0);
            let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
            let stone = |tag: &str| tag == "minecraft:stone";
            assert!(crop.soil.accepts(&dirt), "{flower}: dirt is its soil");
            assert!(!crop.soil.accepts(&stone), "{flower}: stone is no soil");
            assert_eq!(
                required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
                1200,
                "{flower}: plain dirt adds no growth modifier"
            );
        }
    }

    #[test]
    fn wither_rose_grows_on_dirt_or_the_soul_sand_tag() {
        // wither_rose.json: block minecraft:wither_rose, soil a
        // bookshelf:either of #botanypots:soil/dirt and
        // #botanypots:soil/soul_sand, no input (the seed derives from the block
        // item) and no grow_time override. 26.3's wither rose has a single
        // state, so the harvest state is the block.
        let crop = crop_for_seed("minecraft:wither_rose").expect("the jar's wither rose crop");
        assert_eq!(crop.block, "minecraft:wither_rose");
        assert_eq!(crop.produce, "minecraft:wither_rose");
        assert_eq!(crop.mature_age, 0, "26.3's wither rose has a single state");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        match crop.soil {
            Soil::AnyOf(ingredients) => {
                assert_eq!(ingredients.len(), 2, "the either names two tags");
                assert!(ingredients.contains(&Soil::Tag(DEFAULT_SOIL_TAG)));
                assert!(ingredients.contains(&Soil::Tag("botanypots:soil/soul_sand")));
            }
            other => panic!("the wither rose's soil is the either soil, got {other:?}"),
        }
        let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
        let soul_sand = |tag: &str| tag == "botanypots:soil/soul_sand";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&dirt), "the either soil's first half");
        assert!(
            crop.soil.accepts(&soul_sand),
            "the either soil's second half"
        );
        assert!(!crop.soil.accepts(&stone), "stone is neither");
        for soil in ["minecraft:dirt", "minecraft:soul_sand"] {
            assert_eq!(
                required_growth_ticks(crop.grow_time, soil_growth_modifier(soil)),
                1200,
                "{soil} adds no growth modifier"
            );
        }
    }

    #[test]
    fn cave_vines_plant_glow_berries_and_top_up_their_state_gated_table() {
        // cave_vines.json: block minecraft:cave_vines, no input, no soil
        // override (the default dirt tag) and no grow_time. The pin maps the
        // block's item to minecraft:glow_berries (block_items.rs:52), so that
        // is the seed. The block's own table has one pool gated on
        // match_block {state: {berries: "true"}}, which roll_loot cannot see
        // (the recorded block-state gap): the produce top-up supplies the
        // berries the state condition would have allowed.
        let crop = crop_for_seed("minecraft:glow_berries").expect("the jar's cave_vines crop");
        assert_eq!(crop.block, "minecraft:cave_vines");
        assert_eq!(crop.produce, "minecraft:glow_berries");
        assert_eq!(crop.drops, None, "no drops override");
        assert_eq!(harvest_table(crop), "minecraft:blocks/cave_vines");
        assert!(tops_up_produce(crop), "the berries pool is state-gated");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "no grow_time");
        assert_eq!(crop.soil, Soil::Tag(DEFAULT_SOIL_TAG));
    }

    #[test]
    fn twisting_and_weeping_vines_grow_on_nylium_or_the_nether_tag() {
        // twisting_vines.json / weeping_vines.json: block minecraft:<vine>, no
        // input (the seed derives from the block item), no grow_time, and a
        // soil that is the bookshelf:either of the vanilla block tag
        // #minecraft:nylium (the port declares its item tag) and
        // #botanypots:soil/nether.
        for vine in ["twisting_vines", "weeping_vines"] {
            let id = format!("minecraft:{vine}");
            let crop = crop_for_seed(&id).unwrap_or_else(|| panic!("the jar's {id} crop"));
            assert_eq!(crop.block, id.as_str(), "{vine}: the block is its own");
            assert_eq!(crop.produce, id.as_str(), "{vine}: a mature break gives it");
            assert_eq!(crop.drops, None, "{vine}: no drops override");
            assert_eq!(harvest_table(crop), format!("minecraft:blocks/{vine}"));
            assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "{vine}: no grow_time");
            match crop.soil {
                Soil::AnyOf(ingredients) => {
                    assert_eq!(ingredients.len(), 2, "{vine}: the either names two tags");
                    assert!(ingredients.contains(&Soil::Tag("minecraft:nylium")));
                    assert!(ingredients.contains(&Soil::Tag("botanypots:soil/nether")));
                }
                other => panic!("{vine}'s soil is the either soil, got {other:?}"),
            }
            let nylium = |tag: &str| tag == "minecraft:nylium";
            let nether = |tag: &str| tag == "botanypots:soil/nether";
            let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
            assert!(crop.soil.accepts(&nylium), "{vine}: nylium is its soil");
            assert!(crop.soil.accepts(&nether), "{vine}: the nether tag too");
            assert!(!crop.soil.accepts(&dirt), "{vine}: plain dirt is neither");
        }
    }

    #[test]
    fn glow_lichen_grows_on_the_moss_tag_and_rolls_its_carried_table() {
        // glow_lichen.json: block minecraft:glow_lichen, soil
        // #botanypots:soil/moss and a drops override naming the jar's own
        // botanypots:botanypots/minecraft/crop/glow_lichen table (a rolls=1
        // pool of one glow lichen), so nothing is topped up.
        let crop = crop_for_seed("minecraft:glow_lichen").expect("the jar's glow_lichen crop");
        assert_eq!(crop.block, "minecraft:glow_lichen");
        assert_eq!(crop.produce, "minecraft:glow_lichen");
        assert_eq!(
            crop.drops,
            Some("botanypots:botanypots/minecraft/crop/glow_lichen")
        );
        assert_eq!(
            harvest_table(crop),
            "botanypots:botanypots/minecraft/crop/glow_lichen"
        );
        assert!(!tops_up_produce(crop), "an explicit table is complete");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME);
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/moss"));
        let moss = |tag: &str| tag == "botanypots:soil/moss";
        let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
        assert!(crop.soil.accepts(&moss));
        assert!(
            !crop.soil.accepts(&dirt),
            "the moss tag is not the dirt tag"
        );
    }

    #[test]
    fn the_grass_and_fern_family_shares_its_carried_tables() {
        // short_grass.json / tall_grass.json and fern.json / large_fern.json:
        // bare block rows (no input, the seed is the block's item; no soil, the
        // default dirt tag; no grow_time) whose drops override is the jar's own
        // table — botanypots:botanypots/minecraft/crop/grass for the two
        // grasses and …/ferns for the two ferns. 26.3's short grass and ferns
        // have a single state and tall grass / large fern vary only on `half`,
        // so the harvest state is the block.
        for (seed, table) in [
            (
                "minecraft:short_grass",
                "botanypots:botanypots/minecraft/crop/grass",
            ),
            (
                "minecraft:tall_grass",
                "botanypots:botanypots/minecraft/crop/grass",
            ),
            (
                "minecraft:fern",
                "botanypots:botanypots/minecraft/crop/ferns",
            ),
            (
                "minecraft:large_fern",
                "botanypots:botanypots/minecraft/crop/ferns",
            ),
        ] {
            let crop = crop_for_seed(seed).unwrap_or_else(|| panic!("the jar's {seed} crop"));
            assert_eq!(crop.block, seed, "{seed}: the block is its own");
            assert_eq!(crop.produce, seed, "{seed}: a mature break gives it");
            assert_eq!(crop.mature_age, 0, "{seed}: no age property in 26.3");
            assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "{seed}: no grow_time");
            assert_eq!(
                crop.soil,
                Soil::Tag(DEFAULT_SOIL_TAG),
                "{seed}: the default dirt tag"
            );
            assert_eq!(crop.seeds, &[seed], "{seed}: one input, the block itself");
            assert_eq!(crop.drops, Some(table), "{seed}: the jar's own table");
            assert_eq!(harvest_table(crop), table, "{seed}: it rolls that table");
            assert!(
                !tops_up_produce(crop),
                "{seed}: an explicit table is complete as written"
            );
            assert_eq!(crop.base_yield, 1.0);
            assert_eq!(crop.yield_scale, 1.0);
            assert_eq!(
                required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
                1200,
                "{seed}: plain dirt adds no growth modifier"
            );
        }
    }

    #[test]
    fn seagrass_grows_on_the_water_tag_and_rolls_its_carried_table() {
        // seagrass.json: block minecraft:seagrass, soil #botanypots:soil/water
        // (the carried water-bucket family tag), a render_options offset (not
        // modelled: the pot draws no crop) and a drops override naming the
        // jar's botanypots:botanypots/minecraft/crop/seagrass table.
        let crop = crop_for_seed("minecraft:seagrass").expect("the jar's seagrass crop");
        assert_eq!(crop.block, "minecraft:seagrass");
        assert_eq!(crop.produce, "minecraft:seagrass");
        assert_eq!(crop.mature_age, 0, "26.3's seagrass has a single state");
        assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "no grow_time");
        assert_eq!(crop.soil, Soil::Tag("botanypots:soil/water"));
        assert_eq!(
            crop.drops,
            Some("botanypots:botanypots/minecraft/crop/seagrass")
        );
        assert_eq!(
            harvest_table(crop),
            "botanypots:botanypots/minecraft/crop/seagrass"
        );
        assert!(!tops_up_produce(crop), "an explicit table is complete");
        let water = |tag: &str| tag == "botanypots:soil/water";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(crop.soil.accepts(&water), "the water tag is its soil");
        assert!(!crop.soil.accepts(&stone), "stone is no soil");
        assert_eq!(
            required_growth_ticks(
                crop.grow_time,
                soil_growth_modifier("minecraft:water_bucket")
            ),
            1200,
            "a water bucket adds no growth modifier"
        );
    }

    #[test]
    fn the_tall_flowers_and_azalea_pair_grow_on_dirt_at_their_default_grow_time() {
        // lilac.json / peony.json / rose_bush.json / sunflower.json /
        // azalea.json / flowering_azalea.json: bare block rows (no input, the
        // seed is the block's item; no soil, the default #botanypots:soil/dirt
        // tag; no grow_time; no drops override), so each harvest rolls its own
        // block's table. The four tall flowers vary only on `half`, and their
        // 26.3 table's entry is gated on `half=lower`, which the SDK's roll
        // cannot pass (the recorded gap): produce tops the roll up. The two
        // azaleas have a single state and an unconditional table.
        for seed in [
            "minecraft:lilac",
            "minecraft:peony",
            "minecraft:rose_bush",
            "minecraft:sunflower",
            "minecraft:azalea",
            "minecraft:flowering_azalea",
        ] {
            let crop = crop_for_seed(seed).unwrap_or_else(|| panic!("the jar's {seed} crop"));
            assert_eq!(crop.block, seed, "{seed}: the block is its own");
            assert_eq!(crop.produce, seed, "{seed}: a mature break gives it");
            assert_eq!(crop.mature_age, 0, "{seed}: no age property in 26.3");
            assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "{seed}: no grow_time");
            assert_eq!(
                crop.soil,
                Soil::Tag(DEFAULT_SOIL_TAG),
                "{seed}: the default dirt tag"
            );
            assert_eq!(crop.seeds, &[seed], "{seed}: one input, the block itself");
            assert_eq!(crop.drops, None, "{seed}: no drops override");
            assert_eq!(
                harvest_table(crop),
                loot_table_of(seed),
                "{seed}: it rolls its own block table"
            );
            assert!(
                tops_up_produce(crop),
                "{seed}: the state-gated table is topped up with the produce"
            );
            assert_eq!(crop.base_yield, 1.0);
            assert_eq!(crop.yield_scale, 1.0);
            let dirt = |tag: &str| tag == DEFAULT_SOIL_TAG;
            let stone = |tag: &str| tag == "minecraft:stone";
            assert!(crop.soil.accepts(&dirt), "{seed}: dirt is its soil");
            assert!(!crop.soil.accepts(&stone), "{seed}: stone is no soil");
            assert_eq!(
                required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
                1200,
                "{seed}: plain dirt adds no growth modifier"
            );
        }
    }

    #[test]
    fn the_nether_roots_trio_grows_on_nylium_or_the_nether_tag_at_its_default_grow_time() {
        // crimson_roots.json / warped_roots.json / nether_sprouts.json: bare
        // block rows (block minecraft:<id>, no input so the seed is the block's
        // item, no grow_time, no drops override) whose soil is a
        // bookshelf:either of #minecraft:nylium and the carried
        // #botanypots:soil/nether. 26.3's three blocks have a single state (no
        // age property), so the harvest state is the block. The vanilla tag is
        // declared in this package's data: 26.3 ships only the BLOCK tag
        // #minecraft:nylium (crimson_nylium, warped_nylium), so the item tag of
        // the same name carries the same two members.
        for seed in [
            "minecraft:crimson_roots",
            "minecraft:warped_roots",
            "minecraft:nether_sprouts",
        ] {
            let crop = crop_for_seed(seed).unwrap_or_else(|| panic!("the jar's {seed} crop"));
            assert_eq!(crop.block, seed, "{seed}: the block is its own");
            assert_eq!(crop.produce, seed, "{seed}: a mature break gives it");
            assert_eq!(crop.mature_age, 0, "{seed}: no age property in 26.3");
            assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "{seed}: no grow_time");
            assert_eq!(
                crop.soil,
                Soil::AnyOf(&[
                    Soil::Tag("minecraft:nylium"),
                    Soil::Tag("botanypots:soil/nether"),
                ]),
                "{seed}: the nylium-or-nether either ingredient"
            );
            let nylium = |tag: &str| tag == "minecraft:nylium";
            let nether = |tag: &str| tag == "botanypots:soil/nether";
            let stone = |tag: &str| tag == "minecraft:stone";
            assert!(
                crop.soil.accepts(&nylium),
                "{seed}: nylium is the either's first half"
            );
            assert!(
                crop.soil.accepts(&nether),
                "{seed}: netherrack is the either's second half"
            );
            assert!(!crop.soil.accepts(&stone), "{seed}: stone is neither");
            assert_eq!(crop.seeds, &[seed], "{seed}: one input, the block itself");
            assert_eq!(crop.drops, None, "{seed}: no drops override");
            assert_eq!(
                harvest_table(crop),
                loot_table_of(seed),
                "{seed}: it rolls its own block table"
            );
            assert!(
                tops_up_produce(crop),
                "{seed}: the produce tops the roll up"
            );
            assert_eq!(crop.base_yield, 1.0);
            assert_eq!(crop.yield_scale, 1.0);
            assert_eq!(
                required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:netherrack")),
                1200,
                "{seed}: netherrack adds no growth modifier"
            );
        }
    }

    #[test]
    fn the_moss_and_dripleaf_family_grows_on_its_soils_at_its_default_grow_time() {
        // moss_block.json names #botanypots:soil/moss; pink_petals.json,
        // spore_blossom.json, small_dripleaf.json and big_dripleaf.json are bare
        // block rows on the default dirt tag (no input, so the seed is the
        // block's item; no grow_time; no drops override; the spore blossom's
        // render_options is renderer-only and this port draws no crop). 26.3's
        // five blocks have no age property, so the harvest state is the block.
        for (seed, soil) in [
            ("minecraft:moss_block", Soil::Tag("botanypots:soil/moss")),
            ("minecraft:pink_petals", Soil::Tag(DEFAULT_SOIL_TAG)),
            ("minecraft:spore_blossom", Soil::Tag(DEFAULT_SOIL_TAG)),
            ("minecraft:small_dripleaf", Soil::Tag(DEFAULT_SOIL_TAG)),
            ("minecraft:big_dripleaf", Soil::Tag(DEFAULT_SOIL_TAG)),
        ] {
            let crop = crop_for_seed(seed).unwrap_or_else(|| panic!("the jar's {seed} crop"));
            assert_eq!(crop.block, seed, "{seed}: the block is its own");
            assert_eq!(crop.produce, seed, "{seed}: a mature break gives it");
            assert_eq!(crop.mature_age, 0, "{seed}: no age property in 26.3");
            assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "{seed}: no grow_time");
            assert_eq!(crop.soil, soil, "{seed}: its data file's soil ingredient");
            assert_eq!(crop.seeds, &[seed], "{seed}: one input, the block itself");
            assert_eq!(crop.drops, None, "{seed}: no drops override");
            assert_eq!(
                harvest_table(crop),
                loot_table_of(seed),
                "{seed}: it rolls its own block table"
            );
            assert!(
                tops_up_produce(crop),
                "{seed}: the produce tops the roll up"
            );
            assert_eq!(crop.base_yield, 1.0);
            assert_eq!(crop.yield_scale, 1.0);
            assert_eq!(
                required_growth_ticks(crop.grow_time, soil_growth_modifier("minecraft:dirt")),
                1200,
                "{seed}: plain dirt adds no growth modifier"
            );
        }
        // The carried tags behind those soils: the moss tag holds dirt, stone
        // and #c:stones (never sand), and the dirt tag holds dirt (never stone).
        let moss_tag = |tag: &str| tag == "botanypots:soil/moss";
        let dirt_tag = |tag: &str| tag == DEFAULT_SOIL_TAG;
        let sand = |tag: &str| tag == "minecraft:sand";
        let stone = |tag: &str| tag == "minecraft:stone";
        let moss = crop_for_seed("minecraft:moss_block").expect("moss_block");
        assert!(
            moss.soil.accepts(&moss_tag),
            "moss_block: the moss tag is its soil"
        );
        assert!(
            !moss.soil.accepts(&sand),
            "moss_block: sand is not in the moss tag"
        );
        for seed in [
            "minecraft:pink_petals",
            "minecraft:spore_blossom",
            "minecraft:small_dripleaf",
            "minecraft:big_dripleaf",
        ] {
            let crop = crop_for_seed(seed).expect("a dirt-tag crop");
            assert!(crop.soil.accepts(&dirt_tag), "{seed}: dirt is its soil");
            assert!(
                !crop.soil.accepts(&stone),
                "{seed}: stone is not in the dirt tag"
            );
        }
    }

    #[test]
    fn the_remaining_four_crops_grow_on_their_soils_at_their_default_grow_time() {
        // The last four minecraft-namespace crop files: bamboo.json (a bare
        // block row, the default dirt tag), chorus_flower.json (the end tag
        // and a drops override naming its carried table), pitcher_plant.json
        // (the default dirt tag, input a list of the flower or the pod) and
        // sea_pickle.json (the water tag, a render-only offset).
        for (seed, soil, mature_age) in [
            ("minecraft:bamboo", Soil::Tag(DEFAULT_SOIL_TAG), 1),
            (
                "minecraft:chorus_flower",
                Soil::Tag("botanypots:soil/end"),
                5,
            ),
            ("minecraft:pitcher_plant", Soil::Tag(DEFAULT_SOIL_TAG), 0),
            (
                "minecraft:sea_pickle",
                Soil::Tag("botanypots:soil/water"),
                0,
            ),
        ] {
            let crop = crop_for_seed(seed).unwrap_or_else(|| panic!("the jar's {seed} crop"));
            assert_eq!(crop.block, seed, "{seed}: the block is its own");
            assert_eq!(crop.mature_age, mature_age, "{seed}: its blockstate's age");
            assert_eq!(crop.grow_time, DEFAULT_GROW_TIME, "{seed}: no grow_time");
            assert_eq!(crop.soil, soil, "{seed}: its data file's soil ingredient");
            assert_eq!(crop.base_yield, 1.0);
            assert_eq!(crop.yield_scale, 1.0);
        }
        // bamboo: the seed is the block's item and its table drops one bamboo.
        let bamboo = crop_for_seed("minecraft:bamboo").expect("bamboo");
        assert_eq!(bamboo.seeds, &["minecraft:bamboo"]);
        assert_eq!(bamboo.produce, "minecraft:bamboo");
        assert_eq!(bamboo.drops, None);
        assert!(tops_up_produce(bamboo));
        // pitcher_plant: the input is a LIST, so the pod plants it too.
        let pitcher =
            crop_for_seed("minecraft:pitcher_pod").expect("the pod plants the pitcher plant");
        assert_eq!(
            pitcher.seeds,
            &["minecraft:pitcher_plant", "minecraft:pitcher_pod"]
        );
        assert_eq!(pitcher.block, "minecraft:pitcher_plant");
        assert_eq!(pitcher.produce, "minecraft:pitcher_plant");
        // chorus_flower: the drops override is its carried table, so no
        // produce top-up (the table is complete as written).
        let chorus = crop_for_seed("minecraft:chorus_flower").expect("chorus_flower");
        assert_eq!(
            chorus.drops,
            Some("botanypots:botanypots/minecraft/crop/chorus_flower")
        );
        assert_eq!(
            harvest_table(chorus),
            "botanypots:botanypots/minecraft/crop/chorus_flower"
        );
        assert!(!tops_up_produce(chorus));
        // The tags behind those soils: end holds end_stone (never stone), and
        // water holds the bucket family.
        let end_tag = |tag: &str| tag == "botanypots:soil/end";
        let water_tag = |tag: &str| tag == "botanypots:soil/water";
        let stone = |tag: &str| tag == "minecraft:stone";
        assert!(chorus.soil.accepts(&end_tag));
        assert!(!chorus.soil.accepts(&stone));
        let pickle = crop_for_seed("minecraft:sea_pickle").expect("sea_pickle");
        assert!(pickle.soil.accepts(&water_tag));
        assert_eq!(CROPS.len(), 73, "every minecraft crop file has a row");
    }
}
