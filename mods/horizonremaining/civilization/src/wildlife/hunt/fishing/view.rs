//! The angler sees a line fixed to the server's cast point. The float dips
//! only when the server signals the bite, never on a client-side timer.
use super::*;
use std::sync::{Mutex, OnceLock};

const POLE: &str = "civilization:item/fishing_pole";
const FLOAT: &str = "civilization:item/fishing_float";
static MODELS: Mutex<Option<(ModelRef, ModelRef)>> = Mutex::new(None);

pub fn models(e: &mut StandaloneModelsEvent) {
    e.models.extend([POLE.into(), FLOAT.into()]);
}

pub fn resolve(h: &dyn ClientHost) {
    let get = |id| {
        h.render_assets()
            .model(&Identifier::parse(id).unwrap())
            .ok()
    };
    *MODELS.lock().unwrap() = get(POLE).zip(get(FLOAT));
}

#[derive(Clone, Copy, PayloadCodec)]
struct Bobber {
    x: f64,
    y: f64,
    z: f64,
    biting: bool,
}
static SEND: OnceLock<ToClient<Option<Bobber>>> = OnceLock::new();
static CAST_POINT: Mutex<Option<Bobber>> = Mutex::new(None);
static DRAWN: Mutex<Option<Hand>> = Mutex::new(None);

pub(super) fn register(r: &mut dyn Registrar) {
    let mut handlers = r.payload_handlers();
    let mut channels = handlers.registrar("1");
    let _ = SEND.set(channels.play_to_client_typed(
        PayloadId("civilization:fishing_line".into()),
        |msg, _| {
            *CAST_POINT.lock().unwrap() = msg;
            Ok(())
        },
    ));
}

pub(super) fn show(h: &mut dyn ServerHost, p: PlayerRef, [x, y, z]: [f64; 3], biting: bool) {
    if let Some(tx) = SEND.get() {
        let _ = tx.send(h, p, &Some(Bobber { x, y, z, biting }));
    }
}
pub(super) fn hide(h: &mut dyn ServerHost, p: PlayerRef) {
    if let Some(tx) = SEND.get() {
        let _ = tx.send(h, p, &None);
    }
}
pub fn clear() {
    *CAST_POINT.lock().unwrap() = None;
    *DRAWN.lock().unwrap() = None;
}
pub fn replaces(hand: Hand) -> bool {
    *DRAWN.lock().unwrap() == Some(hand)
}

pub fn render(h: &dyn ClientHost, e: &mut RenderLevelStageEvent) {
    if e.stage != RenderLevelStage::AfterOpaqueBlocks {
        return;
    }
    *DRAWN.lock().unwrap() = None;
    let Some(b) = *CAST_POINT.lock().unwrap() else {
        return;
    };
    let Some(active) = h
        .local_item_use()
        .filter(|_| h.local_item_in_use().is_some_and(|s| s.item().id(h) == ROD))
    else {
        clear();
        return;
    };
    let Some((pole, float)) = *MODELS.lock().unwrap() else {
        return;
    };
    let Some(p) = h.local_player() else { return };
    let (Some(l), Some(cam)) = (p.level(h), h.camera()) else {
        return;
    };
    let ticks = (e.view.game_time % 24000) as f32 + e.view.partial_tick;
    let dip = if b.biting {
        -0.10 + 0.035 * (ticks * 1.2).sin()
    } else {
        0.02 * (ticks * 0.25).sin()
    };
    let at = [b.x, b.y + dip as f64, b.z];
    let pos = at.map(|v| v.floor() as i32);
    let light = LightCoords::new(
        l.brightness(h, LightLayer::Block, pos).unwrap_or(0) as u8,
        l.brightness(h, LightLayer::Sky, pos).unwrap_or(15) as u8,
    )
    .unwrap();
    let upright = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];
    let bobber = ModelInstance::new(at, upright, 0xffffffff, light, Overlay::NONE);
    let _ = e.draw.draw_model_instances(float, &[bobber]);

    let left = (p.entity().main_arm(h) == Some(MainHand::Left)) ^ (active.hand == Hand::Off);
    let side = if left { -1. } else { 1. };
    let tip = if h.camera_type().is_first_person() {
        // The inverse view rotation gives the hand's right, up and forward
        // axes. Attach the line to the exact tip, even when looking around.
        let (s, c) = (0.53 + dip * 1.2).sin_cos();
        let mut matrix = [0.; 12];
        let tip = std::array::from_fn(|i| {
            let (r, u, f) = (cam.view[4 * i], cam.view[4 * i + 1], -cam.view[4 * i + 2]);
            let grip = 0.36 * side * r - 0.41 * u + 0.43 * f;
            let axis = f * c + u * s;
            matrix[4 * i..4 * i + 4].copy_from_slice(&[-r, u * c - f * s, axis, grip]);
            e.view.camera[i] + (grip + axis) as f64
        });
        let rod = ModelInstance::new(e.view.camera, matrix, 0xffffffff, light, Overlay::NONE);
        if e.draw.draw_model_instances(pole, &[rod]).is_err() {
            return;
        }
        *DRAWN.lock().unwrap() = Some(active.hand);
        tip
    } else {
        let Some([x, y, z]) = p.entity().eye_position(h) else {
            return;
        };
        let yaw = p.entity().rotation(h).map_or(cam.yaw, |r| r[0]);
        let (s, c) = yaw.to_radians().sin_cos();
        [
            x - (0.36 * side * c + 0.45 * s) as f64,
            y - 0.4,
            z + (0.45 * c - 0.36 * side * s) as f64,
        ]
    };
    let mut end = at;
    end[1] += 0.14;
    let slack = if b.biting {
        0.035
    } else {
        0.06 * (tip[0] - end[0]).hypot(tip[2] - end[2])
    };
    let mut prev = tip;
    let line: [_; 16] = std::array::from_fn(|i| {
        let t = (i + 1) as f64 / 16.;
        let mut next = std::array::from_fn(|j| tip[j] + t * (end[j] - tip[j]));
        next[1] -= 4. * t * (1. - t) * slack;
        let segment = WorldLine::new(prev, next, 0xffdcb979, 2., WorldDepth::Tested);
        prev = next;
        segment
    });
    let _ = e.draw.lines(&line);
}
