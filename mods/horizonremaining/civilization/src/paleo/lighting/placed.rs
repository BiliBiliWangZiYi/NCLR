use super::*;
use std::sync::OnceLock;
type Pos = [i32; 3];
const GLOW: &str = "civilization:torch_glow";
const BLOCKS: [&str; 3] = [TORCH, LAMP, GLOW];
static ITEMS: OnceLock<[ItemKey; 2]> = OnceLock::new();

pub fn blocks(e: &mut BlocksEvent) {
    for id in BLOCKS {
        let glow = id == GLOW;
        let mut b = Block::new(
            id,
            if glow {
                "minecraft:light"
            } else {
                "minecraft:moss_carpet"
            },
        )
        .with_item(false);
        b.properties = BlockProperties {
            hardness: Some(0.15),
            requires_tool: Some(false),
            occludes: Some(false),
            replaceable: Some(glow),
            light: Some(if glow { 11 } else { 0 }),
            render_shape: glow.then_some(RenderShape::Invisible),
            push_reaction: Some(PushReaction::Popped),
            ..Default::default()
        };
        let shape = |boxes| BlockShapes {
            properties: vec![],
            values: Default::default(),
            default: Some(boxes),
        };
        let outline = match id {
            TORCH => vec![[0.36, 0., 0.36, 0.64, 0.84, 0.64]],
            GLOW => vec![],
            _ => vec![[0.2, 0., 0.2, 0.8, 0.35, 0.8]],
        };
        b.collision_shapes = Some(shape(vec![]));
        b.shapes = Some(shape(outline));
        if !glow {
            b.state_properties
                .insert("lit".into(), BlockStateProperty::Boolean);
            b.default_state.insert("lit".into(), "false".into());
            b.state_light = Some(StateLight {
                properties: vec!["lit".into()],
                values: [
                    ("true".into(), if id == TORCH { 13 } else { 8 }),
                    ("false".into(), 0),
                ]
                .into(),
                default: None,
            });
        }
        e.blocks.push(b);
    }
}
pub(super) fn register(r: &mut dyn Registrar) {
    let _ = ITEMS.set([r.item_key(TORCH), r.item_key(LAMP)]);
    let ty = r
        .block_entity_type("civilization:camp_light")
        .blocks(&BLOCKS)
        .build();
    let _ = r.block_entity_part(&ty, Placed);
}
struct Placed;
#[mod_api::horizon_part]
impl BlockPart for Placed {}
#[mod_api::horizon_part]
impl BlockEntityPart for Placed {
    fn block_entity(&self, _: LevelSide, e: &mut BlockEntityEvent) -> Option<Compound> {
        Some(if e.block == GLOW {
            Compound::default()
        } else {
            save(e.block, Fuel::read(e.block, None))
        })
    }
    fn block_entity_ticks(&self, _: &dyn Host, e: &mut BlockEntityTicksEvent) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, _: &mut dyn ServerHost, e: &mut BlockEntityTickEvent) {
        *e.reply = BlockEntityTickReply::Unchanged;
    }
    fn block_entity_tick_post(&self, h: &mut dyn ServerHost, e: &mut BlockEntityTickPostEvent) {
        let _ = tick(h, e);
    }
    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        e: &mut PreRemoveSideEffectsEvent,
    ) {
        let data = &e.entity.nbt;
        let Some(keys) = ITEMS.get() else { return };
        let Some(Tag::Byte(kind)) = data.get(&"lamp".into()) else {
            return;
        };
        let id = if *kind == 1 { LAMP } else { TORCH };
        let fuel = Fuel::read(id, Some(data));
        if id == TORCH && fuel.left == 0 {
            return;
        }
        let mut s = ItemStack::of(keys[usize::from(id == LAMP)]);
        if fuel.write(&mut s).is_some() {
            e.drops.push(s);
        }
    }
}
fn save(id: &str, fuel: Fuel) -> Compound {
    let mut tag: Compound = fuel
        .tags()
        .into_iter()
        .map(|(k, v)| (k.into(), v))
        .collect();
    tag.insert("lamp".into(), Tag::Byte((id == LAMP) as i8));
    tag
}
fn update(h: &mut dyn ServerHost, l: LevelRef, pos: Pos, id: &str, fuel: Fuel) -> Option<()> {
    let be = h.block_entity(l, pos)?;
    be.replace_data(h, save(id, fuel)).ok()?;
    let _ = h.set_block_property(pos, "lit", if fuel.until > 0 { "true" } else { "false" });
    Some(())
}
fn tick(h: &mut dyn ServerHost, e: &BlockEntityTickPostEvent) -> Option<()> {
    let l = e.entity.level(h)?;
    let pos = e.entity.position(h)?;
    if e.block == GLOW {
        // A player's new cell can tick after the previous light. Wait for
        // the replacement to be installed before retiring a nearby source.
        let needed = l.online_players(h)?.into_iter().any(|p| {
            let Some(eye) = eye_cell(h, p) else {
                return false;
            };
            let nearby = (0..3).all(|i| pos[i].abs_diff(eye[i]) <= 1);
            nearby && carrying(h, p, l) && (pos == eye || can_light(h, l, eye))
        });
        if !needed && l.block_state(h, pos)?.block().id(h) == GLOW {
            // remove_block plays a break sound and emits breaking particles.
            let air = h.block_state_id("minecraft:air")?;
            let _ = l.set_block(h, pos, air, glow_flags());
        }
        return Some(());
    }
    let [x, y, z] = pos;
    let now = l.game_time(h)?;
    let mut fuel = Fuel::read(e.block, Some(&e.entity.data(h)?));
    let torch = e.block == TORCH;
    let out = fuel.until > 0 && now >= fuel.until;
    if out || (torch && fuel.until > 0 && raining(h, l, [x, y + 1, z])?) {
        fuel.quench(now);
        update(h, l, pos, e.block, fuel)?;
    }
    if (torch && fuel.left == 0)
        || !l.block_face_sturdy(h, [x, y - 1, z], BlockFace::Up, SupportType::Full)?
    {
        l.remove_block(h, pos, false);
    } else if torch && fuel.until > 0 && (now + i64::from(x) + i64::from(z)).rem_euclid(9) == 0 {
        let _ = l.send_particles(
            h,
            &crate::hearth::drill_smoke()?,
            None,
            [x as f64 + 0.5, y as f64 + 1., z as f64 + 0.5],
            [0., 0.037, 0.],
            1.,
            0,
        );
    }
    Some(())
}
fn carrying(h: &dyn Host, p: PlayerRef, l: LevelRef) -> bool {
    let a = p.entity();
    [Hand::Main, Hand::Off].into_iter().any(|hand| {
        LivingRef::new(a)
            .hand_item(h, hand)
            .is_some_and(|s| s.item().id(h) == TORCH && flame(h, l, &s))
    }) && p.is_spectator(h) == Some(false)
        && a.is_alive(h) == Some(true)
        && !wet(h, p, l)
}
fn glow_flags() -> BlockUpdateFlags {
    BlockUpdateFlags::CLIENTS
        | BlockUpdateFlags::KNOWN_SHAPE
        | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS
        | BlockUpdateFlags::SKIP_ON_PLACE
}
fn eye_cell(h: &dyn Host, p: PlayerRef) -> Option<Pos> {
    Some(p.entity().eye_position(h)?.map(|v| v.floor() as i32))
}
fn can_light(h: &dyn Host, l: LevelRef, pos: Pos) -> bool {
    l.block_state(h, pos).is_some_and(|s| {
        matches!(
            s.block().id(h).as_str(),
            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
        )
    })
}
pub fn tick_player(h: &mut dyn ServerHost, p: PlayerRef) {
    if let Some(l) = p.level(h)
        && carrying(h, p, l)
        && let Some(pos) = eye_cell(h, p)
        && can_light(h, l, pos)
        && let Some(glow) = h.block_state_id(GLOW)
    {
        let _ = l.set_block(h, pos, glow, glow_flags());
    }
}
fn open_fire(h: &dyn Host, id: &str, state: BlockState) -> bool {
    let states = h.block_states();
    let prop = |name| state.property(&states, name).ok().flatten();
    match id {
        "civilization:hearth" => matches!(prop("stage"), Some("small" | "roaring" | "coals")),
        "minecraft:campfire" | "minecraft:soul_campfire" | TORCH | LAMP => {
            prop("lit") == Some("true")
        }
        "minecraft:fire"
        | "minecraft:soul_fire"
        | "minecraft:torch"
        | "minecraft:wall_torch"
        | "minecraft:soul_torch"
        | "minecraft:soul_wall_torch" => true,
        _ => false,
    }
}
fn say(h: &mut dyn ServerHost, p: PlayerRef, text: Text) -> Option<()> {
    let _ = p.action_bar(h, text);
    Some(())
}
pub fn click(h: &mut dyn ServerHost, e: &RightClickBlockEvent) -> Option<()> {
    let c = &e.click;
    if c.hand == Hand::Off && c.stack.is_none() {
        return None;
    }
    let p = h.player(c.player)?;
    let l = p.level(h)?;
    let pos = c.pos;
    let state = l.block_state(h, pos)?;
    let block = state.block().id(h);
    let id = c.stack.map(|s| s.item().id(h)).unwrap_or_default();
    let holding = matches!(id.as_str(), TORCH | LAMP);
    let target = matches!(block.as_str(), TORCH | LAMP);
    if (!holding && !target) || p.is_spectator(h)? || !p.may_interact(h, pos)? {
        return None;
    }
    let now = l.game_time(h)?;
    let user = LivingRef::new(p.entity());
    let [x, y, z] = pos;
    let at = [x, y + 1, z];
    // Vanilla fire has no selection box. The hit lands on its supporting block.
    if holding
        && (open_fire(h, &block, state)
            || (c.hit.face == [0, 1, 0]
                && l.block_state(h, at).is_some_and(|s| {
                    matches!(
                        s.block().id(h).as_str(),
                        "minecraft:fire" | "minecraft:soul_fire"
                    )
                })))
    {
        let mut s = c.stack?.clone();
        let mut fuel = Fuel::read(&id, data(&s));
        if id == TORCH && wet(h, p, l) {
            return say(h, p, tr("action.civilization.light.wet"));
        }
        if fuel.ignite(now) {
            fuel.write(&mut s)?;
            user.set_hand_item(h, c.hand, Some(s)).ok()?;
        }
        return say(h, p, fuel.status(now));
    }
    if target {
        let mut fuel = Fuel::read(&block, Some(&h.block_entity(l, pos)?.data(h)?));
        if id == FAT && block == LAMP {
            if !fuel.refill(now) {
                return say(h, p, tr("action.civilization.light.full"));
            }
            update(h, l, pos, &block, fuel)?;
            if !p.is_creative(h)? {
                user.set_hand_item(h, c.hand, c.stack?.clone().shrink(1))
                    .ok()?;
            }
        } else if c.stack.is_some_and(|s| flame(h, l, s)) {
            if block == TORCH && raining(h, l, at)? {
                return say(h, p, tr("action.civilization.light.wet"));
            }
            if fuel.ignite(now) {
                update(h, l, pos, &block, fuel)?;
            }
        }
        return say(h, p, fuel.status(now));
    }
    // A lit torch on a prepared hearth is handled by the hearth's own state machine.
    if block == "civilization:hearth" {
        return None;
    }
    let mut fuel = Fuel::read(&id, data(c.stack?));
    if c.hit.face != [0, 1, 0]
        || !p.may_interact(h, at)?
        || !l.block_face_sturdy(h, pos, BlockFace::Up, SupportType::Full)?
        || !matches!(
            l.block_state(h, at)?.block().id(h).as_str(),
            "minecraft:air" | "minecraft:cave_air" | GLOW
        )
    {
        return say(h, p, tr("action.civilization.place"));
    }
    if fuel.until > 0 && (fuel.until <= now || (id == TORCH && raining(h, l, at)?)) {
        fuel.quench(now);
    }
    let initial = h.block_state_id(&id)?;
    if l.set_block(
        h,
        at,
        initial,
        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
    ) != Ok(true)
    {
        return Some(());
    }
    if update(h, l, at, &id, fuel).is_none() {
        l.remove_block(h, at, false);
        return Some(());
    }
    if !p.is_creative(h)? {
        user.set_hand_item(h, c.hand, None).ok()?;
    }
    say(h, p, fuel.status(now))
}
