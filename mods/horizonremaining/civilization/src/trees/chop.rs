//! Keep vanilla mining and cancellation, but give a standing tree a slower,
//! repeated shoulder swing. One cycle per second at the normal tick rate.
use super::*;
use crate::stance::Task::Chop;

const SMALL_TICKS: f32 = 40.;
const ADULT_TICKS: f32 = 100.;
const PERIOD: f32 = 20.;
const IMPACT: f32 = 16.;
const CUT_HEIGHT: f32 = 0.48;
struct Check {
    level: LevelRef,
    id: u32,
    pos: Pos,
    at: i64,
    tree: bool,
    client: bool,
}
static CHECKS: Mutex<Vec<Check>> = Mutex::new(vec![]);

enum Target {
    TooHard,
    Cut(Cut),
}

struct Cut {
    state: BlockState,
    now: i64,
    ticks: f32,
    radius: f32,
}

fn target(h: &mut dyn Host, entity: EntityRef, pos: Pos, client: bool) -> Option<Target> {
    let l = entity.level(h)?;
    let state = l.block_state(h, pos)?;
    let small = state.block().id(h) == growth::SMALL;
    if !small && !h.block_in_tag(state.block(), "minecraft:logs")? {
        return None;
    }
    let held = LivingRef::new(entity).hand_item(h, Hand::Main)?;
    let tool = held.item().id(h);
    if !tool.ends_with("_axe") {
        return None;
    }
    let now = l.game_time(h)?;
    if small {
        let states = h.block_states();
        let part = state.property(&states, "part").ok()??;
        return Some(Target::Cut(Cut {
            state,
            now,
            ticks: SMALL_TICKS,
            radius: growth::radius(growth::SMALL, part) as f32,
        }));
    }
    let id = entity.id();
    let known = CHECKS
        .lock()
        .unwrap()
        .iter()
        .find(|c| {
            c.level == l
                && c.id == id
                && c.client == client
                && c.pos == pos
                && (0..10).contains(&(now - c.at))
        })
        .map(|c| c.tree);
    let tree = known.unwrap_or_else(|| {
        let tree = standing(h, l, pos, state);
        let mut checks = CHECKS.lock().unwrap();
        checks.retain(|c| c.client != client || (c.id != id && (0..10).contains(&(now - c.at))));
        checks.push(Check {
            level: l,
            id,
            pos,
            at: now,
            tree,
            client,
        });
        tree
    });
    if !tree {
        return None;
    }
    if !can_fell(&tool) {
        return Some(Target::TooHard);
    }
    Some(Target::Cut(Cut {
        state,
        now,
        ticks: ADULT_TICKS,
        radius: 0.5,
    }))
}

// PlayerRef::break_canceled synchronously re-enters break_block. The upper
// logs still need every protection check, but only the cut needs arm reach.
type Probe = (u128, Pos);
thread_local! {
    static LOG_PROBE: std::cell::Cell<Option<Probe>> = const { std::cell::Cell::new(None) };
}

pub(super) fn check_log<T>(player: u128, pos: Pos, check: impl FnOnce() -> T) -> T {
    struct Restore(Option<Probe>);
    impl Drop for Restore {
        fn drop(&mut self) {
            LOG_PROBE.set(self.0);
        }
    }
    let _restore = Restore(LOG_PROBE.replace(Some((player, pos))));
    check()
}

fn needs_reach(player: u128, pos: Pos, start: bool) -> bool {
    start || LOG_PROBE.get() != Some((player, pos))
}

pub fn allow(h: &mut dyn ServerHost, pos: Pos, start: bool) -> Option<bool> {
    let p = h.players().acting_player()?;
    if !needs_reach(p.uuid(), pos, start) || p.is_creative(h)? || p.is_spectator(h)? {
        return None;
    }
    if matches!(target(h, p.entity(), pos, false)?, Target::TooHard) {
        if start {
            let _ = p.action_bar(h, crate::lang::tr("action.civilization.adult_tree"));
        }
        return Some(false);
    }
    Some(if start {
        Chop.start(h, p, pos)
    } else {
        Chop.close(p.entity().position(h)?, pos)
    })
}

pub fn speed(host: HostSide, e: &mut PlayerBreakSpeedEvent) -> Option<()> {
    if e.new_speed <= 0. {
        return None;
    }
    let (h, entity, client): (&mut dyn Host, _, _) = match host {
        HostSide::Client(h) => {
            let p = h.local_player()?;
            if p.is_creative(h)? {
                return None;
            }
            (h, p.entity(), true)
        }
        HostSide::Server(h) => {
            let entity = h
                .entity(e.player)
                .or_else(|| h.players().acting_player().map(|p| p.entity()))?;
            (h, entity, false)
        }
    };
    let Target::Cut(cut) = target(h, entity, e.pos, client)? else {
        e.new_speed = 0.;
        return Some(());
    };
    if !Chop.close(entity.position(h)?, e.pos) {
        e.new_speed = 0.;
        return Some(());
    }
    let hardness = h.block_states().destroy_speed(cut.state)?;
    // A harvestable block accumulates speed / hardness / 30 each tick.
    // Avoid an extra tick from adding 0.01 in single precision.
    e.new_speed = (hardness * 30. / cut.ticks * 1.0001).min(e.new_speed);
    if client {
        track(h, entity, e.pos, cut, true);
    }
    Some(())
}

struct Swing {
    id: u32,
    pos: Pos,
    left: bool,
    local: bool,
    start: i64,
    radius: f32,
    last: i64,
    age: f32,
    material: Option<(String, u32)>,
    motion: Option<(Stroke, ItemStack)>,
}
static SWINGS: Mutex<Vec<Swing>> = Mutex::new(vec![]);
fn track(h: &dyn Host, entity: EntityRef, pos: Pos, cut: Cut, local: bool) {
    let now = cut.now;
    let id = entity.id();
    let mut list = SWINGS.lock().unwrap();
    if let Some(s) = list.iter_mut().find(|s| {
        s.id == id && s.pos == pos && (0..=if local { 2 } else { 14 }).contains(&(now - s.last))
    }) {
        s.last = now;
        return;
    }
    list.retain(|s| s.id != id);
    list.push(Swing {
        id,
        pos,
        left: entity.main_arm(h) == Some(MainHand::Left),
        local,
        start: now,
        radius: cut.radius,
        last: now,
        age: 0.,
        material: None,
        motion: None,
    });
}

pub fn progress(h: &mut dyn ClientHost, e: &ClientBreakProgressEvent) {
    let id = e.breaker as u32;
    if h.local_player().is_some_and(|p| p.entity().id() == id) {
        return;
    }
    if !(0..10).contains(&e.progress) {
        SWINGS.lock().unwrap().retain(|s| s.id != id);
        return;
    }
    let pos = [e.pos.x, e.pos.y, e.pos.z];
    if let Some(entity) = h.entity(id)
        && let Some(Target::Cut(cut)) = target(h, entity, pos, true)
    {
        track(h, entity, pos, cut, false);
    }
}

pub fn reset() {
    CHECKS.lock().unwrap().clear();
    SWINGS.lock().unwrap().clear();
}
static CHIP: std::sync::OnceLock<ParticleKey> = std::sync::OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    r.block_part_tag("minecraft:logs", Bark);
    let small = r.block_key(growth::SMALL);
    r.block_part(small, Bark);
    let _ = CHIP.set(r.particle_key("minecraft:block"));
}
struct Bark;
#[mod_api::horizon_part]
impl BlockPart for Bark {
    fn add_hit_effects(&self, _: &mut dyn ClientHost, e: &mut AddHitEffectsEvent) {
        if let Some(s) = SWINGS
            .lock()
            .unwrap()
            .iter_mut()
            .find(|s| s.local && s.pos == [e.pos.x, e.pos.y, e.pos.z])
            && let Some(mat) = e.material.take()
        {
            s.material = Some(mat);
        }
    }
}
pub fn sound(e: &mut PlaySoundEvent) {
    // Silence the regular mining taps at this cut only. The heavier impact
    // plays at the bark rather than the block centre.
    if e.starting
        && e.original.identifier == "minecraft:block.wood.hit"
        && SWINGS.lock().unwrap().iter().any(|s| {
            s.local
                && s.pos.map(|v| v as f64 + 0.5) == e.original.position
                && e.original.volume < 1.
        })
    {
        *e.sound = None;
    }
}
pub fn frame(h: &mut dyn ClientHost, partial: f32) {
    if SWINGS.lock().unwrap().is_empty() {
        return;
    }
    let Some(now) = h
        .client_session()
        .client_level()
        .and_then(|l| l.game_time(h))
    else {
        return;
    };
    let mut strikes = vec![];
    SWINGS.lock().unwrap().retain_mut(|s| {
        if now < s.start || now - s.last > if s.local { 1 } else { 13 } {
            return false;
        }
        let Some(player) = h.entity(s.id) else {
            return false;
        };
        let Some(feet) = player.position(h) else {
            return false;
        };
        if !Chop.close(feet, s.pos) {
            return false;
        }
        let Some(axe) = LivingRef::new(player).hand_item(h, Hand::Main) else {
            return false;
        };
        if !axe.item().id(h).ends_with("_axe") {
            return false;
        }
        let prev = s.age;
        s.age = (now - s.start) as f32 + partial;
        let mut stroke = stroke(s.age, s.left, s.pos, feet, s.radius);
        stroke.first = s.local && h.camera_type().is_first_person();
        s.motion = Some((stroke, axe));
        if ((prev - IMPACT) / PERIOD).floor() < ((s.age - IMPACT) / PERIOD).floor() {
            let (sn, cs) = stroke.yaw.sin_cos();
            let at = [
                feet[0] - (sn * stroke.reach) as f64,
                s.pos[1] as f64 + CUT_HEIGHT as f64,
                feet[2] + (cs * stroke.reach) as f64,
            ];
            strikes.push((at, s.material.clone(), sn as f64, cs as f64));
        }
        true
    });
    for (at, material, sn, cs) in strikes {
        if let (Some(key), Some((sprite, tint))) = (CHIP.get(), material) {
            let chip = ParticleOptions::block(*key, sprite, tint);
            for i in -4..=4 {
                let lateral = i as f64 * 0.035;
                let origin = [
                    at[0] + sn * 0.08 + cs * lateral,
                    at[1],
                    at[2] - cs * 0.08 + sn * lateral,
                ];
                let _ = h.add_particle(
                    &chip,
                    origin,
                    [
                        sn * 0.12 + cs * lateral,
                        0.06 + 0.025 * (i * i % 5) as f64,
                        -cs * 0.12 + sn * lateral,
                    ],
                );
            }
        }
        let sound = SoundPlay::at("minecraft:block.wood.hit", SoundSource::Blocks, at)
            .with_pitch(0.65)
            .with_volume(1.2);
        let _ = h.play_local_sound(&sound, 0);
    }
}
fn ease(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
#[derive(Clone, Copy)]
struct Stroke {
    reach: f32,
    side: f32,
    yaw: f32,
    wind: f32,
    hit: f32,
    first: bool,
    // In the cut frame, +X left, +Y up, +Z toward the log.
    grip: [f32; 3],
    turn: f32,
    tilt: f32,
}
fn stroke(age: f32, left: bool, pos: Pos, [x, y, z]: [f64; 3], radius: f32) -> Stroke {
    let dx = (pos[0] as f64 + 0.5 - x) as f32;
    let dz = (pos[2] as f64 + 0.5 - z) as f32;
    let yaw = (-dx).atan2(dz);
    let reach = dx.hypot(dz) * (1. - radius / dx.abs().max(dz.abs()).max(radius));
    let height = (pos[1] as f64 - y) as f32 + CUT_HEIGHT;
    let side = if left { -1. } else { 1. };
    let t = age % PERIOD;
    // Load slowly, accelerate through the cut, bury the edge for two ticks,
    // then pry it free. The next cycle starts partway through the pullback.
    let load = ease((t - 1.6) / 7.9);
    let drive = ((t - 9.5) / (IMPACT - 9.5)).clamp(0., 1.);
    let release = ease((t - 18.) / 2.);
    let wind = (0.13 + 0.87 * load) * (1. - drive * drive) + 0.13 * release;
    let hit = ease((t - 11.) / 5.) * (1. - release);
    let recoil = ease((t - IMPACT) / 0.55) * (1. - ease((t - 16.55) / 1.35));
    let angle = wind * std::f32::consts::PI;
    let lift = 0.5 * (1. - angle.cos());
    // Sweep a half-turn around the grip. The raised axe flattens out with
    // zero vertical velocity at contact. Offsets measured from the lower
    // handle to just inside the bevel on the handheld model at 85% scale.
    let turn = side * (-40. - 180. * wind);
    let tilt = 41. * lift + 3. * recoil;
    let grip = [
        -side * (0.44 + 0.26 * angle.sin() + 0.32 * lift),
        height + (1.76 - height) * lift - 0.055 * angle.sin().powi(2),
        reach - 0.47 + (0.53 - reach) * lift - 0.39 * angle.sin() - 0.035 * recoil,
    ];
    Stroke {
        reach,
        side,
        yaw,
        wind,
        hit,
        first: false,
        grip,
        turn,
        tilt,
    }
}
fn current(id: u32) -> Option<Stroke> {
    SWINGS
        .lock()
        .unwrap()
        .iter()
        .find(|s| s.id == id)?
        .motion
        .as_ref()
        .map(|m| m.0)
}
pub fn active(id: u32) -> bool {
    current(id).is_some()
}
pub fn body(e: &mut RenderFirstPersonBodyEvent) {
    if !active(e.player.id) {
        return;
    }
    e.body.show = true;
    e.body.offset = [0.; 3];
    for part in [
        HumanoidPart::Head,
        HumanoidPart::Body,
        HumanoidPart::LeftLeg,
        HumanoidPart::RightLeg,
    ] {
        e.body.hidden.hide(part)
    }
    use FirstPersonBodyLayer::*;
    for layer in [Helmet, HeadItem, Ears, Cosmetics, StuckItems, Elytra] {
        e.body.hide_layer(layer)
    }
}
#[cfg(any())]
struct AxeLayer;
#[cfg(any())]
pub fn layers(l: &mut dyn EntityLayers) {
    for model in l.player_models() {
        let target = LayerTarget::Player(model);
        let main = StockLayer::HeldItem(Hand::Main);
        if l.stock_layers(&target).contains(&main)
            && l.add_with_stock(target.clone(), std::sync::Arc::new(AxeLayer))
                .is_ok()
        {
            let _ = l.hide(target, main);
        }
    }
}
fn delta(e: &EntityRenderState, s: Stroke) -> f32 {
    s.yaw - e.living.as_ref().map_or(e.yaw, |l| l.body_rot).to_radians()
}
#[cfg(any())]
impl StockEntityRenderLayer for AxeLayer {
    fn submit(
        &self,
        e: &EntityRenderState,
        _: Option<&PosedParts>,
        d: &mut dyn BlockEntityDrawContext,
        stock: &mut dyn StockLayerDraw,
    ) -> Result<(), String> {
        let motion = SWINGS
            .lock()
            .unwrap()
            .iter()
            .find(|s| s.id == e.id)
            .and_then(|s| s.motion.clone());
        let Some((s, stack)) = motion else {
            return stock.draw_stock_layer(StockLayer::HeldItem(Hand::Main));
        };
        d.push();
        d.model_frame();
        d.translate([0., 1.5, 0.]);
        d.scale([1., -1., -1.]);
        d.rotate_about([0., 1., 0.], -delta(e, s).to_degrees(), [0.; 3]);
        d.translate(s.grip);
        d.rotate_about([0., 1., 0.], s.turn, [0.; 3]);
        d.scale([s.side, 1., 1.]);
        d.rotate_about([0., 0., 1.], s.tilt, [0.; 3]);
        d.rotate_about([1., 0., 0.], -90., [0.; 3]);
        d.rotate_about([0., 0., 1.], -45., [0.; 3]);
        d.scale([0.85; 3]);
        d.translate([0.29, 0.29, 0.]);
        let drawn = d.item(&stack, ItemDisplayContext::None, None, 0);
        d.pop();
        if drawn {
            Ok(())
        } else {
            stock.draw_stock_layer(StockLayer::HeldItem(Hand::Main))
        }
    }
}

pub fn pose(e: &mut LivingModelPosedEvent) {
    let Some(s) = current(e.entity.id) else {
        return;
    };
    let yaw = delta(e.entity, s);
    let twist = s.side * (0.58 * s.wind - 0.48 * s.hit);
    let lean = (1.34 - s.grip[1]).clamp(0., 1.) * 0.68 + 0.14 * s.hit;
    let (sn, cs) = lean.sin_cos();
    let (sy, cy) = yaw.sin_cos();
    for name in ["body", "head", "right_arm", "left_arm"] {
        let Some(mut p) = e.model.pose_by_name(name) else {
            continue;
        };
        let arm = name.ends_with("_arm");
        let sign = if name == "right_arm" { 1. } else { -1. };
        let length = if arm { 10. } else { 12. };
        let mut across = if arm { -sign * 5. * twist.cos() } else { 0. };
        let mut reach = length * sn - if arm { sign * 5. * twist.sin() } else { 0. };
        p.y = 12. - length * cs;
        if arm && s.first {
            across = -sign * 8.;
            reach = -2.;
            p.y = 5.;
        }
        p.x = across * cy - reach * sy;
        p.z = -reach * cy - across * sy;
        if name == "body" {
            p.y_rot = yaw + twist;
            p.x_rot = lean
        }
        if arm && sign == s.side {
            let forward = 16. * s.grip[2] - reach;
            let lateral = across - 16. * s.grip[0];
            let down = 24. - 16. * s.grip[1] - p.y;
            let flat = forward.hypot(lateral);
            p.x_rot = -flat.atan2(down);
            p.y_rot = yaw + lateral.atan2(forward);
            p.z_rot = 0.;
            p.y_scale = (flat.hypot(down) / 9.6).max(0.45);
        } else if arm {
            p.x_rot = -0.42 - 0.46 * s.wind - lean;
            p.y_rot = yaw - sign * 0.24;
            p.z_rot = sign * 0.24;
        }
        e.model.set_pose_by_name(name, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn upper_log_checks_preserve_protection_and_only_exempt_the_probed_log() {
        let log = [0, 138, 0];
        let denied = check_log(1, log, || {
            assert!(!needs_reach(1, log, false));
            assert!(needs_reach(1, log, true));
            assert!(needs_reach(2, log, false));
            assert!(needs_reach(1, [0, 132, 0], false));
            Some(true)
        });
        assert_eq!(denied, Some(true));
        assert!(needs_reach(1, log, false));
    }
    #[test]
    fn both_hands_sweep_half_turn_then_hold_horizontal() {
        for n in 0..5 {
            let t = PERIOD * n as f32 + IMPACT;
            for left in [true, false] {
                let sample = |tick| stroke(tick, left, [0, 1, 0], [0.5, 0., 2.5], 0.5);
                let s = sample(t);
                assert_eq!((sample(t - 6.5).turn - s.turn).abs(), 180.);
                assert_eq!((s.hit, s.tilt), (1., 0.));
                assert_eq!(s.grip, sample(t + 2.).grip);
                assert!(sample(t + 3.).grip[2] < s.grip[2]);
                assert_eq!(s.grip[0].signum(), if left { 1. } else { -1. });
                assert!((sample(t - 0.01).grip[1] - s.grip[1]).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn cut_tracks_near_face_and_target_height() {
        for feet in [[0.5, 0., 2.], [2.5, 0., -1.5], [-3., 0., 0.5], [1., 0., 3.]] {
            for y in 0..3 {
                for radius in [0.5, 0.25, 0.1875, 0.125] {
                    let s = stroke(IMPACT, false, [0, y, 0], feet, radius);
                    let (sn, cs) = s.yaw.sin_cos();
                    let x = feet[0] as f32 - sn * s.reach;
                    let z = feet[2] as f32 + cs * s.reach;
                    assert!(((x - 0.5).abs().max((z - 0.5).abs()) - radius).abs() < 0.0001);
                    assert!((s.grip[2] + 0.47 - s.reach).abs() < 0.0001);
                    assert_eq!(s.grip[1], y as f32 + CUT_HEIGHT);
                }
            }
        }
    }
}

pub fn layers(_l: &mut dyn EntityLayers) {}
