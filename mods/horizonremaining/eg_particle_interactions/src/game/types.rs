// `RandomDistributionEmitter` and `ArcEmitter`: particles that only emit.

use std::sync::Arc;

use mod_eg_particle_interactions::config;
use mod_eg_particle_interactions::data::{Appearance, Behaviour, Components, RuleSet, mod_id};
use mod_eg_particle_interactions::serde_json::Value;

use super::pi_emit_eg_particle_interactions as emit;
use super::pi_particles_eg_particle_interactions::{self as particles, Context, Particle, with_random};
use super::pi_resources_eg_particle_interactions::Pack;
use crate::game::Game;

/// `RandomDistributionEmitterOptions`
pub(super) struct Distribution {
    pub repeat: i32,
    pub interval: i32,
    pub amount: i32,
    pub first_tick: bool,
    pub dimensions: [f32; 3],
    pub variance: [f32; 3],
    pub rules: Arc<RuleSet>,
}

impl Distribution {
    pub fn new(repeat: i32, interval: i32, amount: i32, rules: Arc<RuleSet>) -> Self {
        Self { repeat, interval, amount, first_tick: true, dimensions: [0.0; 3], variance: [0.0; 3], rules }
    }
}

/// `ArcEmitterOptions`
pub(super) struct Arc_ {
    pub length: i32,
    pub splits: i32,
    pub angle_variance: i32,
    pub repeat: i32,
    pub interval: i32,
    pub angle_x: Option<i32>,
    pub angle_y: Option<i32>,
    pub rules: Arc<RuleSet>,
}

impl Arc_ {
    pub fn new(rules: Arc<RuleSet>) -> Self {
        Self { length: 5, splits: 2, angle_variance: 45, repeat: 5, interval: 1, angle_x: None, angle_y: None, rules }
    }
}

#[derive(Clone)]
pub(super) enum Emitting {
    Distribution {
        size: [f32; 3],
        speed: [f64; 3],
        interval: i32,
        amount: i32,
        first_tick: bool,
        variance: [f32; 3],
        rules: Arc<RuleSet>,
    },
    Arc {
        length: i32,
        splits: i32,
        angle_variance: i32,
        interval: i32,
        angles: (f32, f32),
        rules: Arc<RuleSet>,
        segments: Vec<([f64; 3], [f32; 3])>,
    },
}

fn emitter_particle(game: &mut Game<'_>, pack: &Arc<Pack>, context: Context, position: [f64; 3]) -> Particle {
    let appearance = Arc::new(Appearance::missing("missing_appearance"));
    let mut p = Particle::new(
        game,
        pack,
        &Components::default(),
        Behaviour::Simple,
        appearance,
        context,
        position,
        [0.0; 3],
    );
    p.velocity = [0.0; 3];
    p
}

pub(super) fn distribution(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    options: Distribution,
    context: Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    let mut p = emitter_particle(game, pack, context, position);
    p.set_lifetime(options.interval * options.repeat);
    for i in 0..3 {
        p.position[i] -= f64::from(options.dimensions[i] / 2.0);
    }
    p.emitting = Some(Box::new(Emitting::Distribution {
        size: options.dimensions,
        speed,
        interval: options.interval.max(1),
        amount: options.amount,
        first_tick: options.first_tick,
        variance: options.variance,
        rules: options.rules,
    }));
    particles::add(p);
}

pub(super) fn arc(game: &mut Game<'_>, pack: &Arc<Pack>, options: Arc_, context: Context, position: [f64; 3]) {
    let mut p = emitter_particle(game, pack, context, position);
    p.set_lifetime(options.repeat * options.interval);
    let angle = |fixed: Option<i32>| match fixed {
        Some(degrees) => (degrees as f32).to_radians(),
        None => (with_random(|r| mod_eg_particle_interactions::data::Rand::float(r)) * 360.0).to_radians(),
    };
    let angles = (angle(options.angle_x), angle(options.angle_y));
    let segments = split(p.position, options.length, options.splits, options.angle_variance, angles);
    p.emitting = Some(Box::new(Emitting::Arc {
        length: options.length,
        splits: options.splits,
        angle_variance: options.angle_variance,
        interval: options.interval.max(1),
        angles,
        rules: options.rules,
        segments,
    }));
    particles::add(p);
}

fn float() -> f32 {
    with_random(|r| mod_eg_particle_interactions::data::Rand::float(r))
}

/// `calculateSplits`: a chain of segments from the emitter.
fn split(start: [f64; 3], length: i32, splits: i32, variance: i32, angles: (f32, f32)) -> Vec<([f64; 3], [f32; 3])> {
    let turn = |angle: f32| angle + ((float() - 0.5) * variance as f32 * 2.0).to_radians();
    let mut out = Vec::new();
    let mut from = start;
    for _ in 0..splits {
        let (pitch, yaw) = (turn(angles.0), turn(angles.1));
        let d = [(-yaw).sin() * pitch.cos(), -pitch.sin(), (-yaw).cos() * pitch.cos()].map(|c| c * 0.0625);
        out.push((from, d));
        from = std::array::from_fn(|i| from[i] + f64::from(d[i] * length as f32));
    }
    out
}

/// `AbstractEmitterParticle.tick`
pub(super) fn tick(particle: &mut Particle, game: &mut Game<'_>, pack: &Arc<Pack>) {
    let age = particle.age;
    particle.age += 1;
    if age >= particle.lifetime {
        particle.removed = true;
        return;
    }
    let context = particle.context.clone();
    let origin = particle.position;
    if config::with(|c| c.general.debug_emitter_bounds) {
        let size = match particle.emitting.as_deref() {
            Some(Emitting::Distribution { size, .. }) => *size,
            _ => [0.0; 3],
        };
        for (colour, at) in [
            ([1.0, 0.0, 0.0, 1.0], origin),
            ([0.0, 1.0, 0.0, 1.0], std::array::from_fn(|i| origin[i] + f64::from(size[i]))),
        ] {
            let mut options = horizon_client::particles::ParticleOptions::simple(horizon_client::particles::ParticleType::Dust);
            options.color = colour;
            options.scale = 0.5;
            game.particles.add(&options, at, [0.0; 3]);
        }
    }
    let Some(mut emitting) = particle.emitting.take() else { return };
    let age_percent = particle.age_percent();
    match &mut *emitting {
        Emitting::Distribution { size, speed, interval, amount, first_tick, variance, rules } => {
            if (particle.age - i32::from(*first_tick)) % *interval == 0 {
                for _ in 0..*amount {
                    let at: [f64; 3] = std::array::from_fn(|i| origin[i] + f64::from(size[i] * float()));
                    let emitter = emit::choose(game, pack, rules, &context).clone();
                    let v: [f64; 3] = std::array::from_fn(|i| {
                        speed[i] + f64::from(float() * variance[i] - variance[i] / 2.0)
                    });
                    emit::emit(game, pack, &emitter, &context, at, v);
                }
            }
        }
        Emitting::Arc { length, splits, angle_variance, interval, angles, rules, segments } => {
            for (from, d) in segments.iter() {
                for i in 0..*length {
                    if float() <= age_percent {
                        continue;
                    }
                    let at: [f64; 3] = std::array::from_fn(|k| from[k] + f64::from(d[k] * i as f32));
                    let emitter = emit::choose(game, pack, rules, &context).clone();
                    emit::emit(game, pack, &emitter, &context, at, [0.0; 3]);
                }
            }
            if particle.age % *interval == 0 {
                *segments = split(origin, *length, *splits, *angle_variance, *angles);
            }
        }
    }
    particle.emitting = Some(emitting);
}

/// `EmitterRuleSetManager.INLINE_OR_REFERENCE_CODEC`
fn rules(pack: &Pack, v: &Value) -> Option<Arc<RuleSet>> {
    match v.get("emitter")? {
        Value::String(id) => Some(emit::rule_set(pack, &mod_id(id))),
        inline => RuleSet::parse(inline).ok().map(Arc::new),
    }
}

fn int(v: &Value, name: &str, default: i32) -> i32 {
    v.get(name).and_then(Value::as_i64).map_or(default, |n| n as i32)
}

fn vector(v: &Value, name: &str) -> [f32; 3] {
    let list = v.get(name).and_then(Value::as_array);
    std::array::from_fn(|i| list.and_then(|l| l.get(i)).and_then(Value::as_f64).unwrap_or(0.0) as f32)
}

/// The "distribution_emitter" of a data file.
pub(super) fn distribution_json(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    particle: &Value,
    context: &Context,
    position: [f64; 3],
    speed: [f64; 3],
) {
    let v = particle.get("emitter_options").unwrap_or(particle);
    let Some(rules) = rules(pack, v) else { return };
    let options = Distribution {
        repeat: int(v, "repeat", 1),
        interval: int(v, "interval", 1),
        amount: int(v, "amount_per_emission", 1),
        first_tick: v.get("emit_on_first_tick").and_then(Value::as_bool).unwrap_or(true),
        dimensions: vector(v, "dimensions"),
        variance: vector(v, "velocity_variance"),
        rules,
    };
    distribution(game, pack, options, context.clone(), position, speed);
}

/// The "arc_emitter" of a data file.
pub(super) fn arc_json(
    game: &mut Game<'_>,
    pack: &Arc<Pack>,
    particle: &Value,
    context: &Context,
    position: [f64; 3],
) {
    let v = particle.get("emitter_options").unwrap_or(particle);
    let Some(rules) = rules(pack, v) else { return };
    let angle = |name: &str| v.get(name).and_then(Value::as_i64).map(|n| n as i32);
    let options = Arc_ {
        length: int(v, "length", 5),
        splits: int(v, "splits", 2),
        angle_variance: int(v, "angle_variance", 45),
        repeat: int(v, "repeat", 5),
        interval: int(v, "interval", 1),
        angle_x: angle("initial_x_angle"),
        angle_y: angle("initial_y_angle"),
        rules,
    };
    arc(game, pack, options, context.clone(), position);
}
