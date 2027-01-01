use super::*;
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Bush,
    Root,
    Clam,
    Litter,
}
use Kind::*;
struct Site {
    block: &'static str,
    food: &'static str,
    kind: Kind,
    height: f64,
    biomes: &'static str,
}
macro_rules! site {
    ($block:literal,$food:literal,$kind:ident,$height:literal,$biomes:literal) => {
        Site {
            block: concat!("civilization:", $block),
            food: $food,
            kind: $kind,
            height: $height,
            biomes: $biomes,
        }
    };
}
const SITES: &[Site] = &[
    site!(
        "bitumen_seep",
        "bitumen",
        Litter,
        0.12,
        "desert badlands eroded_badlands wooded_badlands"
    ),
    site!(
        "blackberry_bush",
        "blackberry",
        Bush,
        0.8,
        "forest birch_forest old_growth_birch_forest dark_forest pale_garden"
    ),
    site!(
        "wild_strawberry_patch",
        "wild_strawberry",
        Bush,
        0.35,
        "plains sunflower_plains meadow flower_forest cherry_grove"
    ),
    site!(
        "lingonberry_bush",
        "lingonberry",
        Bush,
        0.5,
        "taiga snowy_taiga old_growth_pine_taiga old_growth_spruce_taiga grove windswept_hills windswept_gravelly_hills windswept_forest snowy_plains"
    ),
    site!(
        "cranberry_bush",
        "cranberry",
        Bush,
        0.4,
        "swamp mangrove_swamp river"
    ),
    site!(
        "wild_fig_bush",
        "wild_fig",
        Bush,
        0.95,
        "jungle sparse_jungle bamboo_jungle savanna savanna_plateau windswept_savanna"
    ),
    site!(
        "prickly_pear_cactus",
        "prickly_pear",
        Bush,
        0.85,
        "desert badlands eroded_badlands wooded_badlands savanna savanna_plateau"
    ),
    site!(
        "hazelnut_bush",
        "hazelnut",
        Bush,
        0.9,
        "forest birch_forest old_growth_birch_forest meadow"
    ),
    site!(
        "wild_yam_plant",
        "wild_yam",
        Root,
        0.45,
        "forest birch_forest old_growth_birch_forest dark_forest plains savanna"
    ),
    site!(
        "wild_taro_plant",
        "wild_taro",
        Root,
        0.65,
        "jungle sparse_jungle bamboo_jungle swamp mangrove_swamp river"
    ),
    site!(
        "river_clam_bed",
        "river_clam",
        Clam,
        0.2,
        "river beach snowy_beach swamp mangrove_swamp"
    ),
    site!(
        "fallen_pine_cone",
        "pine_cone",
        Litter,
        0.25,
        "taiga snowy_taiga old_growth_pine_taiga old_growth_spruce_taiga grove windswept_forest"
    ),
    site!(
        "wood_mushroom_cluster",
        "wood_mushroom",
        Litter,
        0.4,
        "forest dark_forest mushroom_fields taiga old_growth_pine_taiga old_growth_spruce_taiga"
    ),
];
pub fn blocks(e: &mut BlocksEvent) {
    for site in SITES {
        let mut b = Block::new(
            site.block,
            match site.kind {
                Clam => "minecraft:mangrove_roots",
                _ => "minecraft:moss_carpet",
            },
        )
        .with_item(false);
        b.properties = BlockProperties {
            hardness: Some(if matches!(site.kind, Root | Clam) {
                1.2
            } else {
                0.15
            }),
            occludes: Some(false),
            requires_tool: Some(false),
            replaceable: Some(false),
            push_reaction: Some(PushReaction::Popped),
            ..Default::default()
        };
        if site.kind == Bush {
            b.properties.random_ticks = Some(RandomTicks::States {
                property: "fruited".into(),
                values: vec!["false".into()],
            });
            b.state_properties
                .insert("fruited".into(), BlockStateProperty::Boolean);
            b.default_state.insert("fruited".into(), "true".into());
        } else if site.kind == Clam {
            b.default_state.insert("waterlogged".into(), "true".into());
        }
        let shape = |boxes| BlockShapes {
            properties: vec![],
            values: Default::default(),
            default: Some(boxes),
        };
        b.shapes = Some(shape(vec![[0.1, 0., 0.1, 0.9, site.height, 0.9]]));
        b.collision_shapes = Some(shape(vec![]));
        e.blocks.push(b);
    }
}
struct Plant(Kind);
#[mod_api::horizon_part]
impl BlockPart for Plant {
    fn random_tick(&self, l: &mut dyn LevelWriteHost, e: &mut RandomTickEvent) -> Flow {
        if self.0 == Bush
            && l.state_property(e.state, "fruited") == Some("false")
            && let Some(mut rng) = l.random()
        {
            let ripe = rng.next_int() & 7 == 0;
            l.set_random(rng);
            if ripe {
                l.set_block_property([e.pos.x, e.pos.y, e.pos.z], "fruited", "true", 2);
            }
        }
        Flow::Cancel
    }
    fn update_shape(
        &self,
        l: &mut dyn LevelTicksHost,
        e: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        if e.neighbour_pos.y == e.pos.y - 1
            && l.state_block(e.neighbour) != Some("minecraft:mud")
            && !l.face_sturdy(
                [e.pos.x, e.pos.y - 1, e.pos.z],
                BlockFace::Up,
                SupportType::Full,
            )?
        {
            return l.block_state_id(if self.0 == Clam {
                "minecraft:water"
            } else {
                "minecraft:air"
            });
        }
        None
    }
}
// Check the head before the root is removed and neighbour updates dismantle the plant.
fn ripe_head(h: &dyn Host, l: LevelRef, [x, y, z]: [i32; 3]) -> bool {
    let Some(above) = l.block_state(h, [x, y + 1, z]) else {
        return false;
    };
    let height = if above.block().id(h) == "civilization:cattail_stem" {
        3
    } else {
        2
    };
    l.block_state(h, [x, y + height, z])
        .is_some_and(|s| Some(s) == h.block_state_id("civilization:cattail[stage=ripe]"))
}

pub fn spent_root(h: &mut dyn ServerHost, e: &BreakBlockEvent) -> bool {
    if e.state.block().id(h) != "civilization:cattail_stem"
        || e.state.property(&h.block_states(), "stage").ok().flatten() != Some("root")
    {
        return false;
    }
    let Some(p) = h.players().acting_player() else {
        return false;
    };
    if p.is_creative(h) == Some(true) {
        return false;
    }
    if let Some(l) = p.level(h)
        && !ripe_head(h, l, e.pos)
        && LivingRef::new(p.entity())
            .hand_item(h, Hand::Main)
            .is_some_and(|s| matches!(s.item().id(h).as_str(), STICK | HARD))
    {
        let _ = p.action_bar(h, crate::lang::tr("action.civilization.cattail_picked"));
        return true;
    }
    false
}
pub fn prevent_planting(e: &mut RightClickBlockEvent) {
    // Suppress planting without blocking chests and other block interactions.
    if e.click
        .stack
        .is_some_and(|s| Some(s.item()) == key("minecraft:sweet_berries"))
    {
        *e.use_item = TriState::False;
    }
}

pub fn click(h: &mut dyn ServerHost, e: &RightClickBlockEvent) -> Option<()> {
    if e.click.hand != Hand::Main {
        return None;
    }
    let p = h.player(e.click.player)?;
    let pos = e.click.pos;
    let l = p.level(h)?;
    let state = l.block_state(h, pos)?;
    let id = state.block().id(h);
    if p.is_spectator(h)? || !p.may_interact(h, pos)? {
        return None;
    }
    if !id.starts_with("civilization:") && id != "minecraft:sweet_berry_bush" {
        return None;
    }
    let held = e.click.stack.map(|s| s.item().id(h)).unwrap_or_default();
    let food = if id == "minecraft:sweet_berry_bush" {
        let states = h.block_states();
        let age = state.property(&states, "age").ok()??;
        if !matches!(age, "2" | "3") {
            return None;
        }
        if !h.set_block_property(pos, "age", "1") {
            return Some(());
        }
        "lingonberry"
    } else if id == "civilization:cattail_stem" && matches!(held.as_str(), STICK | HARD) {
        if state.property(&h.block_states(), "stage").ok()?? != "root"
            || !ripe_head(h, l, pos)
            || false
            || !l.remove_block(h, pos, false)
        {
            return Some(());
        }
        if !p.is_creative(h)? {
            LivingRef::new(p.entity()).hurt_and_break(h, EquipmentSlot::MainHand, 1);
        }
        "cattail_rhizome"
    } else {
        let site = SITES.iter().find(|s| s.block == id)?;
        match site.kind {
            Bush => {
                let cactus = site.food == "prickly_pear";
                if !(held.is_empty() || cactus && blade(&held)) {
                    return None;
                }
                if state.property(&h.block_states(), "fruited").ok()?? != "true"
                    || !h.set_block_property(pos, "fruited", "false")
                {
                    return Some(());
                }
                if cactus && held.is_empty() && !crate::paleo::braced(h, p) {
                    p.entity().hurt(h, "minecraft:cactus", 1., None, None);
                }
            }
            Litter if held.is_empty() => {
                if false || !l.remove_block(h, pos, false) {
                    return Some(());
                }
            }
            _ => return None,
        }
        site.food
    };
    let stack = ItemStack::of(key(food)?);
    if p.give_stack(h, stack.clone()).is_err() {
        let _ = l.pop_resource(h, pos, stack);
    }
    Some(())
}
fn yields(kind: Kind, digging: bool, empty: bool, roll: u32) -> bool {
    match kind {
        Bush => false,
        Litter => true,
        Root => digging,
        Clam => digging || (empty && roll.is_multiple_of(5)),
    }
}
pub fn drops(l: &dyn LevelHost, e: &mut BlockDropsEvent) {
    let Some(id) = l.state_block(e.state) else {
        return;
    };
    // A ripe head that falls as a side effect of digging is not a second harvest.
    if id == "civilization:cattail" && e.breaker.is_none() {
        e.drops
            .retain(|d| Some(d.stack.item()) != key("civilization:cattail_head"));
        return;
    }
    let tool = e.tool.map(|s| s.item());
    let using = |name: &str| tool.is_some() && tool == key(name);
    let digging = using(STICK) || using(HARD);
    let remove = match id {
        "minecraft:melon" if !FLAKE_IDS.iter().chain(KNIFE_IDS).any(|s| using(s)) => {
            Some("minecraft:melon_slice")
        }
        "minecraft:sweet_berry_bush" => Some("minecraft:sweet_berries"),
        _ if crate::tools::FIBER_GRASS_BLOCKS.contains(&id) => Some("minecraft:wheat_seeds"),
        _ if l.block_in_tag(e.state.block(), "minecraft:leaves") == Some(true) => {
            Some("minecraft:apple")
        }
        _ => None,
    };
    if let Some(item) = remove.and_then(key) {
        e.drops.retain(|d| d.stack.item() != item);
    }
    let [x, y, z] = [e.pos.x, e.pos.y, e.pos.z];
    let roll =
        (x.wrapping_mul(734287) ^ z.wrapping_mul(912931) ^ y.wrapping_mul(19349663)).unsigned_abs();
    let food = match id {
        "civilization:rotted_log"
            if roll.is_multiple_of(5)
                && e.drops
                    .iter()
                    .any(|d| Some(d.stack.item()) == key("civilization:punkwood")) =>
        {
            "wood_grub"
        }
        "civilization:cattail_stem"
            if digging && l.state_property(e.state, "stage") == Some("root") =>
        {
            "cattail_rhizome"
        }
        _ => {
            let Some(site) = SITES.iter().find(|s| s.block == id) else {
                return;
            };
            if !yields(site.kind, digging, tool.is_none(), roll) {
                return;
            }
            site.food
        }
    };
    if e.breaker.is_some()
        && let Some(item) = key(food)
    {
        e.drops.push(ItemDrop::new(
            ItemStack::of(item),
            [x as f64 + 0.5, y as f64 + 0.3, z as f64 + 0.5],
            [0., 0.1, 0.],
            10,
        ));
    }
}
#[derive(Debug)]
struct Patch {
    plant: BlockKey,
    kind: Kind,
    under_spruce: bool,
    water: BlockKey,
    ground: Vec<BlockKey>,
}
pub(super) fn register(r: &mut dyn Registrar) {
    for s in SITES {
        let plant = r.block_key(s.block);
        r.block_part(plant, Plant(s.kind));
        let soils = match s.kind {
            Clam => "sand gravel mud dirt clay",
            _ if matches!(s.food, "prickly_pear" | "bitumen") => {
                "sand red_sand terracotta orange_terracotta grass_block dirt coarse_dirt"
            }
            _ => "grass_block dirt coarse_dirt podzol rooted_dirt mud moss_block mycelium",
        };
        let patch = Patch {
            plant,
            kind: s.kind,
            under_spruce: s.food == "pine_cone",
            water: r.block_key("minecraft:water"),
            ground: soils
                .split_whitespace()
                .map(|b| r.block_key(&format!("minecraft:{b}")))
                .collect(),
        };
        #[cfg(not(target_arch = "wasm32"))]
        r.register_feature_type(s.block, vec![], patch);
        let ids: Vec<_> = s
            .biomes
            .split_whitespace()
            .map(|b| format!("minecraft:{b}"))
            .collect();
        let refs: Vec<_> = ids.iter().map(String::as_str).collect();
        crate::rubble::add_surface_features(
            r,
            s.block.trim_start_matches("civilization:"),
            &[&refs],
            s.block,
        );
    }
}
impl FeatureType for Patch {
    fn place(&self, c: &mut dyn FeatureContext, [x, _, z]: [i32; 3]) -> Result<bool, FeatureError> {
        let mut placed = 0;
        for _ in 0..16 {
            let a = x + c.random().next_int_bound(9) - 4;
            let b = z + c.random().next_int_bound(9) - 4;
            let Some(mut y) = c.height(HeightmapType::MotionBlockingNoLeaves, a, b) else {
                continue;
            };
            if self.kind == Clam {
                let mut depth = 0;
                while depth < 2
                    && c.block([a, y - 1, b])
                        .is_some_and(|s| s.block() == self.water)
                {
                    depth += 1;
                    y -= 1;
                }
                if depth == 0 {
                    continue;
                }
            } else if !c.block([a, y, b]).is_some_and(|s| {
                c.is_air(s)
                    || c.metadata()
                        .name(s.block())
                        .is_ok_and(|id| id == "minecraft:snow")
            }) {
                continue;
            }
            if self.under_spruce
                && !(1..=12).any(|dy| {
                    c.block([a, y + dy, b]).is_some_and(|s| {
                        c.metadata()
                            .name(s.block())
                            .is_ok_and(|name| name == "minecraft:spruce_leaves")
                    })
                })
            {
                continue;
            }
            let p = [a, y, b];
            if c.ensure_can_write(p)
                && c.block([a, y - 1, b])
                    .is_some_and(|s| self.ground.contains(&s.block()))
                && c.set_block(p, c.state(self.plant), BlockUpdateFlags::CLIENTS)
            {
                placed += 1;
                if placed == 3 {
                    break;
                }
            }
        }
        Ok(placed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn harvest_requires_the_right_tool() {
        for n in 0..5 {
            assert!(!yields(Bush, true, false, n));
            assert!(!yields(Root, false, true, n));
            assert!(yields(Root, true, false, n));
            assert!(yields(Clam, true, false, n));
            assert!(!yields(Clam, false, false, n));
            assert!(yields(Litter, false, true, n));
        }
        assert_eq!((0..5).filter(|&n| yields(Clam, false, true, n)).count(), 1);
    }
    #[test]
    fn only_seven_bushes_regrow() {
        let mut declared = vec![];
        blocks(&mut BlocksEvent {
            blocks: &mut declared,
        });
        assert_eq!(declared.len(), 13);
        assert_eq!(
            declared
                .iter()
                .filter(|b| b.properties.random_ticks.is_some())
                .count(),
            7
        );
        for (b, s) in declared.iter().zip(SITES) {
            assert_eq!(b.default_state.contains_key("fruited"), s.kind == Bush);
            assert_eq!(b.default_state.contains_key("waterlogged"), s.kind == Clam);
            assert!(s.food == "bitumen" || FOODS.iter().any(|f| f.0 == s.food));
        }
    }
}
