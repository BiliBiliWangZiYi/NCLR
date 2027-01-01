//! Pure domain rules for Luminax (zero Horizon types; unit-tested in `tests/logic`).
//!
//! Mirrors `com.satherov.luminax.content.{BlockSet, LuminaxRegistry}` from Luminax 1.3.1.

/// Mod identifier used in Horizon namespaces.
pub const MOD_ID: &str = "luminax";

/// Total number of dye color families.
pub const COLOR_COUNT: usize = 16;

/// Total number of shape variants per brightness tier.
pub const KIND_COUNT: usize = 6;

/// Total number of Luminax blocks (16 colors × 2 brightness tiers × 6 shapes).
pub const TOTAL_BLOCKS: usize = COLOR_COUNT * 2 * KIND_COUNT;

/// Light emission for standard (bright) Luminax blocks.
pub const BRIGHT_LIGHT_LEVEL: u8 = 15;

/// Light emission for dim Luminax blocks (visual unshaded fullbright only).
pub const DIM_LIGHT_LEVEL: u8 = 0;

/// Button press duration in game ticks (matches `new ButtonBlock(BlockSetType.STONE, 20, ...)`).
pub const BUTTON_TICKS_TO_STAY_PRESSED: u32 = 20;

/// Exact color registration order from `LuminaxRegistry`.
pub const COLORS: [&str; COLOR_COUNT] = [
    "white",
    "light_gray",
    "gray",
    "black",
    "brown",
    "red",
    "orange",
    "yellow",
    "lime",
    "green",
    "cyan",
    "light_blue",
    "blue",
    "purple",
    "magenta",
    "pink",
];

/// Block shape variants registered by each `BlockSet`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockKind {
    Block,
    Stairs,
    Slab,
    Wall,
    PressurePlate,
    Button,
}

impl BlockKind {
    /// All six block kinds in `BlockSet` registration order.
    pub const ALL: [BlockKind; KIND_COUNT] = [
        BlockKind::Block,
        BlockKind::Stairs,
        BlockKind::Slab,
        BlockKind::Wall,
        BlockKind::PressurePlate,
        BlockKind::Button,
    ];

    /// Identifier suffix (`{prefix}{color}_luminax_{suffix}`).
    pub const fn suffix(self) -> &'static str {
        match self {
            BlockKind::Block => "block",
            BlockKind::Stairs => "stairs",
            BlockKind::Slab => "slab",
            BlockKind::Wall => "wall",
            BlockKind::PressurePlate => "pressure_plate",
            BlockKind::Button => "button",
        }
    }

    /// Parse an identifier suffix back to a [`BlockKind`].
    pub fn from_suffix(s: &str) -> Option<Self> {
        match s {
            "block" => Some(BlockKind::Block),
            "stairs" => Some(BlockKind::Stairs),
            "slab" => Some(BlockKind::Slab),
            "wall" => Some(BlockKind::Wall),
            "pressure_plate" => Some(BlockKind::PressurePlate),
            "button" => Some(BlockKind::Button),
            _ => None,
        }
    }

    /// Vanilla block template copied via `BlockBehaviour.Properties.ofFullCopy(...)`.
    pub const fn vanilla_template(self) -> &'static str {
        match self {
            BlockKind::Block => "minecraft:stone",
            BlockKind::Stairs => "minecraft:stone_stairs",
            BlockKind::Slab => "minecraft:stone_slab",
            BlockKind::Wall => "minecraft:stone_brick_wall",
            BlockKind::PressurePlate => "minecraft:stone_pressure_plate",
            BlockKind::Button => "minecraft:stone_button",
        }
    }

    /// Whether upstream puts this kind in `minecraft:mineable/pickaxe`.
    ///
    /// Upstream `LuminaxBlockTagProvider` tags blocks, slabs, stairs, walls, and pressure
    /// plates as pickaxe-mineable, leaving buttons untagged.
    pub const fn is_pickaxe_mineable(self) -> bool {
        !matches!(self, BlockKind::Button)
    }

    /// Vanilla block/item family tag, if any.
    pub const fn vanilla_family_tag(self) -> Option<&'static str> {
        match self {
            BlockKind::Block | BlockKind::PressurePlate => None,
            BlockKind::Stairs => Some("minecraft:stairs"),
            BlockKind::Slab => Some("minecraft:slabs"),
            BlockKind::Wall => Some("minecraft:walls"),
            BlockKind::Button => Some("minecraft:buttons"),
        }
    }

    /// Output count when crafted from its parent Luminax block.
    pub const fn recipe_output_count(self) -> u8 {
        match self {
            BlockKind::Block => 4,
            BlockKind::Stairs => 4,
            BlockKind::Slab => 6,
            BlockKind::Wall => 6,
            BlockKind::PressurePlate => 1,
            BlockKind::Button => 1,
        }
    }

    /// Mod tag path (`luminax:<path>`) for a given brightness tier.
    pub const fn mod_tag_path(self, dim: bool) -> &'static str {
        match (self, dim) {
            (BlockKind::Block, false) => "luminax:blocks",
            (BlockKind::Block, true) => "luminax:dim_blocks",
            (BlockKind::Stairs, false) => "luminax:stairs",
            (BlockKind::Stairs, true) => "luminax:dim_stairs",
            (BlockKind::Slab, false) => "luminax:slabs",
            (BlockKind::Slab, true) => "luminax:dim_slabs",
            (BlockKind::Wall, false) => "luminax:walls",
            (BlockKind::Wall, true) => "luminax:dim_walls",
            (BlockKind::PressurePlate, false) => "luminax:pressure_plates",
            (BlockKind::PressurePlate, true) => "luminax:dim_pressure_plates",
            (BlockKind::Button, false) => "luminax:buttons",
            (BlockKind::Button, true) => "luminax:dim_buttons",
        }
    }
}

/// One registered Luminax block entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LuminaxBlock {
    pub color: &'static str,
    pub kind: BlockKind,
    pub dim: bool,
}

impl LuminaxBlock {
    /// Unqualified path, e.g. `white_luminax_block` or `dim_cyan_luminax_slab`.
    pub fn path(self) -> String {
        if self.dim {
            format!("dim_{}_luminax_{}", self.color, self.kind.suffix())
        } else {
            format!("{}_luminax_{}", self.color, self.kind.suffix())
        }
    }

    /// Namespaced identifier, e.g. `luminax:white_luminax_block`.
    pub fn full_id(self) -> String {
        format!("{MOD_ID}:{}", self.path())
    }

    /// Server/world light level emitted by this block (`15` for bright, `0` for dim).
    pub const fn light_level(self) -> u8 {
        if self.dim { DIM_LIGHT_LEVEL } else { BRIGHT_LIGHT_LEVEL }
    }

    /// All Luminax models use `no_shade_*` with `neoforge_data` fullbright light.
    pub const fn has_fullbright_model(self) -> bool {
        true
    }

    /// Vanilla template block copied by this entry.
    pub const fn template(self) -> &'static str {
        self.kind.vanilla_template()
    }

    /// Primary dye tag used to craft or re-tint this block's color.
    pub fn dye_tag(self) -> String {
        format!("#c:dyes/{}", self.color)
    }

    /// Button activation ticks if this block is a button.
    pub const fn button_ticks(self) -> Option<u32> {
        match self.kind {
            BlockKind::Button => Some(BUTTON_TICKS_TO_STAY_PRESSED),
            _ => None,
        }
    }

    /// The `luminax:*` tag containing this block.
    pub const fn mod_tag(self) -> &'static str {
        self.kind.mod_tag_path(self.dim)
    }
}

/// Returns all 192 Luminax blocks in exact `LuminaxRegistry` / `BlockSet` registration order.
pub fn all_blocks() -> Vec<LuminaxBlock> {
    let mut out = Vec::with_capacity(TOTAL_BLOCKS);
    for color in COLORS {
        for dim in [false, true] {
            for kind in BlockKind::ALL {
                out.push(LuminaxBlock { color, kind, dim });
            }
        }
    }
    out
}

/// Validates a lowercase Horizon namespace/path identifier.
pub fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-' | b'.' | b':')
        })
}

/// Returns the canonical static color name if `color` is one of the 16 dye colors.
pub fn canonical_color(color: &str) -> Option<&'static str> {
    let lower = color.to_ascii_lowercase();
    COLORS.into_iter().find(|&c| c == lower)
}

/// Parses either `luminax:<path>` or bare `<path>` into a [`LuminaxBlock`].
pub fn parse_block_id(input: &str) -> Option<LuminaxBlock> {
    let path = input.strip_prefix("luminax:").unwrap_or(input);
    let (dim, rest) = match path.strip_prefix("dim_") {
        Some(r) => (true, r),
        None => (false, path),
    };
    let (color_str, suffix) = rest.split_once("_luminax_")?;
    let color = canonical_color(color_str)?;
    let kind = BlockKind::from_suffix(suffix)?;
    Some(LuminaxBlock { color, kind, dim })
}

/// Resolves Luminax's re-tint recipe: 8 full Luminax blocks of one brightness tier around 1 dye
/// yield 8 full Luminax blocks of the dye's color in the same brightness tier.
pub fn tinted_target(input_block: &str, dye_color: &str) -> Option<LuminaxBlock> {
    let src = parse_block_id(input_block)?;
    if src.kind != BlockKind::Block {
        return None;
    }
    let color = canonical_color(dye_color)?;
    Some(LuminaxBlock {
        color,
        kind: BlockKind::Block,
        dim: src.dim,
    })
}

/// Summary statistics for a `/luminax info` report.
pub fn info_summary(registered_count: usize) -> String {
    format!(
        "Luminax 1.3.1 ({MOD_ID}): {TOTAL_BLOCKS} blocks ({COLOR_COUNT} colors x 2 tiers x {KIND_COUNT} shapes), bright_light={BRIGHT_LIGHT_LEVEL}, dim_light={DIM_LIGHT_LEVEL}, loaded={registered_count}/{TOTAL_BLOCKS}"
    )
}

/// Lists all block IDs for a given color (12 entries: 6 bright + 6 dim).
pub fn list_color_blocks(color: &str) -> Option<Vec<String>> {
    let c = canonical_color(color)?;
    let mut ids = Vec::with_capacity(KIND_COUNT * 2);
    for dim in [false, true] {
        for kind in BlockKind::ALL {
            ids.push(LuminaxBlock { color: c, kind, dim }.full_id());
        }
    }
    Some(ids)
}

/// Formats detailed info for a single block, including whether the host reports it registered.
pub fn format_block_info(block: LuminaxBlock, host_registered: bool) -> String {
    let pickaxe = if block.kind.is_pickaxe_mineable() { "yes" } else { "no" };
    let status = if host_registered { "registered" } else { "missing" };
    format!(
        "{} [{}] template={} light={} fullbright_model={} pickaxe={} tag={}",
        block.full_id(),
        status,
        block.template(),
        block.light_level(),
        block.has_fullbright_model(),
        pickaxe,
        block.mod_tag(),
    )
}

/// Parsed `/luminax` command forms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuminaxCommand {
    Info,
    ListAll,
    ListColor(String),
    Block(String),
}

/// Parses command literals and optional word argument into a [`LuminaxCommand`].
pub fn parse_command(literals: &[&str], arg: Option<&str>) -> Option<LuminaxCommand> {
    match literals {
        ["luminax", "info"] => Some(LuminaxCommand::Info),
        ["luminax", "list"] => match arg {
            Some(color) => Some(LuminaxCommand::ListColor(color.to_string())),
            None => Some(LuminaxCommand::ListAll),
        },
        ["luminax", "block"] => arg.map(|id| LuminaxCommand::Block(id.to_string())),
        _ => None,
    }
}
