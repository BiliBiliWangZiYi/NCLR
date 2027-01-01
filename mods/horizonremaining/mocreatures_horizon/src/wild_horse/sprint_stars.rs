use mod_api::{
    EntityRef, ModParticle, ParticleKey, ParticleOptions, ParticleProvider, ParticleProviders,
    RandomSource, Registrar, ServerHost,
};
use std::sync::{Arc, OnceLock};

const COLORS: [(&str, [u8; 3]); 10] = [
    ("mocreatures_horizon:horse_sprint_gold", [255, 236, 139]),
    ("mocreatures_horizon:horse_sprint_blue", [30, 144, 255]),
    ("mocreatures_horizon:horse_sprint_pink", [255, 105, 180]),
    ("mocreatures_horizon:horse_sprint_lime", [188, 238, 104]),
    ("mocreatures_horizon:horse_sprint_black", [110, 123, 139]),
    ("mocreatures_horizon:horse_sprint_red", [194, 29, 34]),
    ("mocreatures_horizon:horse_sprint_dark_blue", [63, 45, 255]),
    ("mocreatures_horizon:horse_sprint_cyan", [69, 146, 145]),
    ("mocreatures_horizon:horse_sprint_green", [90, 136, 43]),
    ("mocreatures_horizon:horse_sprint_orange", [218, 40, 0]),
];
static KEYS: OnceLock<[ParticleKey; COLORS.len()]> = OnceLock::new();

pub fn register(registrar: &mut dyn Registrar) {
    let _ = KEYS.set(COLORS.map(|(name, _)| registrar.particle_key(name)));
}

pub fn register_providers(providers: &mut dyn ParticleProviders) {
    for (name, color) in COLORS {
        providers.register(name.into(), Arc::new(Star(color.map(|value| f32::from(value) / 256.0))));
    }
}

pub fn emit(host: &mut dyn ServerHost, body: EntityRef, breed: &super::Breed) {
    let index = match breed.number {
        36 | 50 => 0,
        51..=59 => usize::from(breed.number - 50),
        _ => return,
    };
    let Some(key) = KEYS.get().map(|keys| keys[index]) else { return; };
    let Some(level) = body.level(host) else { return; };
    if !level.game_time(host).is_some_and(|tick| tick % 2 == 0) { return; }
    let Some([x, y, z]) = body.position(host) else { return; };
    let Some([min, max]) = body.bounding_box(host) else { return; };
    let height = max[1] - min[1];
    let Some(Some(samples)) = level.with_random(host, |random| {
        (random.next_int_bound(2) == Ok(1)).then(|| {
            [[0.0; 4]; 3].map(|_| std::array::from_fn(|_| f64::from(random.next_float())))
        })
    }) else { return; };
    let options = ParticleOptions::simple(key);
    for [rise, side_x, side_z, lift] in samples {
        let at = [x, y + height * rise, z];
        let velocity = [(side_x - 0.5) * 0.1, 0.05 + lift * 0.4, (side_z - 0.5) * 0.1];
        let _ = level.send_particles(host, &options, None, at, velocity, 1.0, 0);
    }
}

struct Star([f32; 3]);

impl ParticleProvider for Star {
    fn tick(&self, particle: &mut ModParticle) {
        if particle.age == 1 {
            let seed = (particle.velocity[0] * 10.0 + 0.5).clamp(0.0, 1.0);
            particle.lifetime = (64.0 / (0.2 + seed * 0.8)) as i32;
            particle.state[0] = seed * std::f64::consts::TAU;
        }
        particle.size *= 0.995;
        particle.velocity[1] -= 0.03;
        for (position, (velocity, friction)) in particle.position.iter_mut()
            .zip(particle.velocity.iter_mut().zip([0.9, 0.2, 0.9]))
        {
            *position += *velocity;
            *velocity *= friction;
        }
        let brightness = 0.95 + 0.25 * (particle.state[0] + f64::from(particle.age)).sin() as f32;
        for (component, tint) in particle.rgba.iter_mut().zip(self.0) {
            *component = (tint * brightness).min(1.0);
        }
    }
}
