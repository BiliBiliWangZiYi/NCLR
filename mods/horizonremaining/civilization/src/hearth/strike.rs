//! Server accepts one stroke per second. Resolve contact half-way through,
// checking both hands and the hearth again before spending any material.
use super::*;
use std::hash::{BuildHasher, RandomState};
use std::sync::Mutex;

const DURATION: i32 = 20;
const HIT: i32 = 10;
const PYRITE: &str = "civilization:pyrite";
const FLINT: &str = "minecraft:flint";

#[derive(PayloadCodec)]
struct Stroke {
    yaw: f32,
    x: i32,
    y: i32,
    z: i32,
    ticks: i32,
    entity: i32,
    left: bool,
}
static SEND: OnceLock<ToClient<Stroke>> = OnceLock::new();
#[derive(Clone, Copy)]
struct Motion {
    first_person: bool,
    reach: f32,
    rise: f32,
    yaw: f32,
    pos: [i32; 3],
    duration: f32,
    id: u32,
    left: bool,
    start: u64,
    phase: f32,
}
static MOTIONS: Mutex<Vec<Motion>> = Mutex::new(Vec::new());
static ACTIVE: Mutex<Vec<Strike>> = Mutex::new(Vec::new());
#[derive(Clone)]
struct Strike {
    player: u128,
    dimension: String,
    pos: [i32; 3],
    age: i32,
}

pub fn register(r: &mut dyn Registrar) {
    let mut handlers = r.payload_handlers();
    let mut channels = handlers.registrar("1");
    let _ = SEND
        .set(channels.play_to_client_typed(PayloadId("civilization:fire_strike".into()), receive));
}

fn receive(msg: Stroke, ctx: &mut dyn IPayloadContext) -> Result<(), String> {
    let h = ctx.client_host().map_err(|e| format!("{e:?}"))?;
    let id = msg.entity as u32;
    let mut list = MOTIONS.lock().unwrap();
    list.retain(|m| m.id != id);
    if msg.ticks == 0 {
        return Ok(());
    }
    list.push(Motion {
        first_person: false,
        reach: 1.,
        rise: 0.,
        yaw: msg.yaw,
        pos: [msg.x, msg.y, msg.z],
        duration: msg.ticks as f32 / 20.,
        id,
        left: msg.left,
        start: h.millis(),
        phase: 0.,
    });
    Ok(())
}

pub fn reset() {
    ACTIVE.lock().unwrap().clear();
}

pub fn begin(h: &mut dyn ServerHost, p: PlayerRef, pos: [i32; 3]) -> Option<()> {
    let player = p.uuid();
    let dimension = p.dimension(h)?.to_string();
    {
        let mut active = ACTIVE.lock().unwrap();
        if active.iter().any(|a| a.player == player) {
            return Some(());
        }
        active.push(Strike {
            player,
            dimension,
            pos,
            age: 0,
        });
    }
    animate(h, p, DURATION, pos);
    Some(())
}
pub fn animate(h: &mut dyn ServerHost, p: PlayerRef, ticks: i32, [x, y, z]: [i32; 3]) {
    let left = p.entity().main_arm(h) == Some(MainHand::Left);
    if let Some(tx) = SEND.get() {
        let stroke = Stroke {
            yaw: p.entity().rotation(h).map_or(0., |r| r[0]),
            x,
            y,
            z,
            ticks,
            entity: p.entity().id() as i32,
            left,
        };
        let _ = tx.send(h, p, &stroke);
        let _ = tx.send_tracking_entity(h, p.entity(), &stroke);
    }
}

impl Strike {
    fn advance(&mut self) -> bool {
        self.age += 1;
        self.age == HIT
    }
}

pub fn tick(h: &mut dyn ServerHost) {
    let mut hits = vec![];
    {
        let mut active = ACTIVE.lock().unwrap();
        active.retain_mut(|a| {
            if a.advance() {
                hits.push(a.clone());
            }
            a.age < DURATION
        });
    }
    for hit in hits {
        impact(h, hit);
    }
}

fn impact(h: &mut dyn ServerHost, hit: Strike) -> Option<()> {
    let p = h.player(hit.player)?;
    let l = p.level(h)?;
    let pos = hit.pos;
    let [x, y, z] = pos.map(f64::from);
    let [a, b, c] = p.entity().position(h)?;
    let living = LivingRef::new(p.entity());
    let stone = living.hand_item(h, Hand::Main)?;
    if p.dimension(h)?.to_string() != hit.dimension
        || !p.entity().is_alive(h)?
        || p.is_spectator(h)?
        || !p.may_interact(h, pos)?
        || (x + 0.5 - a).powi(2) + (y + 0.3 - b).powi(2) + (z + 0.5 - c).powi(2) > 36.
        || stone.item().id(h) != PYRITE
        || living.hand_item(h, Hand::Off)?.item().id(h) != FLINT
        || l.block_state(h, pos)?.block() != KEYS.get()?.block
    {
        return None;
    }
    let be = h.block_entity(l, pos)?;
    let mut f = Fire::read(&be.data(h)?);
    let (_, speed) = climate(h, l, pos);
    if !f.tinder.sparks() || speed == 0 || f.wood == 0 {
        return None;
    }
    let before = f.strike_progress;
    let lit = f.strike(speed);
    if !be.replace_data(h, f.save()).ok()? {
        return None;
    }
    if lit {
        super::pioneer(h, p, l);
        crate::journal::result(h, p, PYRITE, Some("spark"));
        if !p.is_creative(h)? {
            let _ = living.set_hand_item(h, Hand::Main, stone.shrink(1));
        }
        let _ = h.set_block_property(pos, "stage", f.stage());
    }
    let at = [x + 0.5, y + 0.32, z + 0.5];

    let _ = l.play_sound(
        h,
        "minecraft:item.flintandsteel.use",
        at,
        SoundSource::Blocks,
        0.65,
        1.3,
    );
    let _ = l.play_sound(
        h,
        "minecraft:block.stone.hit",
        at,
        SoundSource::Blocks,
        0.82,
        1.52,
    );
    let count = spark_count(before, f.strike_progress, lit);
    if count > 0 {
        let spark = ParticleOptions::simple(KEYS.get()?.spark);
        let eye = p.entity().eye_position(h)?;
        let [yaw, pitch] = p.entity().rotation(h)?;
        let left = p.entity().main_arm(h) == Some(MainHand::Left);
        let (origin, velocities) = spray(eye, at, yaw, pitch, left, count, RandomState::new());
        for velocity in velocities {
            // A zero-count packet emits one particle with the exact supplied velocity.
            let _ = l.send_particles(h, &spark, None, origin, velocity, 1., 0);
        }
    }
    Some(())
}

// Map the first stroke to zero and reserve the full burst for ignition,
// which clears the stored progress. Tinder and humidity change the step.
fn spark_count(before: i32, after: i32, lit: bool) -> i32 {
    if lit {
        return 5;
    }
    let span = (IGNITION - (after - before)).max(1);
    ((before * 5 + span / 2) / span).clamp(0, 4)
}

fn spray(
    eye: [f64; 3],
    target: [f64; 3],
    yaw: f32,
    pitch: f32,
    left: bool,
    count: i32,
    rng: RandomState,
) -> ([f64; 3], impl Iterator<Item = [f64; 3]>) {
    let (sy, cy) = f64::from(yaw).to_radians().sin_cos();
    let (sp, cp) = f64::from(pitch.clamp(-20., 80.)).to_radians().sin_cos();
    let forward = [-sy * cp, -sp, cy * cp];
    let down = [sy * sp, -cp, -cy * sp];
    // Off hand sweeps across the body toward the dominant hand.
    let side = if left { -1. } else { 1. };
    let across = [-cy * side, 0., -sy * side];
    let origin = std::array::from_fn(|i| eye[i] + 0.86 * forward[i] + 0.025 * down[i]);
    // Rotate a set of jittered sectors per stroke. In the view plane the
    // short axis tilts into depth when the player looks down at the pile.
    let sample = move |i| (rng.hash_one(i) >> 11) as f64 / (1u64 << 53) as f64;
    let rotation = sample(0);
    let velocities = (0..count).map(move |n| {
        let (x, y, ticks) = if n == 0 {
            (0., 0., 8.) // Keep one spark aimed at the tinder.
        } else {
            let sector = f64::from(n - 1) + 0.65 * sample(3 * n);
            let angle = std::f64::consts::TAU * (rotation + sector / f64::from(count - 1));
            let radius = (0.32 + 0.68 * sample(3 * n + 1)).sqrt();
            (
                0.41 * radius * angle.cos(),
                0.27 * radius * angle.sin(),
                7. + 2. * sample(3 * n + 2),
            )
        };
        let mut v =
            std::array::from_fn(|i| (target[i] - origin[i] + x * across[i] + y * down[i]) / ticks);
        // strike_spark.json applies gravity before each move, with no drag.
        v[1] += 0.04 * 0.4 * (ticks + 1.) / 2.;
        v
    });
    (origin, velocities)
}

pub fn clear() {
    MOTIONS.lock().unwrap().clear();
}
pub fn frame(h: &dyn ClientHost) {
    let now = h.millis();
    MOTIONS.lock().unwrap().retain_mut(|m| {
        m.phase = now.saturating_sub(m.start) as f32 / 1000.;
        if m.duration > 1.
            && let Some([x, y, z]) = h.entity(m.id).and_then(|entity| entity.position(h))
        {
            m.first_person = h.camera_type().is_first_person()
                && h.camera_entity().is_some_and(|entity| entity.id() == m.id);
            let dx = (m.pos[0] as f64 + 0.5 - x) as f32;
            let dz = (m.pos[2] as f64 + 0.5 - z) as f32;
            m.reach = dx.hypot(dz);
            m.rise = (m.pos[1] as f64 - y) as f32;
            if m.reach > 0.1 {
                m.yaw = (-dx).atan2(dz).to_degrees();
            }
        }
        m.phase < m.duration
    });
}
fn motion(id: u32) -> Option<Motion> {
    MOTIONS.lock().unwrap().iter().find(|m| m.id == id).copied()
}

pub fn body(e: &mut RenderFirstPersonBodyEvent) {
    let Some(m) = motion(e.player.id) else { return };
    e.body.show = true;
    let (sin, cos) = e.player.yaw.to_radians().sin_cos();
    let pitch = e.player.pitch.to_radians();
    // When looking straight down keep both shoulders below the camera frustum.
    let steep = ease((e.player.pitch - 24.) / 40.);
    let forward = 0.44 - 0.20 * steep;
    let down = 0.145 * steep;
    let reach = forward * pitch.cos() - down * pitch.sin();
    e.body.offset = [
        -sin * reach,
        0.04 - forward * pitch.sin() - down * pitch.cos(),
        cos * reach,
    ];
    if m.duration > 1. {
        e.body.offset = [0.; 3];
    }
    for part in [
        HumanoidPart::Head,
        HumanoidPart::Body,
        HumanoidPart::LeftLeg,
        HumanoidPart::RightLeg,
    ] {
        e.body.hidden.hide(part);
    }
    use FirstPersonBodyLayer::*;
    for layer in [
        Helmet,
        HeadItem,
        Ears,
        Cosmetics,
        StuckItems,
        Elytra,
        CustomLayers,
    ] {
        e.body.hide_layer(layer);
    }
}

pub fn render(e: &mut RenderHandEvent) -> Flow {
    // The world model already draws both held items and the skin's sleeve layers.
    if motion(e.render.player_entity_id as u32).is_some() {
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn pull(t: f32) -> f32 {
    (std::f32::consts::TAU * (t + 0.035 * t * t)).sin()
}

pub fn drilling(pos: [i32; 3]) -> Option<(f32, bool, f32)> {
    MOTIONS
        .lock()
        .unwrap()
        .iter()
        .find(|m| m.duration > 1. && m.pos == pos)
        .map(|m| (pull(m.phase), m.left, m.yaw))
}

pub const TRAVEL: f32 = 0.235;
pub const STRING_HEIGHT: f32 = 0.445;

fn drill_pose(e: &mut LivingModelPosedEvent, m: Motion, ready: f32) {
    let travel = TRAVEL * pull(m.phase);
    let lean = (1.02 + 0.36 * travel) * ready;
    let (sn, cs) = lean.sin_cos();
    let body_yaw = e.entity.living.as_ref().map_or(m.yaw, |l| l.body_rot);
    let delta = (m.yaw - body_yaw).to_radians();
    let yaw = delta.sin().atan2(delta.cos()) * ready;
    let (sy, cy) = yaw.sin_cos();
    // Rotate about the hips, keeping neck and shoulders on the torso.
    for name in ["body", "head", "left_arm", "right_arm"] {
        let Some(mut part) = e.model.pose_by_name(name) else {
            continue;
        };
        let arm = name.ends_with("_arm");
        let length = if arm { 10. } else { 12. };
        let mut across = if arm { part.x } else { 0. };
        let mut reach = length * sn;
        let mut y = 12. - length * cs;
        if arm && m.first_person {
            // The camera stays at eye height as the torso leans. Start sleeves
            // below its lower edge, but aim at the same world-space grips.
            let (sp, cp) = e.entity.pitch.to_radians().sin_cos();
            across = part.x.signum() * 10.;
            reach = 5. * cp - 9. * sp;
            y = 5. * sp + 9. * cp - 2.;
        }
        part.x += (across * cy - reach * sy - part.x) * ready;
        part.y += (y - part.y) * ready;
        part.z += (-reach * cy - across * sy - part.z) * ready;
        if name == "body" {
            part.x_rot = lean;
            part.y_rot = yaw;
        } else if arm {
            let driving = (name == "right_arm") != m.left;
            let hand = if driving { across.signum() * 5.4 } else { 0. };
            let height = if driving { STRING_HEIGHT } else { 0.84 };
            let forward = 16. * (m.reach + if driving { travel } else { 0. }) - reach;
            let lateral = across - hand;
            let down = 24. - 16. * (height + m.rise) - part.y;
            let flat = forward.hypot(lateral);
            part.x_rot += (-flat.atan2(down) - part.x_rot) * ready;
            part.y_rot += (yaw + lateral.atan2(forward) - part.y_rot) * ready;
            part.z_rot *= 1. - ready;
            let max_scale = if m.first_person { 3. } else { 1.4 };
            part.y_scale += ((flat.hypot(down) / 9.6).clamp(0.9, max_scale) - part.y_scale) * ready;
        }
        e.model.set_pose_by_name(name, part);
    }
}

pub fn pose(e: &mut LivingModelPosedEvent) {
    let Some(m) = motion(e.entity.id) else {
        return;
    };
    let (t, left, duration) = (m.phase, m.left, m.duration);
    let yaw = e
        .entity
        .living
        .as_ref()
        .map_or(0., |l| l.y_rot.to_radians());
    let ready = ease(t / 0.25) * ease((duration - t) / 0.26);
    if duration > 1. {
        drill_pose(e, m, ready);
        return;
    }
    let wind = ease(t / 0.39);
    let hit = ease((t - 0.435) / 0.086);
    let release = ease((t - 0.54) / 0.17);
    let kick = ease((t - 0.49) / 0.045) * (1. - ease((t - 0.535) / 0.105));
    let pitch = e.entity.pitch.clamp(-20., 80.).to_radians();
    for (name, right) in [("right_arm", true), ("left_arm", false)] {
        let Some(mut arm) = e.model.pose_by_name(name) else {
            continue;
        };
        let side = if right { 1. } else { -1. };
        let (raise, inward) = if right != left {
            (1.36 - 0.10 * kick, 0.33)
        } else {
            (
                1.37 + 0.47 * wind - 0.96 * hit + 0.42 * release,
                0.10 + 0.43 * hit - 0.25 * release,
            )
        };
        let angle = -raise + pitch * 0.77;
        arm.x_rot += (angle - arm.x_rot) * ready;
        arm.y_rot += (side * inward * angle.sin() + yaw - arm.y_rot) * ready;
        arm.z_rot += (-side * inward * angle.cos() - arm.z_rot) * ready;
        e.model.set_pose_by_name(name, arm);
    }
}

#[test]
fn one_impact_halfway_through_each_stroke() {
    let mut strike = Strike {
        player: 0,
        dimension: String::new(),
        pos: [0; 3],
        age: 0,
    };
    let impacts: Vec<_> = (1..=DURATION).filter(|_| strike.advance()).collect();
    assert_eq!(impacts, [10]);
    assert_eq!(strike.age, 20);
}

#[test]
fn sparks_build_to_five_on_ignition() {
    for tinder in [Tinder::Fluff, Tinder::Punk, Tinder::Amadou] {
        for speed in [1, 2] {
            let mut fire = Fire {
                wood: 1,
                tinder,
                ..Fire::default()
            };
            let mut counts = vec![];
            for _ in 0..20 {
                let before = fire.strike_progress;
                let lit = fire.strike(speed);
                counts.push(spark_count(before, fire.strike_progress, lit));
                if lit {
                    break;
                }
            }
            assert_eq!(counts[0], 0);
            assert_eq!(counts.last(), Some(&5));
            assert!(
                counts
                    .windows(2)
                    .all(|pair| pair[0] <= pair[1] && pair[0] < 5)
            );
        }
    }
}

#[test]
fn sparks_land_on_the_pile_at_different_ranges() {
    for (distance, pitch) in [(1., 58.), (3., 24.), (5., 15.)] {
        let target = [0., 0.32, distance];
        let eye = [0., 1.62, 0.];
        let rng = RandomState::new();
        let (origin, right) = spray(eye, target, 0., pitch, false, 5, rng.clone());
        let (_, left) = spray(eye, target, 0., pitch, true, 5, rng);
        let mut fan = Vec::new();
        for (velocity, mirror) in right.zip(left) {
            assert_eq!(mirror, [-velocity[0], velocity[1], velocity[2]]);
            fan.push(velocity);
        }
        assert_eq!(fan.len(), 5);
        let mut center = origin;
        let mut velocity = fan[0];
        for _ in 0..8 {
            velocity[1] -= 0.04 * 0.4;
            for i in 0..3 {
                center[i] += velocity[i];
            }
        }
        for i in 0..3 {
            assert!((center[i] - target[i]).abs() < 1e-6);
        }
    }
}

#[test]
fn outer_sparks_stay_inside_the_ellipse_and_clear_the_center() {
    let target = [0., 0.32, 3.];
    for count in 2..=5 {
        let (origin, sparks) = spray(
            [0., 1.62, 0.],
            target,
            0.,
            0.,
            false,
            count,
            RandomState::new(),
        );
        for [vx, vy, vz] in sparks.skip(1) {
            // At zero pitch, crossing the target's Z plane gives the flight time.
            let t = (target[2] - origin[2]) / vz;
            assert!((7.0..=9.0).contains(&t));
            let x = vx * t;
            let y = origin[1] + vy * t - 0.016 * t * (t + 1.) / 2. - target[1];
            let radius_squared = (x / 0.41).powi(2) + (y / 0.27).powi(2);
            assert!((0.32 - 1e-9..=1. + 1e-9).contains(&radius_squared));
        }
    }
}
