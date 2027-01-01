//! Server owns harvested stacks until impact. Clients draw the same rigid
//! transform for every voxel, using the active resource pack's block models.
use super::*;
use std::sync::OnceLock;

const WOODS: &[&str] = &[
    "oak", "birch", "spruce", "acacia", "dark_oak", "jungle", "mangrove", "cherry", "pale_oak",
    "poplar",
];
fn names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let mut v = vec![];
        for name in WOODS {
            v.push(format!("{name}_log"));
            v.push(format!("stripped_{name}_log"));
            if *name != "poplar" {
                v.push(format!("{name}_leaves"));
            }
        }
        for name in [
            "azalea",
            "flowering_azalea",
            "red_poplar",
            "yellow_poplar",
            "orange_poplar",
        ] {
            v.push(format!("{name}_leaves"));
        }
        v
    })
}
pub fn models(e: &mut StandaloneModelsEvent<'_>) {
    e.models
        .extend(names().iter().map(|name| format!("minecraft:block/{name}")));
}

#[derive(PayloadCodec)]
struct Piece {
    x: i32,
    y: i32,
    z: i32,
    model: u8,
    axis: u8,
}

#[derive(PayloadCodec)]
struct Pose {
    x: i32,
    y: i32,
    z: i32,
    dx: f32,
    dz: f32,
    start: i64,
    duration: i32,
    parts: Vec<Piece>,
}

impl Pose {
    fn cut(&self) -> Pos {
        [self.x, self.y, self.z]
    }
    fn pivot(&self) -> [f64; 3] {
        [self.x as f64 + 0.5, self.y as f64, self.z as f64 + 0.5]
    }
    // Rotation about the horizontal axis perpendicular to the fall direction.
    fn rotation(&self, t: f32) -> [[f32; 3]; 3] {
        let t = t.clamp(0., 1.);
        let angle = std::f32::consts::FRAC_PI_2 * (0.09 * t + 0.26 * t * t + 0.65 * t * t * t);
        let (s, c) = angle.sin_cos();
        let (x, z) = (self.dx, self.dz);
        let a = 1. - c;
        [
            [1. - a * x * x, s * x, -a * x * z],
            [-s * x, c, -s * z],
            [-a * x * z, s * z, 1. - a * z * z],
        ]
    }
}

fn rotate(m: [[f32; 3]; 3], [x, y, z]: [f32; 3]) -> [f32; 3] {
    m.map(|r| r[0] * x + r[1] * y + r[2] * z)
}

static SEND: OnceLock<ToClient<Pose>> = OnceLock::new();
pub fn register(r: &mut dyn Registrar) {
    let mut handlers = r.payload_handlers();
    let mut channels = handlers.registrar("1");
    let _ = SEND
        .set(channels.play_to_client_typed(PayloadId("civilization:falling_tree".into()), receive));
}

pub(super) struct Tree {
    level: LevelRef,
    pose: Pose,
    drops: Vec<(Pos, ItemStack)>,
}
static FALLING: Mutex<Vec<Tree>> = Mutex::new(Vec::new());
impl Tree {
    pub(super) fn new(
        level: LevelRef,
        [x, y, z]: Pos,
        player: [f64; 3],
        height: i32,
        start: i64,
    ) -> Self {
        let dx = x as f64 + 0.5 - player[0];
        let dz = z as f64 + 0.5 - player[2];
        let len = dx.hypot(dz);
        let (dx, dz) = if len < 0.01 {
            (1., 0.)
        } else {
            ((dx / len) as f32, (dz / len) as f32)
        };
        let duration = (14. + 7. * (height as f32).sqrt()).round().clamp(24., 54.) as i32;
        Self {
            level,
            pose: Pose {
                x,
                y,
                z,
                dx,
                dz,
                start,
                duration,
                parts: vec![],
            },
            drops: vec![],
        }
    }
    pub(super) fn add(
        &mut self,
        h: &dyn Host,
        [x, y, z]: Pos,
        s: BlockState,
        loot: Vec<ItemStack>,
    ) {
        self.collect([x, y, z], loot);
        let id = s.block().id(h);
        let Some(model) = names()
            .iter()
            .position(|v| Some(v.as_str()) == id.strip_prefix("minecraft:"))
        else {
            return;
        };
        let axis = match s.property(&h.block_states(), "axis").ok().flatten() {
            Some("x") => 1,
            Some("z") => 2,
            _ => 0,
        };
        self.pose.parts.push(Piece {
            x,
            y,
            z,
            model: model as u8,
            axis,
        });
    }
    pub(super) fn collect(&mut self, pos: Pos, loot: impl IntoIterator<Item = ItemStack>) {
        self.drops.extend(loot.into_iter().map(|s| (pos, s)));
    }
    pub(super) fn show(&self, h: &mut dyn ServerHost) {
        if let Some(tx) = SEND.get() {
            let _ = tx.send_near(h, self.level, self.pose.pivot(), 96., None, &self.pose);
        }
    }
    pub(super) fn begin(mut self, h: &mut dyn ServerHost) {
        self.pose.start = self.level.game_time(h).unwrap_or(self.pose.start);
        self.show(h);
        let _ = self.level.play_sound(
            h,
            "minecraft:block.wood.break",
            self.pose.pivot(),
            SoundSource::Blocks,
            1.4,
            0.55,
        );
        FALLING.lock().unwrap().push(self);
    }
    pub(super) fn release(self, h: &mut dyn ServerHost) {
        let cut = self.pose.cut();
        let m = self.pose.rotation(1.);
        let level = self.level;
        let mut tip = cut;
        let mut top = cut[1];
        for (pos, stack) in self.drops {
            let delta =
                std::array::from_fn(|i| (pos[i] - cut[i]) as f32 + if i == 1 { 0.5 } else { 0. });
            let offset = rotate(m, delta);
            let pivot = self.pose.pivot();
            let mut at = std::array::from_fn(|i| (pivot[i] + offset[i] as f64).floor() as i32);
            at[1] = at[1].max(cut[1]);
            // The canopy may pass through terrain. Keep the loot accessible.
            for _ in 0..8 {
                let Some(s) = level.block_state(h, at) else {
                    break;
                };
                if h.block_states().is_solid_render(s) != Some(true) {
                    break;
                }
                at[1] += 1;
            }
            if !level
                .block_state(h, at)
                .is_some_and(|s| h.block_states().is_solid_render(s) != Some(true))
            {
                at = cut;
            }
            if pos[1] > top {
                top = pos[1];
                tip = at;
            }
            let _ = level.pop_resource(h, at, stack);
        }
        if let Some(piece) = self
            .pose
            .parts
            .iter()
            .find(|p| names()[p.model as usize].ends_with("_leaves"))
            && let Some(s) =
                h.block_state_id(&format!("minecraft:{}", names()[piece.model as usize]))
        {
            let _ = level.block_break_effect(h, tip, s);
        }
        let at = tip.map(|v| v as f64 + 0.5);
        let _ = level.play_sound(
            h,
            "minecraft:block.wood.fall",
            at,
            SoundSource::Blocks,
            2.,
            0.55,
        );
    }
}

pub(super) fn tick(h: &mut dyn ServerHost, flush: bool) {
    let trees = std::mem::take(&mut *FALLING.lock().unwrap());
    for tree in trees {
        if flush
            || tree
                .level
                .game_time(h)
                .is_none_or(|now| now >= tree.pose.start + i64::from(tree.pose.duration))
        {
            tree.release(h);
        } else {
            FALLING.lock().unwrap().push(tree);
        }
    }
}

struct Batch {
    model: ModelRef,
    axis: u8,
    blocks: Vec<([f32; 3], u32, LightCoords)>,
}
struct Visual {
    pose: Pose,
    batches: Vec<Batch>,
}
static VISUALS: Mutex<Vec<Visual>> = Mutex::new(Vec::new());
pub fn clear() {
    VISUALS.lock().unwrap().clear();
}

fn receive(mut pose: Pose, ctx: &mut dyn IPayloadContext) -> Result<(), String> {
    let h = ctx.client_host().map_err(|e| format!("{e:?}"))?;
    let Some(l) = h.client_session().client_level() else {
        return Ok(());
    };
    let mut batches: HashMap<(u8, u8), Batch> = HashMap::new();
    let pivot = pose.pivot();
    for piece in std::mem::take(&mut pose.parts) {
        let Some(name) = names().get(piece.model as usize) else {
            continue;
        };
        let key = (piece.model, piece.axis);
        let batch = match batches.entry(key) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                let Ok(id) = Identifier::parse(&format!("minecraft:block/{name}")) else {
                    continue;
                };
                let Ok(model) = h.render_assets().model(&id) else {
                    continue;
                };
                e.insert(Batch {
                    model,
                    axis: piece.axis,
                    blocks: vec![],
                })
            }
        };
        let pos = [piece.x, piece.y, piece.z];
        let tint = h
            .block_state_id(&format!("minecraft:{name}"))
            .and_then(|s| h.block_tint_color(s, 0, pos))
            .unwrap_or(0xffffff)
            | 0xff000000;
        let sky = l
            .brightness(h, LightLayer::Sky, pos)
            .unwrap_or(15)
            .clamp(8, 15) as u8;
        let block = l
            .brightness(h, LightLayer::Block, pos)
            .unwrap_or(0)
            .clamp(0, 15) as u8;
        let light = LightCoords::new(block, sky).unwrap();
        let local = std::array::from_fn(|i| (pos[i] as f64 + 0.5 - pivot[i]) as f32);
        batch.blocks.push((local, tint, light));
    }
    let mut list = VISUALS.lock().unwrap();
    list.retain(|v| v.pose.cut() != pose.cut());
    list.push(Visual {
        pose,
        batches: batches.into_values().collect(),
    });
    Ok(())
}

pub fn render(e: &mut RenderLevelStageEvent<'_>) {
    if e.stage != RenderLevelStage::AfterOpaqueBlocks {
        return;
    }
    VISUALS.lock().unwrap().retain(|v| {
        let elapsed = (e.view.game_time - v.pose.start) as f32 + e.view.partial_tick;
        let t = elapsed / v.pose.duration as f32;
        // The entity renderer interpolates from the previous tick. Keep the
        // horizontal pose through the tick in which the drops first spawn.
        if elapsed >= v.pose.duration as f32 + 1. || elapsed < -40. {
            return false;
        }
        let m = v.pose.rotation(t);
        for b in &v.batches {
            // Turn horizontal branches about their own centre before rotating the whole tree.
            let axes = m.map(|[x, y, z]| match b.axis {
                1 => [-y, x, z],
                2 => [x, z, -y],
                _ => [x, y, z],
            });
            let half = rotate(axes, [0.5; 3]);
            let mut copies = Vec::with_capacity(b.blocks.len());
            for &(local, tint, light) in &b.blocks {
                let centre = rotate(m, local);
                let transform = std::array::from_fn(|i| {
                    let row = i / 4;
                    if i % 4 == 3 {
                        centre[row] - half[row]
                    } else {
                        axes[row][i % 4]
                    }
                });
                copies.push(ModelInstance::new(
                    v.pose.pivot(),
                    transform,
                    tint,
                    light,
                    Overlay::NONE,
                ));
            }
            let _ = e.draw.draw_model_instances(b.model, &copies);
        }
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pose(dx: f32, dz: f32) -> Pose {
        Pose {
            x: 0,
            y: 0,
            z: 0,
            dx,
            dz,
            start: 0,
            duration: 32,
            parts: vec![],
        }
    }

    #[test]
    fn canopy_and_trunk_rotate_together_to_horizontal() {
        for (x, z) in [(1., 0.), (0., -1.), (-0.6, 0.8)] {
            let p = pose(x, z);
            let vertical = [0., 8., 0.];
            assert_eq!(rotate(p.rotation(0.), vertical), vertical);
            let end = rotate(p.rotation(1.), vertical);
            assert!(
                (end[0] - 8. * x).abs() < 0.0001
                    && end[1].abs() < 0.0001
                    && (end[2] - 8. * z).abs() < 0.0001
            );
            for t in 0..=32 {
                let r = p.rotation(t as f32 / 32.);
                let a = rotate(r, [0., 1., 0.]);
                let b = rotate(r, [2., 8., -1.]);
                let d: f32 = (0..3).map(|i| (a[i] - b[i]).powi(2)).sum();
                assert!((d - 54.).abs() < 0.0001);
            }
        }
    }
}
