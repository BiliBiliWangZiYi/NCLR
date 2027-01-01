use super::*;
pub fn limit(s: &ItemStack, base: u32) -> u32 {
    match s
        .components()
        .and_then(|c| c.as_nbt().get(&"minecraft:max_damage".into()))
    {
        Some(Tag::Int(n)) if *n > 0 => *n as u32,
        _ => base,
    }
}
use crate::tools;
pub const BINDINGS: [&str; 3] = [
    "civilization:fiber_cord",
    "civilization:rawhide_strip",
    "civilization:sinew",
];
pub const HANDLES: [&str; 3] = [
    "minecraft:stick",
    "civilization:hardened_handle",
    "civilization:sleeved_handle",
];
pub const GLUES: [&str; 6] = [
    "civilization:bone_glue",
    "civilization:hide_glue",
    "civilization:waterproof_glue",
    "civilization:resin_glue",
    "civilization:birch_tar",
    "civilization:bitumen",
];
pub const HEADS: [(&str, &str); 7] = [
    ("civilization:flint_blade", "civilization:flint_knife"),
    ("civilization:obsidian_blade", "civilization:obsidian_knife"),
    ("civilization:flint_spearhead", "civilization:flint_spear"),
    (
        "civilization:obsidian_spearhead",
        "civilization:obsidian_spear",
    ),
    (
        "civilization:flint_axe_head",
        "civilization:flint_crude_axe",
    ),
    (
        "civilization:obsidian_axe_head",
        "civilization:obsidian_crude_axe",
    ),
    (
        "civilization:basalt_axe_head",
        "civilization:basalt_crude_axe",
    ),
];
const BIND: &str = "civilization:binding";
const HANDLE: &str = "civilization:handle";
const GLUE: &str = "civilization:adhesive";
const QUALITY: &str = "civilization:quality";
const DRY: &str = "civilization:dry";
pub fn mark(s: &mut ItemStack, multiplier: f32) {
    let _ = patch(s, [(QUALITY, Tag::Int((multiplier * 100.) as i32))]);
}

struct Recipe {
    head: ItemKey,
    result: ItemKey,
    base: u32,
    ties: [ItemKey; 3],
    handles: [ItemKey; 3],
    glues: [ItemKey; 6],
}
pub fn register(r: &mut dyn Registrar) {
    for (head, result) in HEADS {
        let recipe = Recipe {
            head: r.item_key(head),
            result: r.item_key(result),
            base: tools::tool_durability(result),
            ties: BINDINGS.map(|id| r.item_key(id)),
            handles: HANDLES.map(|id| r.item_key(id)),
            glues: GLUES.map(|id| r.item_key(id)),
        };
        r.item_part(recipe.result, Joint);
        r.register_crafting_recipe_serializer(result, recipe);
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct JointSpec {
    quality: i32,
    binding: usize,
    handle: usize,
    glue: Option<usize>,
}
impl JointSpec {
    fn read(s: &ItemStack) -> Option<Self> {
        let binding = int(s, BIND)? as usize;
        let handle = int(s, HANDLE)? as usize;
        let glue = usize::try_from(int(s, GLUE)?).ok();
        BINDINGS.get(binding)?;
        HANDLES.get(handle)?;
        if let Some(i) = glue {
            GLUES.get(i)?;
        }
        Some(Self {
            quality: int(s, QUALITY)?.clamp(75, 125),
            binding,
            handle,
            glue,
        })
    }
    fn durability(self, base: u32, dry: bool) -> i32 {
        let tie = match self.binding {
            1 if dry => 1.35,
            2 => 1.60,
            _ => 1.0,
        };
        let grip = [1., 1.12, 1.25][self.handle];
        let bond = if self.glue.is_some() { 1.15 } else { 1. };
        (base as f32 * self.quality as f32 / 100. * tie * grip * bond).round() as i32
    }
    fn sealed(self) -> bool {
        matches!(self.glue, Some(2..=5))
    }
    fn wet_wear(self, roll: i32) -> i32 {
        if self.sealed() {
            return 0;
        }
        let extra = if self.glue.is_some() { 2 } else { 1 };
        if self.binding == 2 {
            (extra + roll.rem_euclid(2)) / 2
        } else {
            extra
        }
    }
    fn apply(self, s: &mut ItemStack, base: u32, dry: bool) -> Option<()> {
        patch(
            s,
            [
                (QUALITY, Tag::Int(self.quality)),
                (BIND, Tag::Int(self.binding as i32)),
                (HANDLE, Tag::Int(self.handle as i32)),
                (GLUE, Tag::Int(self.glue.map_or(-1, |i| i as i32))),
                (DRY, Tag::Int(if dry { 60 } else { 0 })),
            ],
        )?;
        let Tag::Compound(patch) =
            Tag::compound([("minecraft:max_damage", Tag::Int(self.durability(base, dry)))])
        else {
            return None;
        };
        s.apply_components(&patch).ok()
    }
}
impl Recipe {
    fn read(&self, grid: &CraftingGrid) -> Option<JointSpec> {
        let (mut quality, mut binding, mut handle, mut glue) = (None, None, None, None);
        for s in grid.cells.iter().flatten() {
            let key = s.item();
            if key == self.head && quality.is_none() {
                quality = Some(int(s, QUALITY).unwrap_or(100).clamp(75, 125));
            } else if let Some(i) = self.ties.iter().position(|k| *k == key)
                && binding.is_none()
            {
                binding = Some(i);
            } else if let Some(i) = self.handles.iter().position(|k| *k == key)
                && handle.is_none()
            {
                handle = Some(i);
            } else if let Some(i) = self.glues.iter().position(|k| *k == key)
                && glue.is_none()
            {
                glue = Some(i);
            } else {
                return None;
            }
        }
        Some(JointSpec {
            quality: quality?,
            binding: binding?,
            handle: handle?,
            glue,
        })
    }
}
impl CraftingRecipeKind for Recipe {
    type Value = u8;
    fn codec(&self) -> Option<CraftingRecipeCodec<u8>> {
        Some(CraftingRecipeCodec::wire())
    }
    fn decode(&self, _: &str) -> Result<u8, String> {
        Ok(1)
    }
    fn write(&self, _: &u8) -> Result<String, String> {
        Ok("{}".into())
    }
    fn matches(&self, _: &u8, grid: CraftingGrid) -> bool {
        self.read(&grid).is_some()
    }
    fn assemble(&self, _: &u8, grid: CraftingGrid) -> Option<ItemStack> {
        let spec = self.read(&grid)?;
        let mut s = ItemStack::of(self.result);
        spec.apply(&mut s, self.base, spec.binding != 1)?;
        Some(s)
    }
}
struct Joint;
#[mod_api::horizon_part]
impl ItemPart for Joint {
    fn damage_item(&self, h: &mut dyn ServerHost, e: &mut DamageItemEvent) -> Flow {
        if let Some(p) = e
            .entity
            .and_then(|l| l.player(h))
            .or_else(|| h.players().acting_player())
        {
            e.amount += wet(h, p, e.stack);
        }
        Flow::Continue
    }
    fn inventory_tick(&self, h: &mut dyn ServerHost, e: &mut InventoryTickEvent) {
        let _ = dry(h, e);
    }
}
pub fn wet(h: &mut dyn ServerHost, p: PlayerRef, s: &ItemStack) -> i32 {
    let Some(spec) = JointSpec::read(s) else {
        return 0;
    };
    let Some(l) = p.level(h) else { return 0 };
    if !crate::hearth::ember::wet(h, p, l) || spec.sealed() {
        return 0;
    }
    spec.wet_wear(l.with_random(h, |rng| rng.next_int()).unwrap_or_default())
}
fn dry(h: &mut dyn ServerHost, e: &InventoryTickEvent) -> Option<()> {
    let mut time = int(e.stack, DRY)?;
    if time >= 60 {
        return None;
    }
    let p = h.players().acting_player()?;
    let l = p.level(h)?;
    if l.game_time(h)? % 20 != 0 || crate::hearth::ember::wet(h, p, l) {
        return None;
    }
    let spec = JointSpec::read(e.stack)?;
    let mut next = e.stack.clone();
    time += 1;
    if time >= 60 {
        spec.apply(
            &mut next,
            tools::tool_durability(&e.stack.item().id(h)),
            true,
        )?;
    } else {
        patch(&mut next, [(DRY, Tag::Int(time))])?;
    }
    p.set_inventory_slot(h, slot(e.slot)?, Some(next)).ok()
}
pub fn bonded(s: &ItemStack) -> bool {
    JointSpec::read(s).is_some_and(|j| j.glue.is_some())
}
pub fn tooltip(e: &mut ItemTooltipEvent) {
    let Some(s) = JointSpec::read(e.stack) else {
        return;
    };
    let name = crate::lang::item_name;
    let key = if s.sealed() { "sealed" } else { "joint" };
    let adhesive = s
        .glue
        .map(|i| name(GLUES[i]))
        .unwrap_or_else(|| tr("tooltip.civilization.none"));
    e.lines.push((
        Text::translate(
            format!("tooltip.civilization.{key}"),
            vec![
                name(HANDLES[s.handle]),
                name(BINDINGS[s.binding]),
                adhesive,
                number(s.quality),
            ],
        ),
        0xffdabb8c,
    ));
    if let Some(n) = int(e.stack, DRY)
        && n < 60
    {
        e.lines.push((
            Text::translate("tooltip.civilization.drying", vec![number(60 - n)]),
            0xff99ddff,
        ));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn joints_keep_head_quality_and_compound_independent_bonuses() {
        let mut spec = JointSpec {
            quality: 75,
            binding: 0,
            handle: 0,
            glue: None,
        };
        assert_eq!(spec.durability(40, true), 30);
        spec.quality = 125;
        assert_eq!(spec.durability(40, true), 50);
        spec.binding = 1;
        assert_eq!(spec.durability(40, false), 50);
        assert_eq!(spec.durability(40, true), 68);
        spec.binding = 2;
        assert_eq!(spec.durability(40, true), 80);
        assert_eq!(spec.wet_wear(0) + spec.wet_wear(1), 1);
        for i in 0..GLUES.len() {
            spec.glue = Some(i);
            assert_eq!(spec.sealed(), i >= 2);
            assert_eq!(spec.wet_wear(0), i32::from(i < 2));
        }
        spec.handle = 2;
        assert_eq!(spec.durability(40, true), 115);
    }
}
