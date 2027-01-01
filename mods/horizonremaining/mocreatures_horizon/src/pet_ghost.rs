use mod_api::{BlockEntityDrawContext, Compound, CubeFace, EntityRef, EntityRenderState, RandomSource, ServerHost, Tag};

const IDENTITY: &[&str] = &["CustomName", "CustomNameVisible"];

pub fn raise(host: &mut dyn ServerHost, original: EntityRef, ghost: &str, health: f32, juvenile_ticks: i32) {
    let Some(owner) = host.living(original).and_then(|living| living.owner(host)) else { return; };
    let Some(level) = original.level(host) else { return; };
    if level.with_random(host, |random| random.next_int_bound(4) == Ok(0)) != Some(true) { return; }
    let Some(at) = original.position(host) else { return; };
    let Some(dimension) = level.dimension().id(host) else { return; };
    let mut state = original.nbt(host).map_or_else(Compound::default, |data| super::animal_amulet::copy(&data, IDENTITY));
    super::animal_amulet::set_owner(&mut state, owner);
    state.insert("Age".into(), Tag::Int(-juvenile_ticks));
    state.insert("Health".into(), Tag::Float(health.to_bits()));
    let _ = host.summon(&dimension, ghost, at, state);
}

const FAINT: [&str; 4] = [
    "mocreatures_horizon:particle/ghost_cat_15",
    "mocreatures_horizon:particle/ghost_cat_22",
    "mocreatures_horizon:particle/ghost_cat_28",
    "mocreatures_horizon:particle/ghost_cat_35",
];

const HORSE: [&str; 4] = [
    "mocreatures_horizon:particle/ghost_horse_30",
    "mocreatures_horizon:particle/ghost_horse_40",
    "mocreatures_horizon:particle/ghost_horse_50",
    "mocreatures_horizon:particle/ghost_horse_60",
];

pub fn sprite(state: &EntityRenderState, horse: bool) -> &'static str {
    let interval = if horse { 60.0 } else { 30.0 };
    let frame = (state.age / interval).max(0.0) as u32;
    let step = ((frame.wrapping_mul(2_654_435_761) >> 16) + state.id) as usize & 3;
    if horse { HORSE[step] } else { FAINT[step] }
}

pub fn cube(
    draw: &mut dyn BlockEntityDrawContext, sprite: &str, from: [f32; 3], to: [f32; 3], tint: u32,
) -> bool {
    let face = CubeFace::new(sprite).with_uv([0.0, 0.0, 16.0, 16.0]);
    let tint = (tint & 0xfcfcfc) / 4 * 3;
    draw.cube(from.map(|v| v * 16.0), to.map(|v| v * 16.0), [Some(face); 6], tint)
}
