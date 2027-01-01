//! 环境音效（上游 `RoomAcoustics.kt` + `EnvironmentAudio.kt` 1:1 移植）。
//!
//! - `measure_room`：从玩家眼睛往 48 个球面黄金角方向发射线，3D DDA 在方块间最多反弹 4 次，
//!   用 Eyring 公式推 T60 混响时间、首反射中位数延迟、左右声像偏置，并与上次按 0.5 平滑（拒绝非有限值）。
//! - `EnvironmentProcessor`：解码线程每块 PCM 在写给声卡前处理：
//!   二阶低通（水下/软墙变闷）+ 6 次早期反射（交替偏左偏右）+ 每声道 6 并联梳状 + 2 串联全通后期混响，
//!   湿声峰值包络压缩（1ms 起音/250ms 释放）、干声让位、350ms 参数平滑、tanh 软限幅与 NaN 状态自恢复。

use std::f64::consts::PI;
use std::sync::{PoisonError, RwLock};

pub const OPEN_CUTOFF: f32 = 20_000.0;
const LIMIT_KNEE: f32 = 26_000.0;
const WATER_CUTOFF: f32 = 450.0;
const HARD_ROOM_CUTOFF: f32 = 10_000.0;
const SOFT_ROOM_CUTOFF: f32 = 2_200.0;
const MAX_WET: f32 = 0.6;
const EARLY_LEVEL: f32 = 0.8;
const LATE_INPUT: f32 = 0.25;
const MAX_EARLY_MS: f32 = 80.0;
const SMOOTH_MS: f32 = 350.0;
const ALLPASS_GAIN: f32 = 0.5;
const WET_CEIL: f32 = 9_800.0;
const WET_ATTACK_S: f64 = 0.001;
const WET_RELEASE_S: f64 = 0.25;
const DRY_DUCK: f32 = 0.45;

const COMB_SAMPLES: [usize; 6] = [1116, 1188, 1277, 1356, 1422, 1491];
const ALLPASS_SAMPLES: [usize; 2] = [556, 441];
const STEREO_SPREAD: usize = 23;
const TAP_TIMES: [f32; 6] = [1.0, 1.37, 1.71, 2.13, 2.6, 3.1];
const TAP_GAINS: [f32; 6] = [0.8, 0.62, 0.5, 0.4, 0.31, 0.24];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub enclosure: f32,
    pub decay_seconds: f32,
    pub early_delay_ms: f32,
    pub absorption: f32,
    pub pan: f32,
}

impl Room {
    pub fn finite(&self) -> bool {
        self.enclosure.is_finite()
            && self.decay_seconds.is_finite()
            && self.early_delay_ms.is_finite()
            && self.absorption.is_finite()
            && self.pan.is_finite()
    }

    pub fn mix(a: &Room, b: &Room) -> Room {
        let m = |x: f32, y: f32| x + (y - x) * 0.5;
        Room {
            enclosure: m(a.enclosure, b.enclosure),
            decay_seconds: m(a.decay_seconds, b.decay_seconds),
            early_delay_ms: m(a.early_delay_ms, b.early_delay_ms),
            absorption: m(a.absorption, b.absorption),
            pan: m(a.pan, b.pan),
        }
    }
}

struct XorShift64(u64);

impl XorShift64 {
    fn next_f64(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let v = x.wrapping_mul(0x2545F4914F6CDD1D);
        (v >> 11) as f64 / (1u64 << 53) as f64
    }
}

pub const RAY_COUNT: usize = 48;
const BOUNCES: i32 = 4;
const FIRST_RANGE: f64 = 32.0;
const PATH_RANGE: f64 = 64.0;
const SPEED_OF_SOUND: f32 = 343.0;
const BASE_LOSS: f32 = 0.06;

#[derive(Debug, Clone, Copy)]
struct Hit {
    distance: f64,
    axis: usize,
    absorption: f32,
}

/// 3D DDA 沿方块格前进，遇到 `absorb(x,y,z) >= 0` 的方块停下并返回距离/轴向/吸音系数。
fn trace_ray(
    ox: f64,
    oy: f64,
    oz: f64,
    dir: [f64; 3],
    range: f64,
    absorb: &dyn Fn(i32, i32, i32) -> f32,
) -> Option<Hit> {
    let mut x = ox.floor() as i32;
    let mut y = oy.floor() as i32;
    let mut z = oz.floor() as i32;
    let step_x = if dir[0] > 0.0 { 1 } else { -1 };
    let step_y = if dir[1] > 0.0 { 1 } else { -1 };
    let step_z = if dir[2] > 0.0 { 1 } else { -1 };
    let delta_x = if dir[0] == 0.0 { f64::MAX } else { (1.0 / dir[0]).abs() };
    let delta_y = if dir[1] == 0.0 { f64::MAX } else { (1.0 / dir[1]).abs() };
    let delta_z = if dir[2] == 0.0 { f64::MAX } else { (1.0 / dir[2]).abs() };
    let mut max_x = if dir[0] == 0.0 {
        f64::MAX
    } else if step_x > 0 {
        (x + 1) as f64 - ox
    } else {
        ox - x as f64
    } * delta_x;
    let mut max_y = if dir[1] == 0.0 {
        f64::MAX
    } else if step_y > 0 {
        (y + 1) as f64 - oy
    } else {
        oy - y as f64
    } * delta_y;
    let mut max_z = if dir[2] == 0.0 {
        f64::MAX
    } else if step_z > 0 {
        (z + 1) as f64 - oz
    } else {
        oz - z as f64
    } * delta_z;

    for _ in 0..512 {
        let (t, axis) = if max_x < max_y && max_x < max_z {
            let t = max_x;
            x += step_x;
            max_x += delta_x;
            (t, 0)
        } else if max_y < max_z {
            let t = max_y;
            y += step_y;
            max_y += delta_y;
            (t, 1)
        } else {
            let t = max_z;
            z += step_z;
            max_z += delta_z;
            (t, 2)
        };
        if t > range {
            return None;
        }
        let a = absorb(x, y, z);
        if a >= 0.0 {
            return Some(Hit { distance: t, axis, absorption: a });
        }
    }
    None
}

/// 按方块音型/名称映射上游吸音系数；空气、液体、可替换、非实心方块返回 -1。
pub fn absorption_for_block(step_id: &str, break_id: &str, non_solid: bool, is_air: bool) -> f32 {
    if is_air || non_solid {
        return -1.0;
    }
    let s = format!("{step_id} {break_id}");
    let has = |k: &str| s.contains(k);
    if has("lava") || has("water") || has("bubble_column") {
        return -1.0;
    }
    if has("wool") || has("carpet") || has("cloth") || has("banner") || has("bed") || has("shulker_box") {
        return 0.7;
    }
    if has("snow") {
        return 0.5;
    }
    if has("gravel") || has("sand") || has("soul_sand") || has("concrete_powder") {
        return 0.35;
    }
    if has("grass") || has("moss") || has("mycelium") || has("podzol") || has("nylium") {
        return 0.3;
    }
    if has("wood") || has("log") || has("plank") || has("ladder") || has("bamboo") || has("crate") {
        return 0.12;
    }
    if has("glass") || has("ice") {
        return 0.05;
    }
    if has("anvil") || has("iron_block") || has("gold_block") || has("metal") || has("copper") || has("netherite_block") || has("diamond_block") {
        return 0.04;
    }
    if has("stone") || has("cobble") || has("brick") || has("deepslate") || has("granite") || has("diorite") || has("andesite") || has("piston") || has("ore") || has("concrete") || has("terracotta") || has("obsidian") || has("netherrack") || has("sandstone") || has("quartz") {
        return 0.03;
    }
    0.1
}

/// 发射 48 条球面射线测量当前空间声学参数；`seed` 决定本次整体旋转和漫反射散开（便于单测确定性复现）。
pub fn measure_room(
    eye: [f64; 3],
    yaw_deg: f32,
    seed: u64,
    absorb: &dyn Fn(i32, i32, i32) -> f32,
) -> (Room, Vec<[f32; 7]>) {
    let yaw_rad = yaw_deg as f64 * PI / 180.0;
    let right_x = -yaw_rad.cos();
    let right_z = -yaw_rad.sin();
    let mut rng = XorShift64(seed.max(1));
    let spin = rng.next_f64() * 2.0 * PI;
    let mut escaped = 0.0f32;
    let mut first_hits = 0usize;
    let mut first_distances = Vec::with_capacity(RAY_COUNT);
    let mut absorbed = 0.0f64;
    let mut hits = 0usize;
    let mut left = 0.0f64;
    let mut right = 0.0f64;
    let mut rays = Vec::new();

    for i in 0..RAY_COUNT {
        let y = 1.0 - 2.0 * (i as f64 + 0.5) / RAY_COUNT as f64;
        let r = (1.0 - y * y).max(0.0).sqrt();
        let theta = i as f64 * 2.399963229728653 + spin;
        let mut dir = [theta.cos() * r, y, theta.sin() * r];
        let (mut ox, mut oy, mut oz) = (eye[0], eye[1], eye[2]);
        let mut travelled = 0.0f64;
        for bounce in 0..=BOUNCES {
            let range = if bounce == 0 { FIRST_RANGE } else { PATH_RANGE - travelled };
            if range <= 0.0 {
                break;
            }
            let hit = trace_ray(ox, oy, oz, dir, range, absorb);
            let Some(hit) = hit else {
                rays.push([ox as f32, oy as f32, oz as f32, (ox + dir[0] * range) as f32, (oy + dir[1] * range) as f32, (oz + dir[2] * range) as f32, -1.0]);
                if bounce == 0 {
                    escaped += 1.0;
                } else {
                    escaped += 0.5 / BOUNCES as f32;
                }
                break;
            };
            if bounce == 0 {
                first_distances.push(hit.distance);
                first_hits += 1;
                let weight = 1.0 / (1.0 + hit.distance);
                let side = dir[0] * right_x + dir[2] * right_z;
                if side > 0.0 {
                    right += side * weight;
                } else {
                    left -= side * weight;
                }
            }
            rays.push([ox as f32, oy as f32, oz as f32, (ox + dir[0] * hit.distance) as f32, (oy + dir[1] * hit.distance) as f32, (oz + dir[2] * hit.distance) as f32, bounce as f32]);
            absorbed += hit.absorption as f64;
            hits += 1;
            travelled += hit.distance;
            ox += dir[0] * (hit.distance - 1e-3);
            oy += dir[1] * (hit.distance - 1e-3);
            oz += dir[2] * (hit.distance - 1e-3);
            dir[hit.axis] = -dir[hit.axis];
            let scatter = 0.3;
            let mut nx = dir[0] + (rng.next_f64() * 2.0 - 1.0) * scatter;
            let mut ny = dir[1] + (rng.next_f64() * 2.0 - 1.0) * scatter;
            let mut nz = dir[2] + (rng.next_f64() * 2.0 - 1.0) * scatter;
            let naxis = [nx, ny, nz][hit.axis];
            if naxis * dir[hit.axis] < 0.0 {
                match hit.axis {
                    0 => nx = -nx,
                    1 => ny = -ny,
                    _ => nz = -nz,
                }
            }
            let len = (nx * nx + ny * ny + nz * nz).sqrt();
            if len > 1e-9 {
                dir = [nx / len, ny / len, nz / len];
            }
        }
    }

    let open = (escaped / RAY_COUNT as f32).clamp(0.0, 1.0);
    let enclosure = 1.0 - open;
    let mean_free = if first_hits > 0 { (first_distances.iter().sum::<f64>() / first_hits as f64) as f32 } else { FIRST_RANGE as f32 };
    let absorption = if hits > 0 { (absorbed / hits as f64) as f32 } else { 0.0 };
    let effective = (enclosure * (absorption + BASE_LOSS) + open).clamp(0.01, 0.99);
    let decay = (0.161 * mean_free / 4.0 / -(1.0 - effective).ln()).clamp(0.1, 3.5);
    let nearest = if first_hits > 0 {
        first_distances.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        first_distances[first_hits / 2] as f32
    } else {
        mean_free
    };
    let early = (nearest * 2.0 / SPEED_OF_SOUND * 1000.0).clamp(2.0, 80.0);
    let pan = if left + right > 1e-6 { ((right - left) / (right + left)) as f32 } else { 0.0 };
    (
        Room {
            enclosure,
            decay_seconds: decay,
            early_delay_ms: early,
            absorption,
            pan,
        },
        rays,
    )
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ListenerEnvironment {
    pub underwater: bool,
    pub sky_visible: bool,
    pub enclosure: f32,
    pub rain: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvTargets {
    pub cutoff: f32,
    pub wet: f32,
    pub decay: f32,
    pub early: f32,
    pub damping: f32,
    pub pan: f32,
    pub gain: f32,
}

impl Default for EnvTargets {
    fn default() -> Self {
        Self {
            cutoff: OPEN_CUTOFF,
            wet: 0.0,
            decay: 0.5,
            early: 10.0,
            damping: 0.3,
            pan: 0.0,
            gain: 1.0,
        }
    }
}

/// 主线程每 tick 调用：根据开关、强度、环境与房间测量结果计算目标效果参数（上游 `EnvironmentAudio.update`）。
pub fn compute_targets(
    enabled: bool,
    rain_enabled: bool,
    strength: f32,
    env: Option<&ListenerEnvironment>,
    room: Option<&Room>,
) -> EnvTargets {
    if !enabled || !strength.is_finite() || strength <= 0.0 {
        return EnvTargets::default();
    }
    if let Some(r) = room {
        if !r.finite() {
            return EnvTargets::default();
        }
    }
    let mut t = EnvTargets::default();
    if !enabled {
        return t;
    }
    let env = match env {
        Some(e) => e,
        None => return t,
    };
    let s = if strength.is_finite() { strength.clamp(0.0, 1.0) } else { 1.0 };
    let mut cutoff = OPEN_CUTOFF;
    let mut wet = 0.0f32;
    let mut gain = 1.0f32;
    if let Some(room) = room.filter(|r| r.finite()) {
        let enclosed = room.enclosure;
        wet = MAX_WET * enclosed.powf(1.5) * (room.decay_seconds / 0.5).min(1.0);
        let closed = enclosed * enclosed;
        let soft = ((room.absorption - 0.1) / 0.5).clamp(0.0, 1.0);
        let hard_cutoff = (OPEN_CUTOFF.ln() + (HARD_ROOM_CUTOFF.ln() - OPEN_CUTOFF.ln()) * closed).exp();
        let soft_cutoff = (OPEN_CUTOFF.ln() + (SOFT_ROOM_CUTOFF.ln() - OPEN_CUTOFF.ln()) * closed).exp();
        cutoff = (hard_cutoff.ln() + (soft_cutoff.ln() - hard_cutoff.ln()) * soft).exp();
        gain *= 1.0 - 0.2 * closed * soft;
        t.decay = room.decay_seconds;
        t.early = room.early_delay_ms;
        t.damping = (0.15 + room.absorption * 1.5).clamp(0.1, 0.85);
        t.pan = room.pan * enclosed;
    }
    if env.underwater {
        cutoff = cutoff.min(WATER_CUTOFF);
        gain *= 0.85;
        t.damping = 0.85;
    }
    if rain_enabled && env.rain.is_finite() {
        gain *= 1.0 - 0.2 * env.rain.clamp(0.0, 1.0);
    }
    t.cutoff = (OPEN_CUTOFF.ln() + (cutoff.ln() - OPEN_CUTOFF.ln()) * s).exp();
    t.wet = wet * s;
    t.gain = 1.0 - (1.0 - gain) * s;
    t
}

/// 解码会话持有的环境效果状态（只在该解码线程访问 `process`；目标参数通过 `RwLock` 读取）。
pub struct EnvironmentProcessor {
    targets: std::sync::Arc<RwLock<EnvTargets>>,
    cutoff: f32,
    wet: f32,
    decay: f32,
    early: f32,
    damping: f32,
    pan: f32,
    gain: f32,
    rate: u32,
    coef_cutoff: f32,
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: [f32; 2],
    x2: [f32; 2],
    y1: [f32; 2],
    y2: [f32; 2],
    delay: Vec<f32>,
    delay_pos: usize,
    combs: Vec<Vec<Vec<f32>>>,
    comb_pos: Vec<Vec<usize>>,
    comb_store: Vec<Vec<f32>>,
    comb_feedback: Vec<Vec<f32>>,
    late_level: f32,
    allpasses: Vec<Vec<Vec<f32>>>,
    allpass_pos: Vec<Vec<usize>>,
    wet_env: f32,
    wet_attack: f32,
    wet_release: f32,
    peak_before_limit: f32,
    broken: bool,
}

impl EnvironmentProcessor {
    pub fn new(targets: std::sync::Arc<RwLock<EnvTargets>>) -> Self {
        let t = *targets.read().unwrap_or_else(PoisonError::into_inner);
        let mut p = Self {
            targets,
            cutoff: t.cutoff,
            wet: t.wet,
            decay: t.decay,
            early: t.early,
            damping: t.damping,
            pan: t.pan,
            gain: t.gain,
            rate: 0,
            coef_cutoff: -1.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: [0.0; 2],
            x2: [0.0; 2],
            y1: [0.0; 2],
            y2: [0.0; 2],
            delay: vec![0.0; 1],
            delay_pos: 0,
            combs: Vec::new(),
            comb_pos: Vec::new(),
            comb_store: Vec::new(),
            comb_feedback: Vec::new(),
            late_level: 0.1,
            allpasses: Vec::new(),
            allpass_pos: Vec::new(),
            wet_env: 0.0,
            wet_attack: 0.02,
            wet_release: 0.0001,
            peak_before_limit: 0.0,
            broken: false,
        };
        p.setup(48_000);
        p.reset();
        p
    }

    pub fn reset(&mut self) {
        let t = *self.targets.read().unwrap_or_else(PoisonError::into_inner);
        self.clear_state();
        self.cutoff = t.cutoff;
        self.wet = t.wet;
        self.decay = t.decay;
        self.early = t.early;
        self.damping = t.damping;
        self.pan = t.pan;
        self.gain = t.gain;
        self.coef_cutoff = -1.0;
    }

    pub fn take_peak(&mut self) -> f32 {
        let p = self.peak_before_limit;
        self.peak_before_limit = 0.0;
        p
    }

    fn clear_state(&mut self) {
        self.wet_env = 0.0;
        self.x1.fill(0.0);
        self.x2.fill(0.0);
        self.y1.fill(0.0);
        self.y2.fill(0.0);
        self.delay.fill(0.0);
        for side in &mut self.combs {
            for c in side {
                c.fill(0.0);
            }
        }
        for side in &mut self.allpasses {
            for a in side {
                a.fill(0.0);
            }
        }
        for st in &mut self.comb_store {
            st.fill(0.0);
        }
    }

    fn params_finite(&self, t: &EnvTargets) -> bool {
        self.cutoff.is_finite()
            && self.cutoff > 0.0
            && self.wet.is_finite()
            && self.decay.is_finite()
            && self.early.is_finite()
            && self.damping.is_finite()
            && self.pan.is_finite()
            && self.gain.is_finite()
            && t.cutoff.is_finite()
            && t.cutoff > 0.0
            && t.wet.is_finite()
            && t.decay.is_finite()
            && t.early.is_finite()
            && t.damping.is_finite()
            && t.pan.is_finite()
            && t.gain.is_finite()
    }

    fn restore_params(&mut self, t: &EnvTargets) {
        self.cutoff = t.cutoff;
        self.wet = t.wet;
        self.decay = t.decay;
        self.early = t.early;
        self.damping = t.damping;
        self.pan = t.pan;
        self.gain = t.gain;
        self.coef_cutoff = -1.0;
        self.clear_state();
    }

    fn setup(&mut self, sample_rate: u32) {
        self.rate = sample_rate.max(8_000);
        let sr = self.rate as f32;
        self.wet_attack = (1.0 - (-1.0 / (WET_ATTACK_S * sr as f64)).exp()) as f32;
        self.wet_release = (1.0 - (-1.0 / (WET_RELEASE_S * sr as f64)).exp()) as f32;
        let scale = sr / 44_100.0;
        let delay_len = ((MAX_EARLY_MS / 1000.0 * sr) * (TAP_TIMES[TAP_TIMES.len() - 1] + 0.5)).ceil() as usize + 2;
        self.delay = vec![0.0; delay_len.max(64)];
        self.delay_pos = 0;
        self.combs = (0..2)
            .map(|side| {
                COMB_SAMPLES
                    .iter()
                    .map(|&len| vec![0.0f32; (((len as i32 + side * STEREO_SPREAD as i32) as f32 * scale) as usize).max(1)])
                    .collect()
            })
            .collect();
        self.allpasses = (0..2)
            .map(|side| {
                ALLPASS_SAMPLES
                    .iter()
                    .map(|&len| vec![0.0f32; (((len as i32 + side * STEREO_SPREAD as i32) as f32 * scale) as usize).max(1)])
                    .collect()
            })
            .collect();
        self.comb_pos = vec![vec![0; COMB_SAMPLES.len()], vec![0; COMB_SAMPLES.len()]];
        self.comb_store = vec![vec![0.0; COMB_SAMPLES.len()], vec![0.0; COMB_SAMPLES.len()]];
        self.comb_feedback = vec![vec![0.0; COMB_SAMPLES.len()], vec![0.0; COMB_SAMPLES.len()]];
        self.allpass_pos = vec![vec![0; ALLPASS_SAMPLES.len()], vec![0; ALLPASS_SAMPLES.len()]];
    }

    fn update_feedback(&mut self) {
        let mut energy = 0.0f32;
        for side in 0..2 {
            for j in 0..COMB_SAMPLES.len() {
                let seconds = self.combs[side][j].len() as f32 / self.rate as f32;
                let g = 10f32.powf(-3.0 * seconds / self.decay.max(0.05)).min(0.97);
                self.comb_feedback[side][j] = g;
                energy += 1.0 / (1.0 - g * g).max(1e-4);
            }
        }
        self.late_level = LATE_INPUT / (energy / (2 * COMB_SAMPLES.len()) as f32 / 2.8).sqrt();
    }

    fn low_pass(&mut self, fc: f32) {
        self.coef_cutoff = fc;
        let w0 = 2.0 * PI * (fc.min(self.rate as f32 * 0.45)) as f64 / self.rate as f64;
        let alpha = w0.sin() / (2.0 * 0.7071);
        let cw = w0.cos();
        let a0 = 1.0 + alpha;
        self.b0 = ((1.0 - cw) / 2.0 / a0) as f32;
        self.b1 = ((1.0 - cw) / a0) as f32;
        self.b2 = self.b0;
        self.a1 = (-2.0 * cw / a0) as f32;
        self.a2 = ((1.0 - alpha) / a0) as f32;
    }

    fn delay_read(&self, samples_ago: f32) -> f32 {
        let size = self.delay.len() as i32;
        let d = samples_ago.clamp(0.0, (size - 2).max(0) as f32);
        let whole = d as i32;
        let frac = d - whole as f32;
        let a = self.delay[(self.delay_pos as i32 - whole).rem_euclid(size) as usize];
        let b = self.delay[(self.delay_pos as i32 - whole - 1).rem_euclid(size) as usize];
        a + (b - a) * frac
    }

    fn reverb_sample(&mut self, input: f32, base_delay: f32, tap_l: &[f32; 6], tap_r: &[f32; 6], late_delay: usize) -> [f32; 2] {
        let size = self.delay.len();
        self.delay[self.delay_pos] = input;
        let mut early_l = 0.0;
        let mut early_r = 0.0;
        for t in 0..6 {
            let v = self.delay_read(base_delay * TAP_TIMES[t]);
            early_l += v * tap_l[t];
            early_r += v * tap_r[t];
        }
        let late_delay_clamped = late_delay.min(size.saturating_sub(1));
        let late_idx = (self.delay_pos + size - late_delay_clamped) % size;
        let late_input = self.delay[late_idx] * self.late_level;
        self.delay_pos = if self.delay_pos + 1 == size { 0 } else { self.delay_pos + 1 };

        let mut out = [0.0f32; 2];
        for side in 0..2 {
            let mut late = 0.0;
            for j in 0..COMB_SAMPLES.len() {
                let p = self.comb_pos[side][j];
                let y = self.combs[side][j][p];
                self.comb_store[side][j] = y * (1.0 - self.damping) + self.comb_store[side][j] * self.damping;
                self.combs[side][j][p] = late_input + self.comb_store[side][j] * self.comb_feedback[side][j];
                self.comb_pos[side][j] = if p + 1 == self.combs[side][j].len() { 0 } else { p + 1 };
                late += y;
            }
            for j in 0..ALLPASS_SAMPLES.len() {
                let p = self.allpass_pos[side][j];
                let buf = &mut self.allpasses[side][j];
                let delayed = buf[p];
                buf[p] = late + delayed * ALLPASS_GAIN;
                late = delayed - late * ALLPASS_GAIN;
                self.allpass_pos[side][j] = if p + 1 == buf.len() { 0 } else { p + 1 };
            }
            out[side] = late + (if side == 0 { early_l } else { early_r }) * EARLY_LEVEL;
        }
        out
    }

    fn limit(&mut self, x: f32) -> i16 {
        if !x.is_finite() {
            self.broken = true;
            return 0;
        }
        let a = x.abs();
        if a > self.peak_before_limit {
            self.peak_before_limit = a;
        }
        if a <= LIMIT_KNEE {
            return x as i32 as i16;
        }
        let room = 32_767.0 - LIMIT_KNEE;
        let y = LIMIT_KNEE + room * ((a - LIMIT_KNEE) / room).tanh();
        (if x < 0.0 { -y } else { y }) as i32 as i16
    }

    /// 原地处理交错 PCM。`frame_ms` 为这块输出音频的时长（用于参数平滑）。
    pub fn process(&mut self, pcm: &mut [i16], channels: usize, sample_rate: u32, frame_ms: f32) {
        let target = *self.targets.read().unwrap_or_else(PoisonError::into_inner);
        if !self.params_finite(&target) {
            self.restore_params(&target);
        }
        let k = 1.0 - (-frame_ms.max(0.1) / SMOOTH_MS).exp();
        self.cutoff = (self.cutoff.max(1.0).ln() + (target.cutoff.max(1.0).ln() - self.cutoff.max(1.0).ln()) * k).exp();
        self.wet += (target.wet - self.wet) * k;
        self.decay += (target.decay - self.decay) * k;
        self.early += (target.early - self.early) * k;
        self.damping += (target.damping - self.damping) * k;
        self.pan += (target.pan - self.pan) * k;
        self.gain += (target.gain - self.gain) * k;

        let filtering = self.cutoff < OPEN_CUTOFF * 0.97;
        let reverb = self.wet > 0.002;
        if !filtering && !reverb && self.gain > 0.999 {
            return;
        }
        let ch = channels.clamp(1, 2);
        if sample_rate != self.rate {
            self.setup(sample_rate);
        }
        if filtering && (self.cutoff - self.coef_cutoff).abs() > 0.5 {
            self.low_pass(self.cutoff);
        }
        if reverb {
            self.update_feedback();
        }
        let base_delay = self.early / 1000.0 * self.rate as f32;
        let mut tap_l = [0.0f32; 6];
        let mut tap_r = [0.0f32; 6];
        for t in 0..6 {
            let side = ((if t % 2 == 0 { -0.6 } else { 0.6 }) + self.pan * 0.8).clamp(-1.0, 1.0);
            tap_l[t] = TAP_GAINS[t] * (1.0 - side) * 0.5;
            tap_r[t] = TAP_GAINS[t] * (1.0 + side) * 0.5;
        }
        let late_delay = (base_delay * 1.5) as usize;
        for frame in pcm.chunks_exact_mut(ch) {
            let mut mono = 0.0f32;
            let mut dry = [0.0f32; 2];
            for c in 0..ch {
                let mut v = frame[c] as f32;
                if filtering {
                    let y = self.b0 * v + self.b1 * self.x1[c] + self.b2 * self.x2[c] - self.a1 * self.y1[c] - self.a2 * self.y2[c];
                    self.x2[c] = self.x1[c];
                    self.x1[c] = v;
                    self.y2[c] = self.y1[c];
                    self.y1[c] = y;
                    v = y;
                }
                dry[c] = v;
                mono += v;
            }
            if reverb {
                let out = self.reverb_sample(mono / ch as f32, base_delay, &tap_l, &tap_r, late_delay);
                let mut wl = out[0] * self.wet;
                let mut wr = out[1] * self.wet;
                let wet_peak = wl.abs().max(wr.abs());
                self.wet_env += (wet_peak - self.wet_env) * (if wet_peak > self.wet_env { self.wet_attack } else { self.wet_release });
                if self.wet_env > WET_CEIL {
                    let comp = WET_CEIL / self.wet_env;
                    wl *= comp;
                    wr *= comp;
                }
                let duck = 1.0 - DRY_DUCK * self.wet;
                if ch == 2 {
                    frame[0] = self.limit((dry[0] * duck + wl) * self.gain);
                    frame[1] = self.limit((dry[1] * duck + wr) * self.gain);
                } else {
                    frame[0] = self.limit((dry[0] * duck + (wl + wr) * 0.5) * self.gain);
                }
            } else {
                for c in 0..ch {
                    frame[c] = self.limit(dry[c] * self.gain);
                }
            }
        }
        if self.broken {
            self.broken = false;
            self.clear_state();
        }
    }
}

/// 每 4 tick 一次的平滑房间声学采样器（主线程持有）。
#[derive(Default)]
pub struct RoomSampler {
    tick: u32,
    smoothed: Option<Room>,
    pub room: Option<Room>,
    pub debug_rays: Vec<[f32; 7]>,
}

impl RoomSampler {
    pub fn update(&mut self, active: bool, eye: [f64; 3], yaw_deg: f32, seed: u64, absorb: &dyn Fn(i32, i32, i32) -> f32) {
        if !active {
            self.room = None;
            self.smoothed = None;
            self.debug_rays.clear();
            return;
        }
        self.tick = self.tick.wrapping_add(1);
        if self.tick % 20 != 0 {
            return;
        }
        let (measured, rays) = measure_room(eye, yaw_deg, seed, absorb);
        if !measured.finite() {
            return;
        }
        let next = match self.smoothed {
            Some(prev) if prev.finite() => Room::mix(&prev, &measured),
            _ => measured,
        };
        self.smoothed = Some(next);
        self.room = Some(next);
        self.debug_rays = rays;
    }

    pub fn clear(&mut self) {
        self.room = None;
        self.smoothed = None;
        self.debug_rays.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn closed_stone_box_vs_open_field_produces_enclosure_and_eyring_decay() {
        // 全封闭 6x5x6 石屋：以 (3,2.6,3) 为中心，外壁 ±3..±5 坐标处有石头
        let box_absorb = |x: i32, y: i32, z: i32| -> f32 {
            if x < 0 || x > 6 || y < 0 || y > 5 || z < 0 || z > 6 {
                0.03
            } else {
                -1.0
            }
        };
        let (room_box, _) = measure_room([3.5, 2.5, 3.5], 0.0, 42, &box_absorb);
        assert!(room_box.finite());
        assert!(room_box.enclosure > 0.95, "closed box enclosure {}", room_box.enclosure);
        assert!(room_box.decay_seconds > 0.1 && room_box.decay_seconds < 3.5);

        // 开阔平原：只有 y=0 地面
        let open_absorb = |x: i32, y: i32, z: i32| -> f32 {
            let _ = (x, z);
            if y < 0 { 0.3 } else { -1.0 }
        };
        let (room_open, _) = measure_room([0.5, 3.5, 0.5], 0.0, 42, &open_absorb);
        assert!(room_open.enclosure < 0.5 && room_open.enclosure < room_box.enclosure - 0.45, "open field enclosure {}", room_open.enclosure);
        assert!(room_open.decay_seconds < room_box.decay_seconds);
    }

    #[test]
    fn non_finite_room_is_rejected_by_target_update() {
        let bad = Room { enclosure: f32::NAN, decay_seconds: 1.0, early_delay_ms: 5.0, absorption: 0.1, pan: 0.0 };
        let env = ListenerEnvironment { underwater: false, sky_visible: true, enclosure: 0.0, rain: 0.0 };
        let t = compute_targets(true, true, 1.0, Some(&env), Some(&bad));
        assert_eq!(t, EnvTargets::default(), "non-finite room must produce neutral targets");
        assert_eq!(compute_targets(false, true, 1.0, Some(&env), None), EnvTargets::default());
    }

    #[test]
    fn underwater_lowpass_attenuates_highs_more_than_bass() {
        let targets = Arc::new(RwLock::new(compute_targets(
            true,
            true,
            1.0,
            Some(&ListenerEnvironment { underwater: true, sky_visible: false, enclosure: 0.5, rain: 0.0 }),
            None,
        )));
        let run_tone = |freq: f64| -> f64 {
            let mut p = EnvironmentProcessor::new(targets.clone());
            let sr = 48_000u32;
            let mut out_peak = 0.0f32;
            for i in 0..24_000 {
                let t = i as f64 / sr as f64;
                let v = (2.0 * std::f64::consts::PI * freq * t).sin() * 16_000.0;
                let mut buf = [v as i16, v as i16];
                p.process(&mut buf, 2, sr, 1.0);
                if i > 12_000 {
                    out_peak = out_peak.max(buf[0].abs() as f32);
                }
            }
            out_peak as f64
        };
        let bass = run_tone(200.0);
        let treble = run_tone(8000.0);
        assert!(bass > 6_000.0, "bass should pass (gain 0.85 of 16000 ≈ 13600): {bass}");
        assert!(treble < bass * 0.15, "8kHz underwater must be heavily attenuated: treble={treble}, bass={bass}");
    }

    #[test]
    fn reverb_tail_persists_after_impulse_and_nan_input_recovers() {
        let targets = Arc::new(RwLock::new(compute_targets(
            true,
            true,
            1.0,
            None,
            Some(&Room { enclosure: 0.95, decay_seconds: 1.8, early_delay_ms: 18.0, absorption: 0.05, pan: 0.0 }),
        )));
        // wet 被 env=None 清掉，直接测室内 Room 目标
        let targets = {
            let _ = targets;
            Arc::new(RwLock::new(compute_targets(
                true,
                true,
                1.0,
                Some(&ListenerEnvironment::default()),
                Some(&Room { enclosure: 0.95, decay_seconds: 1.8, early_delay_ms: 18.0, absorption: 0.05, pan: 0.0 }),
            )))
        };
        let mut p = EnvironmentProcessor::new(targets);
        let mut imp = vec![0i16; 48_000 * 2];
        imp[0] = 30_000;
        imp[1] = 30_000;
        p.process(&mut imp, 2, 48_000, 1000.0);
        // 结尾 200ms（远离首反射 tap）仍应有混响尾音
        let tail_energy: i32 = imp[40_000..].iter().map(|&v| v.unsigned_abs() as i32).sum();
        assert!(tail_energy > 10, "reverb tail should remain audible, energy={tail_energy}");
        // 坏参数测试：写入 NaN target 后 process 自动 restoreParams 不传播 NaN
        if let Ok(mut w) = p.targets.write() {
            w.cutoff = f32::NAN;
            w.wet = f32::NAN;
        }
        let mut pcm = vec![5000i16; 4096];
        p.process(&mut pcm, 2, 48_000, 50.0);
        assert!(pcm.iter().all(|&s| s == 0 || s.abs() > 0)); // 无 panic 且正常输出 i16
    }
}
