//! Wild tinder sources. A cattail has one or two submerged stems and two aerial segments.
pub(crate) mod cap;
mod habitat;
pub(crate) mod processing;
use crate::rubble::FACINGS;
use mod_api::*;
use std::sync::OnceLock;

const CAT: &str = "civilization:cattail";
const STEM: &str = "civilization:cattail_stem";
const HEAD: &str = "civilization:cattail_head";
pub const FLUFF: &str = "civilization:cattail_fluff";
const FUNGUS: &str = "civilization:tinder_fungus";
const ROT: &str = "civilization:rotted_log";
pub(crate) const BRANCH: &str = "civilization:fallen_branch";
pub const FLESH: &str = "civilization:fungus_flesh";
pub const AMADOU: &str = "civilization:amadou";
pub const BARK: &str = "civilization:birch_bark";
pub const PUNK: &str = "civilization:punkwood";
const OFFSETS: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];

pub fn items(e: &mut ItemsEvent) {
    for id in [HEAD, FLUFF, FUNGUS, BARK, PUNK, FLESH, AMADOU] {
        let mut item = Item::new(id, "minecraft:stick");
        item.max_stack_size = Some(16);
        e.items.push(item);
    }
}
// Keep the hit outline aligned with the rotation of the model.
fn facing_outline<const N: usize>(mut boxes: [[f64; 6]; N]) -> BlockShapes {
    let mut values = std::collections::BTreeMap::new();
    for facing in FACINGS {
        values.insert(
            facing.to_string(),
            boxes.map(|b| b.map(|x| x / 16.)).to_vec(),
        );
        boxes = boxes.map(|[x, y, z, u, v, w]| [16. - w, y, x, 16. - z, v, u]);
    }
    BlockShapes {
        properties: vec!["facing".into()],
        values,
        default: None,
    }
}

pub fn blocks(e: &mut BlocksEvent) {
    for (id, prop, values) in [
        (CAT, "stage", &["base", "ripe", "picked"][..]),
        (STEM, "stage", &["root", "stem"][..]),
        (FUNGUS, "facing", &FACINGS[..]),
        (ROT, "axis", &["y", "x", "z"][..]),
        (BRANCH, "facing", &FACINGS[..]),
    ] {
        let solid = id == ROT;
        let mut b = Block::new(
            id,
            if id == STEM {
                "minecraft:mangrove_roots"
            } else if solid {
                "minecraft:oak_planks"
            } else {
                "minecraft:moss_carpet"
            },
        )
        .with_item(false);
        b.properties = BlockProperties {
            hardness: Some(if solid { 0.6 } else { 0.1 }),
            requires_tool: Some(false),
            occludes: Some(solid),
            replaceable: Some(false),
            push_reaction: Some(PushReaction::Popped),
            ..Default::default()
        };
        if id == STEM {
            // Inherit waterlogging so the mesher draws the water surface through the stalks.
            b.default_state.insert("waterlogged".into(), "true".into());
        }
        if !values.is_empty() {
            b.state_properties.insert(
                prop.into(),
                BlockStateProperty::Enum {
                    values: values.iter().map(|v| v.to_string()).collect(),
                },
            );
            b.default_state.insert(prop.into(), values[0].into());
        }
        if !solid {
            let shape = |boxes: Vec<[f64; 6]>| BlockShapes {
                properties: vec![],
                values: Default::default(),
                default: Some(boxes),
            };
            b.collision_shapes = Some(shape(vec![]));
            b.shapes = Some(match id {
                STEM => shape(vec![[0.22, 0., 0.25, 0.78, 1., 0.75]]),
                CAT => shape(vec![[0.14, 0., 0.14, 0.86, 1., 0.86]]),
                FUNGUS => facing_outline([
                    [0., 5.5, 10., 16., 8., 16.],
                    [3., 5., 6., 13., 8., 10.],
                    [2., 8., 8., 14., 10., 16.],
                    [3., 10., 11., 12., 11.5, 16.],
                    [4., 11.5, 13., 10., 12.5, 16.],
                ]),
                BRANCH => facing_outline([
                    [0.5, 0., 5.5, 15.5, 2.5, 8.5],
                    [6., 0., 8.5, 10., 2., 10.5],
                    [8., 0., 10.5, 12., 2., 12.5],
                ]),
                _ => unreachable!(),
            });
        }
        e.blocks.push(b);
    }
}
struct Harvest {
    head: ItemKey,
    fungus: ItemKey,
    bark: ItemKey,
    wood: ItemKey,
}
static HARVEST: OnceLock<Harvest> = OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    let _ = HARVEST.set(Harvest {
        head: r.item_key(HEAD),
        fungus: r.item_key(FUNGUS),
        bark: r.item_key(BARK),
        wood: r.item_key("civilization:firewood"),
    });
    for id in [CAT, STEM, FUNGUS, BRANCH] {
        let block = r.block_key(id);
        r.block_part(block, Attached);
    }
    habitat::register(r);
    processing::register(r);
}
struct Attached;
#[mod_api::horizon_part]
impl BlockPart for Attached {
    fn update_shape(
        &self,
        l: &mut dyn LevelTicksHost,
        e: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let dy = e.neighbour_pos.y - e.pos.y;
        let invalid = match l.state_block(e.state)? {
            CAT | STEM => {
                if dy == 0 {
                    return None;
                }
                let stage = l.state_property(e.state, "stage")?;
                let adjacent = match l.state_block(e.neighbour)? {
                    CAT | STEM => l.state_property(e.neighbour, "stage")?,
                    _ => "",
                };
                let valid = match (stage, dy) {
                    ("root", -1) => l.face_sturdy(
                        [e.pos.x, e.pos.y - 1, e.pos.z],
                        BlockFace::Up,
                        SupportType::Full,
                    )?,
                    ("root", 1) => matches!(adjacent, "stem" | "base"),
                    ("stem", -1) => adjacent == "root",
                    ("stem", 1) => adjacent == "base",
                    ("base", -1) => matches!(adjacent, "root" | "stem"),
                    ("base", 1) => matches!(adjacent, "ripe" | "picked"),
                    ("ripe" | "picked", -1) => adjacent == "base",
                    _ => true,
                };
                if !valid && matches!(stage, "root" | "stem") {
                    return l.block_state_id("minecraft:water");
                }
                !valid
            }
            FUNGUS => {
                let facing = l.state_property(e.state, "facing")?;
                let [dx, dz] = OFFSETS[FACINGS.iter().position(|f| *f == facing)?];
                // Override moss carpet's floor check. Only the trunk behind
                // the fungus supports it, even when the block below changes.
                if e.neighbour_pos.x == e.pos.x - dx
                    && e.neighbour_pos.z == e.pos.z - dz
                    && !l.state_block(e.neighbour)?.ends_with("_log")
                {
                    return l.block_state_id("minecraft:air");
                }
                return Some(e.state);
            }
            BRANCH => {
                dy == -1
                    && !l.face_sturdy(
                        [e.pos.x, e.pos.y - 1, e.pos.z],
                        BlockFace::Up,
                        SupportType::Full,
                    )?
            }
            _ => false,
        };
        if invalid {
            l.block_state_id("minecraft:air")
        } else {
            None
        }
    }
}
pub fn click(h: &mut dyn ServerHost, e: &RightClickBlockEvent) -> Option<()> {
    if e.click.hand != Hand::Main {
        return None;
    }
    let k = HARVEST.get()?;
    let p = h.player(e.click.player)?;
    let l = p.level(h)?;
    let mut pos = e.click.pos;
    let state = h.block_state_string(l.block_state(h, pos)?)?;
    let id = state.split('[').next()?;
    if p.is_spectator(h)? || !p.may_interact(h, pos)? {
        return None;
    }
    let key = match id {
        CAT | STEM => {
            // Follow only contiguous parts of this plant to its single head.
            if id == STEM {
                pos[1] += 1;
                if l.block_state(h, pos)?.block().id(h) == STEM {
                    pos[1] += 1;
                }
                if l.block_state(h, pos)? != h.block_state_id("civilization:cattail[stage=base]")? {
                    return None;
                }
                pos[1] += 1;
            } else if state.contains("stage=base") {
                pos[1] += 1;
            }
            if !p.may_interact(h, pos)?
                || l.block_state(h, pos)? != h.block_state_id("civilization:cattail[stage=ripe]")?
                || !h.set_block_property(pos, "stage", "picked")
            {
                return None;
            }
            k.head
        }
        FUNGUS | BRANCH => {
            if !l.remove_block(h, pos, false) {
                return None;
            }
            if id == FUNGUS { k.fungus } else { k.wood }
        }
        _ => {
            let tool = e.click.stack?.item().id(h);
            if !crate::tools::KNIFE_IDS.contains(&tool.as_str()) {
                return None;
            }
            let name = id.strip_prefix("minecraft:")?;
            if name.starts_with("stripped_")
                || !(name.ends_with("_log")
                    || name.ends_with("_wood")
                    || name.ends_with("_stem")
                    || name.ends_with("_hyphae")
                    || name == "bamboo_block")
            {
                return None;
            }
            let stripped =
                h.block_state_id(&state.replacen("minecraft:", "minecraft:stripped_", 1))?;
            if !l
                .set_block(
                    h,
                    pos,
                    stripped,
                    BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
                )
                .ok()?
            {
                return None;
            }
            if !p.is_creative(h)? {
                LivingRef::new(p.entity()).hurt_and_break(h, EquipmentSlot::MainHand, 1);
            }
            let [x, y, z] = pos.map(|v| v as f64 + 0.5);
            let _ = l.play_sound(
                h,
                "minecraft:item.axe.strip",
                [x, y, z],
                SoundSource::Blocks,
                1.,
                1.,
            );
            if matches!(
                id,
                "minecraft:spruce_log" | "minecraft:jungle_log" | "minecraft:acacia_log"
            ) {
                let resin = "civilization:resin";
                let sap = crate::paleo::stack(h, resin, 1)?;
                crate::paleo::give(h, p, sap);
                crate::journal::result(h, p, resin, Some("scrape"));
                return Some(());
            }
            if id != "minecraft:birch_log" {
                return Some(());
            }
            crate::journal::practice(h, p, "strip");
            k.bark
        }
    };
    let stack = ItemStack::of(key);
    if p.give_stack(h, stack.clone()).is_err() {
        let _ = l.pop_resource(h, pos, stack);
    }
    Some(())
}
