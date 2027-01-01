// `Level.clip` for `RayTracing`, on the game's own block shapes, the darkness effect and Jade's
// client tick.

use super::*;

use horizon_core::geometry::Vec3;
use mod_jade_port::{BlockTarget, Clip, Native, Shapes};

struct Eyes<'a> {
    clip: Clip<'a>,
    darkness: f32,
    digs: [f32; 2],
    item: Option<mod_api::ItemStack>,
}

impl Native for Eyes<'_> {
    fn clip(&self) -> Clip<'_> {
        self.clip
    }
    fn darkness(&self) -> f32 {
        self.darkness
    }
    fn destroy_progress(&self) -> f32 {
        self.digs[0]
    }
    fn breaking_step(&self) -> f32 {
        self.digs[1]
    }
    fn clone_item(&self) -> Option<mod_api::ItemStack> {
        self.item.clone()
    }
}

/// The mod's own `log::` lines, written by the game's logger.
fn write_log(level: u8, line: &str) {
    match level {
        1 => log::error!("{line}"),
        2 => log::warn!("{line}"),
        _ => log::info!("{line}"),
    }
}

pub(in crate::game) fn tick(game: &mut Game<'_>) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| mod_jade_port::connect_log(write_log));
    let [looked, mined] = {
        let game = &*game;
        mod_jade_port::trace_client(game, &|from, to, shapes, fluids| clip(game, from, to, shapes, fluids))
    };
    let mut dig = |pos: Option<[i32; 3]>| pos.map_or(0.0, |p| game.destroy_progress(p));
    let digs = [dig(looked), dig(mined)];
    let item = looked.and_then(|p| game.acting_clone_stack(p, false)?.try_into_api().ok());
    let game = &*game;
    let clip = |from: [f64; 3], to: [f64; 3], shapes: Shapes, fluids: bool| clip(game, from, to, shapes, fluids);
    let darkness = game.darkness_lighting(game.clock.fraction() as f32).1;
    mod_jade_port::tick_client(game, &Eyes { clip: &clip, darkness, digs, item });
    if let Some(id) = mod_jade_port::seen::wanted() {
        hold(game, id);
    }
}

/// Age and equipment of the entity looked at on a server without Jade.
fn hold(game: &Game<'_>, id: u32) {
    let mob = game.mobs.iter().find(|m| m.id == id);
    let stand = game.armor_stands.iter().find(|a| a.id == id);
    let equipment = mob.map(|m| &m.extra.equipment).or_else(|| stand.map(|a| &a.equipment));
    mod_jade_port::seen::hold(mod_jade_port::seen::Held {
        id,
        baby: mob.is_some_and(|m| m.is_baby()),
        equipment: equipment
            .into_iter()
            .flat_map(|e| e.iter())
            .map(|s| s.as_ref().and_then(|s| s.try_into_api().ok()))
            .collect(),
    });
}

pub(in crate::game) fn packet(game: &Game<'_>, packet: &horizon_protocol::packets::play::Clientbound) {
    use horizon_protocol::entity_data::Value;
    use horizon_protocol::packets::play::Clientbound as C;
    use mod_jade_port::seen;
    match packet {
        C::Login(_) | C::Respawn(_) => seen::clear(),
        C::AddEntity(p) => seen::forget(p.id),
        C::RemoveEntities(p) => p.ids.iter().for_each(|id| seen::forget(*id)),
        C::SetEntityData(p) => {
            for (index, _, value) in &p.values {
                match (*index, value) {
                    (7, Value::Int(ticks)) => seen::frozen(p.id, *ticks),
                    (9, Value::Float(health)) => seen::health(p.id, *health),
                    _ => {}
                }
            }
        }
        C::EntityEvent(p) if p.event == 3 => seen::health(p.id, 0.0),
        C::UpdateAttributes(p) => {
            for (index, (_, name)) in seen::ATTRIBUTES.into_iter().enumerate() {
                let Some(id) = game.motion.attributes.id(name) else { continue };
                let Some(s) = p.values.iter().find(|v| v.attribute == id.registry_id()) else { continue };
                // `AttributeInstance.getValue`; the horse lines read `getBaseValue`.
                let amounts = |op: i32| s.modifiers.iter().filter(move |m| m.operation == op).map(|m| m.amount);
                let base = s.base + amounts(0).sum::<f64>();
                let value = base + amounts(1).map(|a| base * a).sum::<f64>();
                let value = amounts(2).fold(value, |v, a| v * (1.0 + a));
                seen::attribute(p.id, index, if index < 2 { value } else { s.base });
            }
        }
        _ => {}
    }
}

fn clip(game: &Game<'_>, from: [f64; 3], to: [f64; 3], shapes: Shapes, fluids: bool) -> Option<BlockTarget> {
    let way: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let reach = way.iter().map(|v| v * v).sum::<f64>().sqrt();
    if reach < 1.0e-7 {
        return None;
    }
    let dir = way.map(|v| v / reach);
    let outline = |fluids: bool| {
        let hit = game.clip_ray_fluids(from, dir, reach, fluids)?;
        Some(BlockTarget { pos: hit.pos, hit: mod_api::BlockHit::new(hit.point, hit.face, hit.inside) })
    };
    if shapes == Shapes::Outline {
        return outline(fluids);
    }
    let v = |a: [f64; 3]| Vec3::new(a[0], a[1], a[2]);
    let hit = horizon_client::arrows::clip_block_hit(&game.world, game.res.facts(), game.res.collision(), v(from), v(way));
    let solid = hit.map(|(at, pos, face)| BlockTarget {
        pos: [pos.x, pos.y, pos.z],
        hit: mod_api::BlockHit::new([at.x, at.y, at.z], face, false),
    });
    // The fluid half of the clip: the outline ray stops at a fluid no later than Java's would.
    let fluid = if fluids { outline(true) } else { None };
    let fluid = fluid.filter(|t| {
        let state = game.world.block(t.pos[0], t.pos[1], t.pos[2]);
        game.res.facts().get(state).fluid != horizon_client::blocks::Fluid::None
    });
    let far = |t: &BlockTarget| (0..3).map(|i| (t.hit.point[i] - from[i]).powi(2)).sum::<f64>();
    match (solid, fluid) {
        (Some(a), Some(b)) => Some(if far(&b) < far(&a) { b } else { a }),
        (a, b) => a.or(b),
    }
}
