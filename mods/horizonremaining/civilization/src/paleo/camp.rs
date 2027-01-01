//! Only a set snare needs ticking. Roof, supports and bedding are ordinary blocks.
use super::*;
use crate::wildlife::hunt;
const SNARE: &str = "civilization:snare";
const MAT: &str = "civilization:straw_mat";
const HIDE: &str = "civilization:hide_mat";
const KIT: &str = "civilization:shelter";
const ROOF: &str = "civilization:shelter_roof";
const POST: &str = "civilization:shelter_post";
type Pos = [i32; 3];
const DOZE: u32 = 40;
const WAKE: AttachmentType<Option<(i64, &'static str)>> = AttachmentType {
    namespace: "civilization",
    name: "wake_reason",
    default: || None,
    copy_on_death: false,
    sync: false,
    codec: None,
};
pub fn blocks(e: &mut BlocksEvent) {
    for (id, outline) in [
        (
            SNARE,
            vec![
                [0.08, 0., 0.08, 0.92, 0.18, 0.92],
                [0.12, 0., 0.68, 0.5, 0.63, 0.84],
            ],
        ),
        (MAT, vec![[0., 0., 0., 1., 0.18, 1.]]),
        (HIDE, vec![[0., 0., 0., 1., 0.18, 1.]]),
        (
            POST,
            vec![
                [0.05, 0., 0.43, 0.20, 1., 0.57],
                [0.80, 0., 0.43, 0.95, 1., 0.57],
            ],
        ),
        (ROOF, vec![[0., 0., 0., 1., 0.24, 1.]]),
    ] {
        let mut b = Block::new(
            id,
            if matches!(id, ROOF | POST) {
                "minecraft:oak_planks"
            } else {
                "minecraft:moss_carpet"
            },
        )
        .with_item(false);
        b.properties = BlockProperties {
            hardness: Some(0.35),
            requires_tool: Some(false),
            occludes: Some(false),
            replaceable: Some(false),
            light: Some(0),
            push_reaction: Some(PushReaction::Popped),
            ..Default::default()
        };
        let shape = |v| BlockShapes {
            properties: vec![],
            values: Default::default(),
            default: Some(v),
        };
        b.shapes = Some(shape(outline.clone()));
        b.collision_shapes = Some(shape(if id == SNARE { vec![] } else { outline }));
        if matches!(id, MAT | HIDE) {
            b.state_properties.insert(
                "facing".into(),
                BlockStateProperty::Enum {
                    values: ["north", "south", "west", "east"]
                        .map(String::from)
                        .to_vec(),
                },
            );
            b.state_properties
                .insert("occupied".into(), BlockStateProperty::Boolean);
            b.state_properties.insert(
                "part".into(),
                BlockStateProperty::Enum {
                    values: vec!["head".into(), "foot".into()],
                },
            );
            b.default_state.insert("part".into(), "head".into());
            b.default_state.insert("facing".into(), "north".into());
            b.default_state.insert("occupied".into(), "false".into());
        }
        e.blocks.push(b);
    }
}
pub fn register(r: &mut dyn Registrar) {
    let ty = r.block_entity_type(SNARE).blocks(&[SNARE]).build();
    let _ = r.block_entity_part(&ty, Trap);
}
struct Trap;
#[mod_api::horizon_part]
impl BlockPart for Trap {}
#[mod_api::horizon_part]
impl BlockEntityPart for Trap {
    fn block_entity(&self, _: LevelSide, e: &mut BlockEntityEvent) -> Option<Compound> {
        (e.block == SNARE).then(Compound::default)
    }
    fn block_entity_ticks(&self, _: &dyn Host, e: &mut BlockEntityTicksEvent) {
        e.ticks = true;
    }
    fn block_entity_tick(&self, h: &mut dyn ServerHost, e: &mut BlockEntityTickEvent) {
        *e.reply = BlockEntityTickReply::Unchanged;
        let _ = capture(h, e);
    }
}
fn capture(h: &mut dyn ServerHost, e: &BlockEntityTickEvent) -> Option<()> {
    let Tag::String(dim) = e.entity.nbt.get(&"dimension".into())? else {
        return None;
    };
    let l = h.level(&dim.to_string_lossy())?;
    let [x, y, z] = e.pos.map(|x| x as f64);
    if (l.game_time(h)? + e.pos[0] as i64 + e.pos[2] as i64) % 4 != 0 {
        return None;
    }
    // A loop on the bank reaches a fish just below the waterline.
    // Ground game must actually step inside the trap.
    for a in l.entities_in(
        h,
        [x - 0.65, y - 1., z - 0.65],
        [x + 1.65, y + 0.65, z + 1.65],
    )? {
        let Some(k) = a.kind(h) else { continue };
        let id = k.id(h);
        if !hunt::small(&id) || a.is_alive(h) != Some(true) {
            continue;
        }
        if !hunt::fish(&id) {
            let [u, v, w] = a.position(h)?;
            if !(x..x + 1.).contains(&u) || !(z..z + 1.).contains(&w) || (v - y).abs() > 0.65 {
                continue;
            }
        }
        if l.block_state(h, e.pos)?.block().id(h) != SNARE {
            return None;
        }
        if hunt::fish(&id) {
            let fish = stack(h, &id, 1)?;
            if !a.discard(h) {
                return None;
            }
            let _ = l.pop_resource(h, e.pos, fish);
        } else {
            let body = hunt::carcass::spawn(h, a, &id, &[])?;
            if !a.discard(h) {
                body.discard(h);
                return None;
            }
        }
        l.remove_block(h, e.pos, false);
        let _ = l.play_sound(
            h,
            "minecraft:block.tripwire.click_on",
            [x, y, z],
            SoundSource::Blocks,
            1.,
            0.75,
        );
        break;
    }
    Some(())
}
fn shelter([x, y, z]: Pos) -> Vec<(Pos, &'static str)> {
    let mut parts = vec![];
    for dx in [-1, 1] {
        for dy in 0..2 {
            parts.push(([x + dx, y + dy, z], POST));
        }
    }
    for dx in -1..=1 {
        for dz in -1..=1 {
            parts.push(([x + dx, y + 2, z + dz], ROOF));
        }
    }
    parts
}
fn place(h: &mut dyn ServerHost, p: PlayerRef, l: LevelRef, base: Pos, item: &str) -> Option<bool> {
    let [x, y, z] = base;
    let at = [x, y + 1, z];
    let parts = if item == KIT {
        shelter(at)
    } else {
        vec![(at, item)]
    };
    if !l.block_face_sturdy(h, base, BlockFace::Up, SupportType::Full)? {
        return Some(false);
    }
    let mut plan = vec![];
    for (pos, name) in parts {
        if !p.may_interact(h, pos)? || l.block_state(h, pos)?.block().id(h) != "minecraft:air" {
            return Some(false);
        }
        if name == POST
            && pos[1] == y + 1
            && !l.block_face_sturdy(h, [pos[0], y, pos[2]], BlockFace::Up, SupportType::Full)?
        {
            return Some(false);
        }
        plan.push((pos, h.block_state_id(name)?));
    }
    // Validate the entire footprint before touching the world. Only undo our own writes.
    let mut placed = 0;
    for &(pos, state) in &plan {
        if l.set_block(
            h,
            pos,
            state,
            BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
        ) != Ok(true)
        {
            break;
        }
        placed += 1;
    }
    let mut ready = placed == plan.len();
    if ready && item == SNARE {
        let mut nbt = Compound::default();
        nbt.insert(
            "dimension".into(),
            Tag::String(p.dimension(h)?.to_string().as_str().into()),
        );
        ready = h
            .block_entity(l, at)
            .and_then(|b| b.replace_data(h, nbt).ok())
            .is_some();
    }
    if !ready {
        for &(pos, state) in &plan[..placed] {
            if l.block_state(h, pos) == Some(state) {
                l.remove_block(h, pos, false);
            }
        }
    }
    Some(ready)
}
pub fn covered(h: &dyn Host, l: LevelRef, [x, y, z]: Pos) -> bool {
    (1..=2).any(|dy| {
        l.block_state(h, [x, y + dy, z])
            .is_some_and(|s| s.block().id(h) == ROOF)
    })
}
pub fn raining(h: &dyn Host, l: LevelRef, pos: Pos) -> Option<bool> {
    Some(l.is_raining_at(h, pos)? && !covered(h, l, pos))
}
fn open_fire(stage: &str) -> bool {
    matches!(stage, "roaring" | "coals")
}
// A covered mat can see a fire outside the overhang. A hearth in the
// next room, or on another level of a cave, cannot keep this spot warm.
pub(super) fn warm(h: &dyn Host, l: LevelRef, pos: Pos) -> bool {
    let from = pos.map(|n| n as f64 + 0.5);
    l.block_entities(h, pos.map(|v| v - 6), pos.map(|v| v + 7))
        .is_some_and(|near| {
            near.into_iter().any(|b| {
                if b.id != "civilization:hearth"
                    || (0..3).map(|i| (pos[i] - b.pos[i]).pow(2)).sum::<i32>() > 36
                {
                    return false;
                }
                let Some(state) = l.block_state(h, b.pos) else {
                    return false;
                };
                if !state
                    .property(&h.block_states(), "stage")
                    .ok()
                    .flatten()
                    .is_some_and(open_fire)
                {
                    return false;
                }
                let end = b.pos.map(|n| n as f64 + 0.5);
                l.clip(h, from, end, ClipBlock::Collider, ClipFluid::None)
                    .is_some_and(|hit| hit.miss || hit.block == b.pos)
            })
        })
}

fn bedding(h: &dyn Host, l: LevelRef, pos: Pos) -> bool {
    l.block_state(h, pos)
        .is_some_and(|s| matches!(s.block().id(h).as_str(), MAT | HIDE))
}

fn problem(h: &dyn Host, l: LevelRef, pos: Pos) -> Option<&'static str> {
    if !night(h, l) {
        return Some("action.civilization.rest.night");
    }
    if threat(h, l, pos) {
        return Some("action.civilization.rest.threat");
    }
    let [x, y, z] = pos;
    if raining(h, l, [x, y + 1, z]) != Some(false) {
        return Some("action.civilization.rest.wet");
    }
    None
}

// Vanilla overwrites the action bar with the sleeping player count
// during wake-up. Show the explanation once the player is standing.
fn wake(h: &mut dyn ServerHost, p: PlayerRef, l: LevelRef, key: &'static str) {
    let time = l.game_time(h).unwrap_or_default();
    let _ = WAKE.set(h.attachments(), Holder::Player(p.uuid()), Some((time, key)));
}
pub(super) fn wake_notice(h: &mut dyn ServerHost, p: PlayerRef, now: i64) {
    let holder = Holder::Player(p.uuid());
    if let Ok(Some(Some((at, key)))) = WAKE.get_existing(h.attachments(), holder)
        && now > at
    {
        let _ = WAKE.remove(h.attachments(), holder);
        if now - at <= 10 {
            let _ = p.action_bar(h, tr(key));
        }
    }
}

pub fn sleep(h: &mut dyn ServerHost, e: &CanContinueSleepingEvent) -> Option<bool> {
    let p = h.player(e.entity)?;
    let l = p.level(h)?;
    if !bedding(h, l, e.pos) {
        return None;
    }
    if let Some(key) = problem(h, l, e.pos) {
        if key != "action.civilization.rest.night" {
            wake(h, p, l, key);
        }
        return Some(false);
    }
    // The game counts deep sleep at 100 ticks. Without a fire, let the
    // sleeper doze briefly, then interrupt the skip without spawning a mob.
    if p.sleep_timer(h).unwrap_or(DOZE) >= DOZE && !warm(h, l, e.pos) {
        let safe = l.difficulty(h) == Some("peaceful");
        if !safe {
            let sound = if l
                .biome_at(h, e.pos)
                .is_some_and(|b| b.contains("savanna") || b.contains("badlands"))
            {
                "civilization:entity.hyena.warn"
            } else {
                "civilization:entity.dire_wolf.warn"
            };
            let _ = l.play_sound(
                h,
                sound,
                e.pos.map(|n| n as f64 + 0.5),
                SoundSource::Hostile,
                0.75,
                0.85,
            );
        }
        let key = if safe {
            "action.civilization.rest.fire"
        } else {
            "action.civilization.rest.wake"
        };
        wake(h, p, l, key);
        return Some(false);
    }
    Some(true)
}
pub fn deep_sleep(h: &mut dyn ServerHost, player: u128) {
    if let Some(p) = h.player(player)
        && let Some(l) = p.level(h)
        && let Some(pos) = LivingRef::new(p.entity()).sleeping_pos(h)
        && bedding(h, l, pos)
        && warm(h, l, pos)
        && problem(h, l, pos).is_none()
    {
        journal::practice(h, p, "rest");
    }
}
fn night(h: &dyn Host, l: LevelRef) -> bool {
    l.dimension()
        .id(h)
        .is_some_and(|id| id == "minecraft:overworld")
        && l.day_time(h)
            .is_some_and(|n| (12500..23500).contains(&n.rem_euclid(24000)))
}
fn threat(h: &dyn Host, l: LevelRef, pos: Pos) -> bool {
    let point = pos.map(|n| n as f64 + 0.5);
    l.entities_in(h, point.map(|v| v - 6.), point.map(|v| v + 6.))
        .is_some_and(|near| {
            near.into_iter().any(|a| {
                let kind = a.kind(h).and_then(|k| crate::wildlife::animal(&k.id(h)));
                kind.is_some()
                    && a.is_alive(h) == Some(true)
                    && (h.mob(a).is_some_and(|m| m.is_aggressive(h) == Some(true))
                        || (kind == Some(crate::wildlife::Species::Bear)
                            && l.difficulty(h) != Some("peaceful")))
            })
        })
}
pub fn click(h: &mut dyn ServerHost, e: &RightClickBlockEvent) -> Option<()> {
    if e.click.hand != Hand::Main {
        return None;
    }
    let p = h.player(e.click.player)?;
    let l = p.level(h)?;
    let pos = e.click.pos;
    if p.is_spectator(h)? || !p.may_interact(h, pos)? {
        return None;
    }
    let id = e.click.stack.map(|s| s.item().id(h)).unwrap_or_default();
    if id.is_empty() && bedding(h, l, pos) {
        if let Some(key) = problem(h, l, pos) {
            let _ = p.action_bar(h, tr(key));
        } else {
            let living = LivingRef::new(p.entity());
            // Single mats have no second bed block. On engines that require
            // both halves, use the normal sleeping pose and sleep timer.
            let occupied = l
                .online_players(h)?
                .into_iter()
                .any(|other| LivingRef::new(other.entity()).sleeping_pos(h) == Some(pos));
            if !occupied && (living.start_sleeping(h, pos) || living.set_sleeping_pos(h, pos)) {
                if !warm(h, l, pos) {
                    let _ = p.action_bar(h, tr("action.civilization.rest.fire"));
                }
            } else {
                let _ = p.action_bar(h, tr("action.civilization.rest"));
            }
        }
        return Some(());
    }
    if !matches!(id.as_str(), KIT | SNARE | MAT | HIDE) || e.click.hit.face != [0, 1, 0] {
        return None;
    }
    if place(h, p, l, pos, &id) != Some(true) {
        let _ = p.action_bar(h, tr("action.civilization.place"));
        return Some(());
    }
    if !p.is_creative(h)? {
        let _ = LivingRef::new(p.entity()).set_hand_item(
            h,
            Hand::Main,
            e.click.stack?.clone().shrink(1),
        );
    }
    journal::practice(h, p, if id == SNARE { "trap" } else { "camp" });
    Some(())
}
#[test]
fn only_sustained_open_fire_guards_the_mat() {
    assert!(open_fire("roaring") && open_fire("coals"));
    for stage in ["unlit", "small", "banked", "hot_ash", "ash"] {
        assert!(!open_fire(stage));
    }
}
#[test]
fn shelter_has_a_solid_roof_and_dry_floor_space() {
    let parts = shelter([1, 1, 1]);
    assert_eq!(parts.len(), 13);
    for x in 0..3 {
        for z in 0..3 {
            assert!(parts.contains(&([x, 3, z], ROOF)));
        }
    }
    assert!(parts.iter().all(|(p, _)| p[0] != 1 || p[1] == 3));
}
