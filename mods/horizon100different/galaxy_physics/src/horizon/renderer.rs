//! 用玩家真实皮肤把布娃娃画成玩家模型。
//!
//! ## 为什么走「实体渲染器」这条路
//!
//! typed API 的**世界空间**绘制上下文（`WorldDrawContext`）只有线和无贴图的面：
//! 带贴图的模型部件（`model_part`）只存在于**实体的局部上下文**里。
//! 而布娃娃是永久的、不是实体，死玩家的实体 20 tick 后就没了——
//! 所以不能靠死玩家自己画。
//!
//! 于是用 Horizon 自带的机制绕开这堵墙：
//!
//! * 模组声明一个 content 实体类型（`data/galaxy_physics/horizon/entity_type/ragdoll.json`）
//!   当**锚点实体**；服务端每 tick 把它挪到布娃娃根节点上。
//! * 客户端给这个类型注册一个渲染器。渲染器的姿势栈起点就是**实体的位置**
//!   （世界空间），而 `model_part` 能指定 sprite 名——皮肤在共享图集里的
//!   sprite 名就是皮肤 URL ⇒ 带真实皮肤的玩家模型就画出来了。
//!
//! ⚠️ 锚点模板**必须**是 living（`minecraft:villager`），**不能**是投射物
//! （`minecraft:snowball`）：客户端会对投射物类型**自己跑一套本地物理**，把锚点
//! 拉到地面，而服务端把锚点钉在渲染原点 ⇒ 两边不一致 ⇒ 尸体整体画偏。
//! 生物模板在客户端是服务端权威的，客户端的锚点坐标就等于服务端的。
//! 实测见 [`crate::horizon::server::summon_anchor`] 的注释。
//!
//! 不用 native / mixin，不用重建游戏。
//!
//! ## 坐标约定
//!
//! 照搬 Java `RagdollModelRenderer.applySegment`，顺序一步不改：
//!
//! ```text
//! translate(相对锚点的位移)
//!   × 物理朝向（四元数）
//!   × R_y(π)            模型前(−Z) → 物理前(+Z)
//!   × scale(−1,−1,1)    模型 +Y(下) → 世界上方
//!   × translate(−center) 模型方块中心对到胶囊中心
//! ```
//!
//! 「相对锚点的位移」= `身体的世界坐标 − 渲染原点`，而**渲染原点就是同一采样
//! 时刻插值出来的根节点位置**——锚点实体正好钉在那个位置上（贴体锚点，见
//! [`crate::horizon::server::follow_anchor`]）。于是这个差值摆到锚点实体上之后，
//! 世界坐标就是物理算出来的**绝对坐标**——和 Java 主模组
//! `transform.position() - camera` 一个口径。
//!
//! ⚠️ 锚点与姿态**必须用同一对帧插值**：引擎插值锚点位置用的是"上一 tick →
//! 本 tick"按 partial 插，我们的姿态也必须用同样的两帧、同样的 partial，
//! 否则整具尸体会整体偏掉一 tick 的位移（下落时约半格，画面上就是"画高一点、
//! 然后下落"）。喂快照的时机因此改成"渲染时喂"，见
//! [`crate::horizon::state::pump`]。
//!
//! 盔甲用同一套变换（主模组的 `RagdollArmorRenderer` 也是这么做的：它复用
//! `RagdollModelRenderer.applySegment`）；手持物在这之后还要接上原版
//! `HeldItemLayer` 的那几步（手臂枢轴 → 绕 X −90° → 绕 Y 180° → 手掌偏移），
//! 见 [`draw_hand_items`]。

use std::sync::{LazyLock, Mutex};

use mod_api::{
    BlockEntityDrawContext, ClientHost, EntityRenderState, EntityRenderer, ItemDisplayContext,
    ItemStack, ModelPart,
};

use crate::physics::math::{Quat, Vec3};

use super::equipment::{self, ArmorSlot};
use super::player_model::{self, Segment};
use super::playerskin::FALLBACK_SKIN;
use super::state;

/// 锚点实体的类型 id。
///
/// 对应包里的 `data/galaxy_physics/horizon/entity_type/ragdoll.json`。
pub const ENTITY_TYPE: &str = "galaxy_physics:ragdoll";

/// 宽手臂玩家模型层。
const LAYER_WIDE: &str = "minecraft:player#main";
/// 细手臂玩家模型层。
const LAYER_SLIM: &str = "minecraft:player_slim#main";

/// 盔甲的模型层。
///
/// Horizon 26.3 按槽位分开画盔甲：头盔、胸甲、靴子各一层，护腿单独一层
/// （`player#leggings`）。每层只画自己那部分的部件。
const ARMOR_LAYERS: [(ArmorSlot, &str); 4] = [
    (ArmorSlot::Head, "minecraft:player#helmet"),
    (ArmorSlot::Chest, "minecraft:player#chestplate"),
    (ArmorSlot::Legs, "minecraft:player#leggings"),
    (ArmorSlot::Feet, "minecraft:player#boots"),
];

/// 白色（不染色）。`model_part` 的 tint 是 `0xRRGGBB`。
const TINT_WHITE: u32 = 0x00FF_FFFF;

/// 烘焙好的玩家模型。
///
/// 烘焙一次就够：API 文档说「烘一次，像渲染器那样，每帧只摆姿势」；
/// 而且**玩家模型层是「没有生物用的原版层」、每次调用都要重读资源**，很慢。
static MODELS: LazyLock<Mutex<Models>> = LazyLock::new(|| Mutex::new(Models::default()));

/// 两套玩家模型 + 盔甲模型。
#[derive(Default)]
struct Models {
    /// 宽手臂（Steve）。
    wide: Option<ModelPart>,
    /// 细手臂（Alex）。
    slim: Option<ModelPart>,
    /// 盔甲模型：按槽位。
    armor: Vec<(ArmorSlot, ModelPart)>,
}

/// 烘焙玩家模型与盔甲模型（客户端 setup 时调用）。
pub fn bake(host: &dyn ClientHost) {
    let wide = host.bake_layer(LAYER_WIDE);
    let slim = host.bake_layer(LAYER_SLIM);
    let armor = ARMOR_LAYERS
        .iter()
        .filter_map(|(slot, layer)| host.bake_layer(layer).map(|model| (*slot, model)))
        .collect();
    if let Ok(mut models) = MODELS.lock() {
        models.wide = wide;
        models.slim = slim;
        models.armor = armor;
    }
}

/// 玩家模型烘焙好了吗？
///
/// 没烘好的话，线框那条退路才顶上（见 [`crate::horizon::render`]）。
pub fn model_ready() -> bool {
    MODELS
        .lock()
        .map(|models| models.wide.is_some())
        .unwrap_or(false)
}

/// 布娃娃的客户端渲染器。
///
/// 每具布娃娃对应一个锚点实体；渲染器按实体 id 找回自己的姿态与皮肤。
pub struct RagdollRenderer;

impl EntityRenderer for RagdollRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let Some(frame) = state::sample_entity(entity.id, entity.partial as f64) else {
            // 这具布娃娃没有姿态（锚点是存档里留下的旧实体，物理状态已经没了）：
            // 什么都不画，让实体的默认画法接手。
            return Ok(());
        };
        let segments = player_model::segments(frame.slim);
        if segments.is_empty() {
            return Ok(());
        }
        // 渲染原点：**同一采样时刻**插值出来的根节点位置。
        //
        // 锚点实体就钉在这个位置上（贴体锚点），于是各段按
        // `身体的世界坐标 − 原点` 摆 ⇒ 画面上的世界坐标就是物理算出来的
        // 绝对坐标，和 Java 主模组一致。
        let origin = frame.origin;

        let Ok(models) = MODELS.lock() else {
            return Ok(());
        };
        let model = if frame.slim {
            models.slim.as_ref()
        } else {
            models.wide.as_ref()
        };
        let Some(model) = model else {
            return Ok(());
        };

        // 皮肤：拿不到就用原版默认皮肤——**绝不因为拿不到皮肤就不画**。
        let skin = frame.skin.as_deref().unwrap_or(FALLBACK_SKIN);
        for segment in segments {
            let Some(body) = frame.bodies.get(segment.node) else {
                continue;
            };
            let Some(part) = model.get_child(segment.part) else {
                continue;
            };
            draw_segment(draw, segment, body, origin, part, skin);
        }

        // 盔甲：压在皮肤之上。
        draw_armor(draw, &frame, segments, origin, &models.armor);

        // 两只手拿着的东西。
        draw_hand_items(draw, &frame, segments, origin, model);
        Ok(())
    }
}

/// 画一段：把「胶囊中心 + 四元数」变成模型方块要用的位姿。
///
/// 返回皮肤贴图有没有画出来（sprite 不在图集里就是没有）。
fn draw_segment(
    draw: &mut dyn BlockEntityDrawContext,
    segment: &Segment,
    body: &crate::physics::state::BodyTransform,
    origin: [f64; 3],
    part: &ModelPart,
    sprite: &str,
) -> bool {
    draw.push();
    // 1. 位移到该段相对渲染原点的位置（= 相对锚点实体的位置）。
    let offset = [
        (body.position.x - origin[0]) as f32,
        (body.position.y - origin[1]) as f32,
        (body.position.z - origin[2]) as f32,
    ];
    draw.translate(offset);
    // 2. 物理朝向。
    apply_orientation(draw, body.orientation);
    // 3. 模型坐标 → 世界坐标：模型前(−Z) 对上物理前(+Z)，模型 +Y(下) 翻成上。
    draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
    draw.scale([-1.0, -1.0, 1.0]);
    // 4. 方块中心对到胶囊中心。
    draw.translate([
        -(segment.center[0] as f32),
        -(segment.center[1] as f32),
        -(segment.center[2] as f32),
    ]);
    // 5. 画。皮肤还没下好时退回原版默认皮肤——**绝不因为拿不到皮肤就不画**。
    let ok = draw.model_part(part, sprite, TINT_WHITE)
        || draw.model_part(part, FALLBACK_SKIN, TINT_WHITE);
    draw.pop();
    ok
}

/// 画死者身上的盔甲。
///
/// 各槽位画哪些部件照搬主模组 `RagdollArmorRenderer.partsFor`：
/// 头盔画头（连同帽子那层），胸甲画躯干与两条手臂，护腿画躯干与两条腿，
/// 靴子只画两条腿——免得"靴子把整条腿涂满"。
fn draw_armor(
    draw: &mut dyn BlockEntityDrawContext,
    frame: &state::EntityFrame,
    segments: &[Segment],
    origin: [f64; 3],
    armor: &[(ArmorSlot, ModelPart)],
) {
    for (slot, item) in [
        (ArmorSlot::Head, &frame.equipment.head),
        (ArmorSlot::Chest, &frame.equipment.chest),
        (ArmorSlot::Legs, &frame.equipment.legs),
        (ArmorSlot::Feet, &frame.equipment.feet),
    ] {
        let Some(item) = item else {
            continue;
        };
        let Some(sprite) = equipment::armor_sprite(&item.id, slot) else {
            continue;
        };
        let Some((_, model)) = armor.iter().find(|(candidate, _)| *candidate == slot) else {
            continue;
        };
        for (node, part_names) in armor_parts(slot) {
            let Some(body) = frame.bodies.get(*node) else {
                continue;
            };
            let Some(segment) = segments.iter().find(|segment| segment.node == *node) else {
                continue;
            };
            for part_name in *part_names {
                let Some(part) = model.get_child(part_name) else {
                    continue;
                };
                draw_segment(draw, segment, body, origin, part, &sprite);
            }
        }
    }
}

/// 各槽位的盔甲要画哪些部件：`(物理节点名, 模型部件名)`。
fn armor_parts(slot: ArmorSlot) -> &'static [(&'static str, &'static [&'static str])] {
    match slot {
        ArmorSlot::Head => &[("head", &["head", "hat"])],
        ArmorSlot::Chest => &[
            ("body", &["body"]),
            ("armL", &["left_arm"]),
            ("armR", &["right_arm"]),
        ],
        ArmorSlot::Legs => &[
            ("body", &["body"]),
            ("legL", &["left_leg"]),
            ("legR", &["right_leg"]),
        ],
        ArmorSlot::Feet => &[("legL", &["left_leg"]), ("legR", &["right_leg"])],
    }
}

/// 画两只手拿着的东西。
///
/// 变换**一步不差地照搬** Java 主模组 `RagdollModelRenderer.renderHeldItem`
/// （那套数学本身照搬的是原版 `HeldItemLayer#renderArmWithItem`）：
///
/// 1. `applySegment`：与身体同一套变换（位移 → 物理朝向 → `R_y(π)` → `scale(−1,−1,1)`
///    → `translate(−center)`）。
/// 2. `ModelPart.translateAndRotate`：手臂方块自己的枢轴与旋转。
/// 3. 原版手持物变换：绕 X 转 −90°、绕 Y 转 180°。
/// 4. 手掌偏移：右手 `−1/16 + 2/16`，左手 `+1/16 − 2/16`；y `0.125`、z `−0.625`。
///
/// 物品自身的显示变换（`thirdperson_righthand` 那一套）由物品模型带，
/// `draw.item` 会自己套上——所以这里**不要**再翻坐标系。
fn draw_hand_items(
    draw: &mut dyn BlockEntityDrawContext,
    frame: &state::EntityFrame,
    segments: &[Segment],
    origin: [f64; 3],
    model: &ModelPart,
) {
    for (node, part_name, hand, display) in [
        (
            "armR",
            "right_arm",
            mod_api::Hand::Main,
            ItemDisplayContext::ThirdPersonRightHand,
        ),
        (
            "armL",
            "left_arm",
            mod_api::Hand::Off,
            ItemDisplayContext::ThirdPersonLeftHand,
        ),
    ] {
        let Some((key, count)) = state::hand_item_of(&frame.id, hand) else {
            continue;
        };
        let Some(stack) = ItemStack::new(key, count) else {
            continue;
        };
        let Some(body) = frame.bodies.get(node) else {
            continue;
        };
        let Some(segment) = segments.iter().find(|segment| segment.node == node) else {
            continue;
        };
        let Some(part) = model.get_child(part_name) else {
            continue;
        };
        let left = matches!(hand, mod_api::Hand::Off);

        draw.push();
        // 1. 与身体同一套变换（Java `applySegment`）。
        let offset = [
            (body.position.x - origin[0]) as f32,
            (body.position.y - origin[1]) as f32,
            (body.position.z - origin[2]) as f32,
        ];
        draw.translate(offset);
        apply_orientation(draw, body.orientation);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        draw.scale([-1.0, -1.0, 1.0]);
        draw.translate([
            -(segment.center[0] as f32),
            -(segment.center[1] as f32),
            -(segment.center[2] as f32),
        ]);
        // 2. 手臂方块自己的枢轴与旋转（Java `ModelPart.translateAndRotate`）。
        draw.translate([part.x / 16.0, part.y / 16.0, part.z / 16.0]);
        if part.z_rot != 0.0 {
            draw.rotate_about([0.0, 0.0, 1.0], part.z_rot.to_degrees(), [0.0; 3]);
        }
        if part.y_rot != 0.0 {
            draw.rotate_about([0.0, 1.0, 0.0], part.y_rot.to_degrees(), [0.0; 3]);
        }
        if part.x_rot != 0.0 {
            draw.rotate_about([1.0, 0.0, 0.0], part.x_rot.to_degrees(), [0.0; 3]);
        }
        // 3. 原版 `HeldItemLayer`：绕 X 转 −90°、绕 Y 转 180°。
        draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0; 3]);
        draw.rotate_about([0.0, 1.0, 0.0], 180.0, [0.0; 3]);
        // 4. 手掌偏移（Java：`side/16 + shiftX/16, 0.125 + shiftY/16, −0.625 + shiftZ/16`）。
        //    ⚠️ 副手的 X 偏移必须**镜像**，否则两只手的物品会往同一侧跑。
        let (side, shift_x) = if left { (1.0, -2.0) } else { (-1.0, 2.0) };
        draw.translate([side / 16.0 + shift_x / 16.0, 0.125, -0.625]);
        // 5. 物品本体。
        draw.item(&stack, display, None, 0);
        draw.pop();
    }
}

/// 把物理四元数变成一次绕轴旋转。
///
/// Horizon 的绘制上下文只有「绕轴转多少度」，没有四元数。
/// 单位四元数 `(x, y, z, w)` 就是绕轴 `(x, y, z)` 转 `2·atan2(‖v‖, w)`，
/// 一次 `rotate_about` 就精确等价。
fn apply_orientation(draw: &mut dyn BlockEntityDrawContext, orientation: Quat) {
    let q = orientation.normalized();
    let axis = Vec3::new(q.x, q.y, q.z);
    let length = axis.length();
    if length < 1.0e-9 {
        // 单位四元数（或它的相反数）：不用转。
        return;
    }
    let angle = 2.0 * length.atan2(q.w);
    draw.rotate_about(
        [
            (axis.x / length) as f32,
            (axis.y / length) as f32,
            (axis.z / length) as f32,
        ],
        angle.to_degrees() as f32,
        [0.0; 3],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 单位四元数不转；绕 Y 转 90° 的四元数拆出来是 90°。
    #[test]
    fn a_quaternion_becomes_one_axis_angle() {
        // 绕 +Y 转 90°：sin(45°), cos(45°)。
        let q = Quat::from_axis_angle(Vec3::UNIT_Y, std::f64::consts::FRAC_PI_2);
        let axis = Vec3::new(q.x, q.y, q.z);
        let length = axis.length();
        assert!(length > 1.0e-9);
        let angle = 2.0 * length.atan2(q.w);
        assert!((angle - std::f64::consts::FRAC_PI_2).abs() < 1.0e-9);
    }

    /// 相反数表示同一个旋转：角度会落在 (π, 2π]，但轴角等价。
    #[test]
    fn the_negated_quaternion_is_the_same_rotation() {
        let q = Quat::from_axis_angle(Vec3::UNIT_Y, std::f64::consts::FRAC_PI_2);
        let negated = Quat::new(-q.x, -q.y, -q.z, -q.w);
        let axis = Vec3::new(negated.x, negated.y, negated.z);
        let length = axis.length();
        let angle = 2.0 * length.atan2(negated.w);
        // 2π − 90° = 270°，绕同轴转 270° 等于绕反向轴转 90°。
        assert!((angle - 3.0 * std::f64::consts::FRAC_PI_2).abs() < 1.0e-9);
    }

    /// 盔甲的部件划分照搬主模组：靴子只画腿，护腿还要画躯干。
    #[test]
    fn the_armor_parts_follow_the_main_mod() {
        assert_eq!(armor_parts(ArmorSlot::Head), &[("head", &["head", "hat"][..])]);
        let feet = armor_parts(ArmorSlot::Feet);
        assert!(feet.iter().all(|(node, _)| node.starts_with("leg")));
        let legs = armor_parts(ArmorSlot::Legs);
        assert!(legs.iter().any(|(node, _)| *node == "body"));
    }
}
