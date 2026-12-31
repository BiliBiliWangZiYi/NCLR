//! 把布娃娃姿态画成线框。
//!
//! 对应 Java `dev.noendbymurder.client.physics.RagdollRenderer` 的线框分支。
//!
//! ## 这现在是**退路**，不是主渲染
//!
//! 主渲染是 `crate::horizon::renderer`：带玩家真实皮肤的玩家模型（走 Horizon
//! 的「注册渲染器」，因为世界空间的绘制上下文没有带贴图的模型部件）。
//! 只有在下面两种情况下才画线框：
//!
//! * 玩家模型没烘焙出来（理论上不会）；
//! * 这具布娃娃**没有锚点实体**（锚点没生成出来，实体渲染器不会被调用）。
//!
//! ## 线框的画法
//!
//! 与主模组一致：沿胶囊轴上下各一个 10 段圆环，再用 4 根径向线连起来。
//! 用的是**玩家真实的胶囊尺寸**（来自拓扑 JSON 的 `capsuleRadius` 与
//! `capsuleHalfLength`），因此轮廓与玩家的体型一致；细手臂的玩家用 slim 那份
//! 拓扑，轮廓也相应更细。

use mod_api::{RenderLevelStage, RenderLevelStageEvent, WorldDepth, WorldLine};
use crate::physics::math::Vec3;
use crate::physics::state::BodyTransform;

use super::renderer;
use super::state::{self, Bone};

/// 圆环的段数。
const RING_SEGMENTS: usize = 10;

/// 两环之间的径向连线数。
const RADIAL_LINES: usize = 4;

/// 线宽（像素）。
const LINE_WIDTH: f32 = 1.5;

/// 肢体的颜色（0xAARRGGBB）。
const COLOR_BONE: u32 = 0xEE_DD_E6_FF;

/// 根节点（玩家拓扑里的 `body`）的颜色。
const COLOR_ROOT: u32 = 0xEE_FF_A2_3A;

/// 一帧最多画多少条线：每个视角的容量是固定的，超了整批会被拒。
const MAX_LINES: usize = 16 * 1024;

/// 世界渲染：在半透明方块之后把布娃娃画成线框。
pub fn render_level_stage(event: &mut RenderLevelStageEvent<'_>) {
    if event.stage != RenderLevelStage::AfterTranslucentBlocks {
        return;
    }
    if state::size() == 0 {
        return;
    }
    let alpha = event.view.partial_tick as f64;
    let mut lines: Vec<WorldLine> = Vec::new();
    for (id, _, bones, bodies) in state::sample_by_node(alpha) {
        // 有锚点实体的布娃娃由实体渲染器画成带皮肤的玩家模型，这里不重复画。
        if renderer::model_ready() && state::anchor_of(&id).is_some() {
            continue;
        }
        for body in &bodies {
            let Some(bone) = bones.iter().find(|bone| bone.node == body.node) else {
                continue;
            };
            push_capsule(&mut lines, body, bone);
            if lines.len() >= MAX_LINES {
                break;
            }
        }
        if lines.len() >= MAX_LINES {
            break;
        }
    }
    if lines.is_empty() {
        return;
    }
    let _ = event.draw.lines(&lines);
}

/// 把一段胶囊画成线框：上下两个 10 段圆环 + 4 根径向连线。
fn push_capsule(lines: &mut Vec<WorldLine>, body: &BodyTransform, bone: &Bone) {
    let axis = body.orientation.rotate(Vec3::UNIT_Y).normalized();
    let (u, v) = basis(axis);
    let top = body.position.add(axis.scale(bone.half_length));
    let bottom = body.position.sub(axis.scale(bone.half_length));
    let color = if bone.node == "body" {
        COLOR_ROOT
    } else {
        COLOR_BONE
    };

    let top_ring = ring(top, u, v, bone.radius);
    let bottom_ring = ring(bottom, u, v, bone.radius);

    // 两个圆环各 10 段。
    for index in 0..RING_SEGMENTS {
        let next = (index + 1) % RING_SEGMENTS;
        lines.push(segment(&top_ring[index], &top_ring[next], color));
        lines.push(segment(&bottom_ring[index], &bottom_ring[next], color));
    }
    // 4 根径向连线把两环连起来。
    for index in 0..RADIAL_LINES {
        lines.push(segment(&top_ring[index], &bottom_ring[index], color));
    }
}

/// 一条线。
fn segment(from: &Vec3, to: &Vec3, color: u32) -> WorldLine {
    WorldLine::new(
        [from.x, from.y, from.z],
        [to.x, to.y, to.z],
        color,
        LINE_WIDTH,
        WorldDepth::Tested,
    )
}

/// 给一根轴找两个互相垂直、且都与它垂直的向量。
fn basis(axis: Vec3) -> (Vec3, Vec3) {
    let helper = if axis.x.abs() < 0.9 {
        Vec3::UNIT_X
    } else {
        Vec3::UNIT_Z
    };
    let u = helper.sub(axis.scale(helper.dot(axis))).normalized();
    let v = axis.cross(u);
    (u, v)
}

/// 一个圆环上的点（绕圈顺序）。
fn ring(center: Vec3, u: Vec3, v: Vec3, radius: f64) -> Vec<Vec3> {
    (0..RING_SEGMENTS)
        .map(|index| {
            let angle = index as f64 * std::f64::consts::TAU / RING_SEGMENTS as f64;
            center
                .add(u.scale(radius * angle.cos()))
                .add(v.scale(radius * angle.sin()))
        })
        .collect()
}
