//! `sp.mixin.ParticleManagerMixin` on `ParticleEngine`. The helper (`src/mixins/`) runs it at
//! `tick`'s TAIL with the engine's particle queues (`@Shadow particles`: the engine's own list,
//! then each render group's) and what it reads from `Minecraft`.
use std::sync::Mutex;

use crate::sp_config::{self, SPConfig};

const SMARTPARTICLES_CLEAR_PROTECTION_DISTANCE_SQ: f64 = 25.0;
const SMARTPARTICLES_WEATHER_PROTECTION_DISTANCE_SQ: f64 = 512.0;
const SMARTPARTICLES_OFFSCREEN_PENALTY: f64 = 1.0e10;

/// `SPAccessor` (a particle's `x`, `y`, `z`) and `Particle.remove()`, for the engine's particle type.
pub struct SPAccessor<'a, P> {
    pub get_xyz: &'a dyn Fn(&P) -> [f64; 3],
    pub remove: &'a dyn Fn(&mut P),
}

/// What the injection reads from `Minecraft` at the engine's tick.
pub struct Client {
    /// `client.player` position, `None` without a player.
    pub player: Option<[f64; 3]>,
    /// `mainCamera.position()`.
    pub camera_position: [f64; 3],
    /// `mainCamera.rotation()` as its yaw and pitch, degrees (`Camera.rotation` is
    /// `rotationYXZ(π - yRot, -xRot, -roll)`: the roll leaves the forward vector alone).
    pub camera_y_rot: f32,
    pub camera_x_rot: f32,
    /// `client.options.fov().get()`.
    pub fov: f64,
    /// `client.level != null && (level.isRaining() || level.isThundering())`.
    pub raining_or_thundering: bool,
}

/// The mixin's `@Unique` fields.
struct State {
    /// `smartparticles$heapParticles` (as queue, index) and `smartparticles$heapScores`.
    heap_particles: Option<Vec<(usize, usize)>>,
    heap_scores: Vec<f64>,
    cached_fov: f64,
    cached_frustum_threshold_sq: f64,
}

static STATE: Mutex<State> = Mutex::new(State {
    heap_particles: None,
    heap_scores: Vec::new(),
    cached_fov: f64::NAN,
    cached_frustum_threshold_sq: 0.0,
});

/// `smartparticles$enforceParticleLimit`. `particles` are the engine's queues; the particles to
/// remove are taken out of them (`iterator.remove()`) and `remove()`d.
pub fn enforce_particle_limit<P>(client: &Client, particles: &mut [&mut Vec<P>], acc: &SPAccessor<'_, P>) {
    let mut state = STATE.lock().unwrap();
    let config = SPConfig::get();
    let limit = sp_config::clamp_particle_limit(config.particle_limit);
    let smart_culling = config.smart_camera_culling;

    let Some([player_x, player_y, player_z]) = client.player else {
        release_oversized_buffers(&mut state, limit);
        return;
    };

    let total = count_particles(particles);
    if total == 0 {
        release_oversized_buffers(&mut state, limit);
        return;
    }

    if limit == 0 {
        clear_all_particles(particles, acc);
        release_oversized_buffers(&mut state, 0);
        return;
    }

    if !smart_culling && total <= limit as usize {
        release_oversized_buffers(&mut state, limit);
        return;
    }

    let [camera_x, camera_y, camera_z] = client.camera_position;
    // `new Vector3f(0, 0, -1).rotate(camera.rotation())`.
    let (yaw, pitch) = (f64::from(client.camera_y_rot).to_radians(), f64::from(client.camera_x_rot).to_radians());
    let direction_x = (-yaw.sin() * pitch.cos()) as f32 as f64;
    let direction_y = (-pitch.sin()) as f32 as f64;
    let direction_z = (yaw.cos() * pitch.cos()) as f32 as f64;

    let fov = client.fov;
    if fov.total_cmp(&state.cached_fov) != std::cmp::Ordering::Equal {
        let threshold = ((fov / 2.0) + 30.0).to_radians().cos();
        state.cached_fov = fov;
        state.cached_frustum_threshold_sq = threshold * threshold;
    }

    let protection_distance_sq = if client.raining_or_thundering {
        SMARTPARTICLES_WEATHER_PROTECTION_DISTANCE_SQ
    } else {
        SMARTPARTICLES_CLEAR_PROTECTION_DISTANCE_SQ
    };
    let frustum_threshold_sq = state.cached_frustum_threshold_sq;
    let view = View {
        player: [player_x, player_y, player_z],
        camera: [camera_x, camera_y, camera_z],
        direction: [direction_x, direction_y, direction_z],
        protection_distance_sq,
        frustum_threshold_sq,
    };

    if smart_culling && total <= limit as usize {
        cull_outside_camera(particles, &view, acc);
        release_oversized_buffers(&mut state, limit);
        return;
    }

    select_best_particles(&mut state, particles, limit, smart_culling, &view, acc);
}

struct View {
    player: [f64; 3],
    camera: [f64; 3],
    direction: [f64; 3],
    protection_distance_sq: f64,
    frustum_threshold_sq: f64,
}

fn count_particles<P>(particles: &[&mut Vec<P>]) -> usize {
    particles.iter().map(|group| group.len()).sum()
}

fn clear_all_particles<P>(particles: &mut [&mut Vec<P>], acc: &SPAccessor<'_, P>) {
    for group in particles.iter_mut() {
        for particle in group.iter_mut() {
            (acc.remove)(particle);
            decrement_group_count(particle);
        }
        group.clear();
    }
}

fn distance_sq<P>(particle: &P, view: &View, acc: &SPAccessor<'_, P>) -> (f64, f64, f64, f64) {
    let [x, y, z] = (acc.get_xyz)(particle);
    let dx = x - view.player[0];
    let dy = y - view.player[1];
    let dz = z - view.player[2];
    (x, y, z, dx * dx + dy * dy + dz * dz)
}

fn cull_outside_camera<P>(particles: &mut [&mut Vec<P>], view: &View, acc: &SPAccessor<'_, P>) {
    for group in particles.iter_mut() {
        if group.is_empty() {
            continue;
        }
        group.retain_mut(|particle| {
            let (x, y, z, distance_sq) = distance_sq(particle, view, acc);
            if distance_sq > view.protection_distance_sq && !is_inside_camera_cone(x, y, z, view) {
                (acc.remove)(particle);
                decrement_group_count(particle);
                return false;
            }
            true
        });
    }
}

fn select_best_particles<P>(
    state: &mut State,
    particles: &mut [&mut Vec<P>],
    limit: i32,
    smart_culling: bool,
    view: &View,
    acc: &SPAccessor<'_, P>,
) {
    ensure_buffer_capacity(state, limit);
    let limit = limit as usize;
    let heap_particles = state.heap_particles.as_mut().expect("ensured above");
    let heap_scores = &mut state.heap_scores;
    heap_particles.clear();
    heap_scores.clear();
    let mut replaced_heap_entry = false;
    // `iterator.remove()` during the walk: marked here, taken out after it.
    let mut removed: Vec<Vec<bool>> = particles.iter().map(|g| vec![false; g.len()]).collect();

    for (queue, group) in particles.iter_mut().enumerate() {
        if group.is_empty() {
            continue;
        }
        for (index, particle) in group.iter_mut().enumerate() {
            let (x, y, z, distance_sq) = distance_sq(particle, view, acc);
            let protected_particle = distance_sq <= view.protection_distance_sq;
            let inside_camera = protected_particle || is_inside_camera_cone(x, y, z, view);

            if smart_culling && !inside_camera {
                removed[queue][index] = true;
                (acc.remove)(particle);
                decrement_group_count(particle);
                continue;
            }

            let mut score = distance_sq;
            if !smart_culling && !inside_camera {
                score += SMARTPARTICLES_OFFSCREEN_PENALTY;
            }

            if heap_particles.len() < limit {
                heap_particles.push((queue, index));
                heap_scores.push(score);
                let last = heap_particles.len() - 1;
                heap_sift_up(heap_particles, heap_scores, last);
            } else if score < heap_scores[0] {
                heap_particles[0] = (queue, index);
                heap_scores[0] = score;
                let size = heap_particles.len();
                heap_sift_down(heap_particles, heap_scores, size, 0);
                replaced_heap_entry = true;
            } else {
                removed[queue][index] = true;
                (acc.remove)(particle);
                decrement_group_count(particle);
            }
        }
    }

    if replaced_heap_entry {
        // `keep`: the heap's particles.
        let mut keep: Vec<Vec<bool>> = particles.iter().map(|g| vec![false; g.len()]).collect();
        for &(queue, index) in heap_particles.iter() {
            keep[queue][index] = true;
        }
        for (queue, group) in particles.iter_mut().enumerate() {
            for (index, particle) in group.iter_mut().enumerate() {
                if !removed[queue][index] && !keep[queue][index] {
                    removed[queue][index] = true;
                    (acc.remove)(particle);
                    decrement_group_count(particle);
                }
            }
        }
    }

    for (queue, group) in particles.iter_mut().enumerate() {
        let mut index = 0;
        group.retain(|_| {
            let keep = !removed[queue][index];
            index += 1;
            keep
        });
    }
    // `Arrays.fill(heapParticles, 0, heapSize, null)`.
    heap_particles.clear();
}

fn is_inside_camera_cone(particle_x: f64, particle_y: f64, particle_z: f64, view: &View) -> bool {
    let x = particle_x - view.camera[0];
    let y = particle_y - view.camera[1];
    let z = particle_z - view.camera[2];
    let dot = x * view.direction[0] + y * view.direction[1] + z * view.direction[2];
    if dot <= 0.0 {
        return false;
    }
    let distance_sq = x * x + y * y + z * z;
    dot * dot > view.frustum_threshold_sq * distance_sq
}

fn ensure_buffer_capacity(state: &mut State, limit: i32) {
    let shrink_threshold = 8192.max(limit as usize * 4);
    let capacity = state.heap_particles.as_ref().map(Vec::capacity);
    if capacity.is_none_or(|c| c < limit as usize || c > shrink_threshold) {
        state.heap_particles = Some(Vec::with_capacity(limit as usize));
        state.heap_scores = Vec::with_capacity(limit as usize);
    }
}

fn release_oversized_buffers(state: &mut State, limit: i32) {
    let Some(heap) = &state.heap_particles else {
        return;
    };
    let shrink_threshold = 8192.max(limit as usize * 4);
    if heap.capacity() > shrink_threshold {
        state.heap_particles = None;
        state.heap_scores = Vec::new();
    }
}

/// `smartparticles$decrementGroupCount`: `trackedParticleCounts` per `ParticleLimit`. Horizon
/// counts a limited particle (`SPORE_BLOSSOM`) from the live particles themselves, so taking it
/// out of its queue is the decrement.
fn decrement_group_count<P>(_particle: &P) {}

fn heap_sift_up(particles: &mut [(usize, usize)], scores: &mut [f64], mut index: usize) {
    while index > 0 {
        let parent = (index - 1) >> 1;
        if scores[parent] >= scores[index] {
            return;
        }
        swap(particles, scores, parent, index);
        index = parent;
    }
}

fn heap_sift_down(particles: &mut [(usize, usize)], scores: &mut [f64], size: usize, mut index: usize) {
    loop {
        let left = (index << 1) + 1;
        if left >= size {
            return;
        }
        let right = left + 1;
        let largest = if right < size && scores[right] > scores[left] { right } else { left };
        if scores[index] >= scores[largest] {
            return;
        }
        swap(particles, scores, index, largest);
        index = largest;
    }
}

fn swap(particles: &mut [(usize, usize)], scores: &mut [f64], first: usize, second: usize) {
    particles.swap(first, second);
    scores.swap(first, second);
}
