//! 服务端布娃娃：权威模拟 + 快照广播。
//!
//! 对应 Java `dev.noendbymurder.physics.ServerRagdolls`，行为逐条对齐：
//!
//! * **只有玩家**死亡才生成布娃娃（生物不生成）。
//! * **尸体不会自然消失**：没有寿命上限、没有静止休眠；只有显式删除或世界卸载才回收。
//! * **重力 −15 格/s²**（`ragdoll.gravity`），不是 Minecraft 实体的 −32——
//!   质量不影响下落速度，−32 掉得太快。
//! * **单世界上限 64**，满了**拒绝生成**新的，绝不悄悄回收旧尸体。
//! * **不继承死亡瞬间的速度**：按拓扑静息姿态在死亡点直接生成（Java 版也没调
//!   `snapTo`/`release`，注释与实现不一致时以实现为准）。
//! * 每 tick 推进一步（1/20 s），并把每具布娃娃的快照广播给该世界的玩家。

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};

use mod_api::{
    Compound, EquipmentSlot, Hand, Host, ItemStack, LevelRef, PayloadBytes,
    PayloadId, PlayerRef, RemovalReason, ServerHost, Tag,
};

use crate::physics::collision::{Aabb, BlockCollider, FluidVolume};
use crate::physics::core::PhysicsWorld;
use crate::physics::math::{Quat, Vec3};
use crate::physics::ragdoll::Ragdoll;
use crate::physics::solver::SolverConfig;

use super::collision::{
    fluid_material_of, material_of, CollisionSnapshot, HorizonCollisionWorld, PlacedCollider,
    PlacedFluid,
};
use super::equipment::{Equipment, Item};
use super::net::{self, Message};
use super::player_model::ROOT;
use super::renderer;
use super::topology;

/// 物理固定步长：与 Minecraft 的 20 TPS 对齐。
pub const STEP_SECONDS: f64 = 1.0 / 20.0;

/// 单世界同时存在的布娃娃上限：达到后**拒绝生成**，绝不回收旧尸体。
pub const MAX_RAGDOLLS_PER_LEVEL: usize = 64;

/// 布娃娃重力（格/秒²，负值向下）。
///
/// Java 侧 `Tuning.ragdoll.gravity` 默认 −15，注释写明"质量不影响下落速度，
/// 之前下落太快是重力设成了 32（MC 实体重力）"。
pub const GRAVITY: f64 = -15.0;

/// 布娃娃质量倍率（Java 侧 `Tuning.ragdoll.massScale`）。
pub const MASS_SCALE: f64 = 1.0;

/// 关节的 twist 轴：绕身体的竖直轴。
const TWIST_AXIS: Vec3 = Vec3::UNIT_Y;

/// 刚体与地面的摩擦系数。
const FRICTION: f64 = 0.8;

/// 关节刚度。
const JOINT_BETA: f64 = 0.35;

/// 关节偏差速度上限。
const MAX_JOINT_BIAS: f64 = 3.0;

/// 碰撞查询盒在包围球之外再留的余量（格）。
///
/// Java 侧按**方块位置**枚举：查询盒外扩 0.5 格后的整格范围
/// （`MinecraftCollisionWorld.positionsIn`）。外扩 0.5 格之外还要再留 **1 格**：
/// 方块的碰撞盒从方块原点起算 1 格，位置在范围边缘的那一格，其盒子有一半落在
/// 范围之外——只按"盒子与查询盒重叠"去问游戏，边缘那几格就会被漏掉，
/// 窄相拿不到它们 ⇒ 接触凭空少一截 ⇒ 布娃娃站不住塌下去 ⇒ 反复蹦跳。
const COLLISION_MARGIN: f64 = 1.5;

/// 锚点实体生成失败后的退避时间（tick）。
///
/// 区块没加载时 `host.summon` 会拒绝，这时候别每 tick 都试。
const ANCHOR_RETRY_TICKS: i64 = 20;

// ⚠️ 这里**不再**有"尸体离锚点太远就换一个锚点"的阈值（2026-12-02 换架构）。
//
// **旧做法**：锚点静止在死亡点，尸体滚远超过 4 格就换一个锚点实体到尸体身边。
// 后果有两个（都是用户实机截图指出来的）：
//
// * 锚点可以滞后尸体 0~4 格 ⇒ 锚点的碰撞盒出现在**尸体不在**的地方，玩家
//   走进那块地会被"看不见的墙"顶开（用户红圈标注的那一块）。
// * 换锚那一帧旧实体没了、新实体还没到 ⇒ 整具尸体有一帧不画 ⇒ 闪烁。
//
// **新做法（贴体锚点）**：锚点**每 tick 都钉到尸体的根节点上**，同一个实体
// 从头到尾不换。于是
//
// * 锚点永远在尸体身上 ⇒ 碰撞盒就在尸体那儿；只有尸体自己出了视锥才会被
//   剔除（这才是正确的剔除行为，不会再出现"眼前的尸体凭空消失"）；
// * 永不换实体 ⇒ 没有闪烁，也没有"锚点滞后尸体"这件事。
//
// 代价：锚点会动 ⇒ 客户端得跟住它的位置。Horizon 的实体插值本来就是干这个的，
// 关键是我们的姿态时间线要和它对齐（见 `horizon::state` 的 `pump`）。

// ---------------------------------------------------------------------------
// 拖动
//
// 数值逐条照搬 Java 主模组 `ServerRagdolls` 的私有常量，一个都不改。
// ---------------------------------------------------------------------------

/// 抓住时"手"在眼前多远（格）。
///
/// 被拖的那一段被拉向**手前方**，其余肢体靠关节自然甩动。
const GRAB_HOLD_AHEAD: f64 = 1.6;

/// 服务端挑中刚体的最大距离（格，沿视线）。
const GRAB_REACH: f64 = 3.2;

/// 弹簧刚度：期望速度 = 位移 × 该系数。
const GRAB_SPRING: f64 = 9.0;

/// 拖动速度上限（格/秒）。
const GRAB_MAX_SPEED: f64 = 14.0;

/// 走太远就脱手（格）。
const GRAB_MAX_DISTANCE: f64 = 6.0;

/// 角速度保留比例：被拖的刚体每 tick 只保留这么多角速度。
const GRAB_ANGULAR_KEEP: f64 = 0.5;

/// 视线命中的最大横向偏移（格）。
const GRAB_PICK_RADIUS: f64 = 0.7;

/// 一具活着的布娃娃。
struct Active {
    /// 物理侧的布娃娃。它的名字就是布娃娃 id（快照里也带着它）。
    ragdoll: Ragdoll,
    /// 布娃娃 id。
    id: String,
    /// 细手臂（Alex）皮肤？
    slim: bool,
    /// 皮肤贴图在图集里的 sprite 名（皮肤的 URL）；拿不到就没有。
    skin: Option<String>,
    /// 死者身上的盔甲与手持物（渲染用）。
    equipment: Equipment,
    /// 锚点实体的 network id（0 = 没有锚点，客户端退回线框）。
    ///
    /// 锚点实体是这具布娃娃在**世界里的位置标记**：客户端的注册渲染器按它
    /// 找回姿态，用玩家模型把布娃娃画在它身上。
    anchor: u32,
    /// 锚点实体**当前所在**的世界坐标（服务端每 tick 把它钉到尸体根节点上）。
    ///
    /// 它**不再**是"渲染原点"了：渲染原点改成**同一采样时刻插值出来的根节点
    /// 位置**（见 `horizon::state::sample_entity`），锚点则由引擎自己插值到它
    /// 的渲染位置。两边对得上，尸体就落在物理算出来的绝对坐标上。
    ///
    /// 留着这个字段是为了：生成消息里的 `origin`、以及排查时对照锚点位置。
    anchor_pos: Vec3,
    /// 下次可以再试生成锚点的 tick（生成失败时退避，别每 tick 都试）。
    anchor_retry_at: i64,
}

/// 一个世界的布娃娃状态。
struct LevelState {
    /// 物理世界。
    world: PhysicsWorld,
    /// 与 `HorizonCollisionWorld` 共享的碰撞快照。
    snapshot: Arc<Mutex<CollisionSnapshot>>,
    /// 活着的布娃娃。
    active: Vec<Active>,
    /// 这个世界的 tick 计数（写进快照）。
    tick: i64,
    /// 已经收到过"生成"消息的玩家（按实体 id）。
    ///
    /// 皮肤 URL 只在"生成"消息里（每帧都带太费带宽），所以后进服的玩家
    /// 需要补收一次。
    informed: HashSet<u32>,
    /// 布娃娃 id → 抓取信息。
    ///
    /// **键是布娃娃 id**：一具布娃娃同一时刻只被一只手拖（Java 侧同一个口径）。
    grabs: HashMap<String, Grab>,
    /// 布娃娃的交互策略：允许还是禁止拖动。
    ///
    /// **默认允许**（用户要求）：进世界就能拖，不用先敲一条命令放开。
    /// 想要"只允许调试时拖"的话，用 `/galaxyproline ragdoll policy deny` 关掉；
    /// 改了就一直有效，直到再改一次。
    policy_allow: bool,
}

/// 一次抓取：谁在拖、拖的是哪一段。
struct Grab {
    /// 拖动者的 uuid。
    player: u128,
    /// 被拖的那个刚体的名字（= 节点名 = 刚体 id）。
    body: String,
}

/// 一条排队的拖动请求。
struct GrabRequest {
    /// 发起请求的玩家（uuid）。
    player: u128,
    /// 要做什么（`super::grab::KIND_GRAB` / `KIND_RELEASE`）。
    kind: u8,
}

/// 排队的拖动请求（跨线程）。
///
/// ⚠️ **为什么需要这个队列**：Horizon 服务端在不同线程上跑命令与世界 tick，而
/// 布娃娃的物理状态只存在世界 tick 那条线程的 `thread_local` 里（[`LEVELS`]）。
/// 请求要是从别的线程进来，就没法当场挑刚体 ⇒ 排队，交给那个世界的 tick 处理。
static GRAB_REQUESTS: Mutex<Vec<GrabRequest>> = Mutex::new(Vec::new());

thread_local! {
    /// 每个世界一份状态。
    ///
    /// 物理内核不是 `Send`（`PhysicsWorld` 持有 `Box<dyn CollisionWorld>`），
    /// 所以放在线程局部：服务端在一条线程上推进这些世界。
    static LEVELS: RefCell<HashMap<LevelRef, LevelState>> = RefCell::new(HashMap::new());
}

/// 布娃娃 id 的全局自增计数（Java 版也是跨世界共用一个）。
///
/// ⚠️ **必须是全局原子计数，不能用 `thread_local!`**（2026-11-24 实测事故）：
/// Horizon 服务端在不同线程上跑命令与死亡事件，`thread_local!` 的计数器在每条
/// 线程上都从 0 开始 ⇒ 不同线程生成的布娃娃拿到**同一个 id**（都叫
/// `ragdoll-1`）。客户端按 id 找回姿态表，同名布娃娃会互相覆盖 ⇒ 画面在两具
/// 尸体之间来回跳、闪烁，甚至整具不画。
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

/// 锚点实体 id 的全局登记簿。
///
/// 锚点是"只用来渲染"的**隐藏实体**：它的碰撞箱必须清零，否则玩家靠近尸体
/// 会被这个村民大小的盒子推开（用户实测：靠近尸体有概率被推开）。
///
/// SDK 唯一能改实体盒子的是 `entity_size` 钩子，而那个钩子只给 `EntityRef`
/// ——读不到 NBT、读不到名字、也读不到实体类型 ⇒ 只能靠 **id** 认出
/// "这是我们的锚点"。
///
/// 实体 id 在整个服务端世界内唯一，实体还在时也不会复用 ⇒ 一个全局集合就够。
static ANCHOR_IDS: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// 登记一个锚点实体 id。
fn note_anchor_id(id: u32) {
    if id == 0 {
        return;
    }
    if let Ok(mut set) = ANCHOR_IDS.lock() {
        set.insert(id);
    }
}

/// 注销一个锚点实体 id（实体没了）。
fn forget_anchor_id(id: u32) {
    if id == 0 {
        return;
    }
    if let Ok(mut set) = ANCHOR_IDS.lock() {
        set.remove(&id);
    }
}

/// 这个实体是我们的锚点吗？
///
/// 给 `entity_size` 钩子用：锚点的碰撞箱要清零。
pub fn is_anchor(entity: u32) -> bool {
    ANCHOR_IDS
        .lock()
        .map(|set| set.contains(&entity))
        .unwrap_or(false)
}

/// 玩家死亡时生成布娃娃。
///
/// 只对玩家生效：`event.kind` 是实体类型，`minecraft:player` 才是玩家。
pub fn living_death(host: &mut dyn ServerHost, event: &mod_api::LivingDeathEvent<'_>) {
    if event.kind != "minecraft:player" {
        return;
    }
    let Some(entity) = host.entity(event.entity) else {
        return;
    };
    let Some(position) = entity.position(host) else {
        return;
    };
    let Some(level) = entity.level(host) else {
        return;
    };
    let Some(rotation) = entity.rotation(host) else {
        return;
    };
    // 玩家的档案 → 皮肤（贴图 URL + 手臂粗细）。
    //
    // 皮肤 URL 要发给客户端：它是皮肤在 Horizon 共享图集里的 sprite 名，
    // 而客户端拿不到别人的档案（`EntityRef::uuid` 是服务端专用的）。
    let skin = skin_of(host, event.entity);
    let slim = skin.slim;
    let skin_location = skin.location;

    // 死者身上的盔甲与手持物：死亡这一刻读下来（下一刻游戏就把它们收走了）。
    let equipment = equipment_of(host, event.entity);

    spawn(
        host,
        level,
        Vec3::new(position[0], position[1], position[2]),
        rotation[0],
        slim,
        skin_location,
        equipment,
    );
}

/// 读一个生物身上的装备（盔甲与两只手）。
///
/// 只取渲染需要的东西：物品 id 与数量。
pub fn equipment_of(host: &mut dyn ServerHost, entity: u32) -> Equipment {
    let mut out = Equipment::empty();
    let Some(entity_ref) = host.entity(entity) else {
        return out;
    };
    let Some(living) = host.living(entity_ref) else {
        return out;
    };
    for (slot, target) in [
        (EquipmentSlot::Head, &mut out.head),
        (EquipmentSlot::Chest, &mut out.chest),
        (EquipmentSlot::Legs, &mut out.legs),
        (EquipmentSlot::Feet, &mut out.feet),
    ] {
        if let Some(stack) = living.equipment(host, slot) {
            *target = Some(item_of(host, &stack));
        }
    }
    if let Some(stack) = living.hand_item(host, Hand::Main) {
        out.hand = Some(item_of(host, &stack));
    }
    if let Some(stack) = living.hand_item(host, Hand::Off) {
        out.off_hand = Some(item_of(host, &stack));
    }
    out
}

/// 一件物品 → 渲染要用的（id 与数量）。
fn item_of(host: &mut dyn ServerHost, stack: &ItemStack) -> Item {
    Item::new(stack.item().id(host).to_owned(), stack.count())
}

/// 生成一具布娃娃，并把它广播出去。
fn spawn(
    host: &mut dyn ServerHost,
    level: LevelRef,
    position: Vec3,
    yaw: f32,
    slim: bool,
    skin: Option<String>,
    equipment: Equipment,
) -> Option<String> {
    let Some(definition) = topology::player(slim) else {
        return None;
    };
    // 全局原子计数 ⇒ id 在所有线程、所有世界里都不重复（见 [`NEXT_ID`]）。
    let id = format!("ragdoll-{}", NEXT_ID.fetch_add(1, Ordering::Relaxed) + 1);

    // Minecraft yaw：0 朝南（+Z），模型默认也朝 +Z ⇒ 绕 Y 取负才对得上。
    let orientation = Quat::from_axis_angle(Vec3::UNIT_Y, -(yaw as f64).to_radians());

    let mut ragdoll = match Ragdoll::create_with_mass_scale(
        &id,
        &definition,
        position,
        orientation,
        TWIST_AXIS,
        FRICTION,
        JOINT_BETA,
        MAX_JOINT_BIAS,
        MASS_SCALE,
    ) {
        Ok(ragdoll) => ragdoll,
        Err(_) => return None,
    };

    let spawned = LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        let state = levels.entry(level).or_insert_with(new_level_state);
        // 尸体不自动消失 ⇒ 满了只能拒绝新尸体（而不是悄悄删旧的）。
        if state.active.len() >= MAX_RAGDOLLS_PER_LEVEL {
            return false;
        }
        if ragdoll.add_to(&mut state.world).is_err() {
            return false;
        }
        // 不调 release：布娃娃按拓扑静息姿态生成，不继承死亡瞬间的速度。
        let snapshot = ragdoll.snapshot(&state.world, state.tick);
        // 锚点实体生成在根节点上，之后**每 tick 跟着根节点跑**（见 [`follow_anchor`]）：
        // 它是这具尸体在**世界里的位置标记**，必须永远贴着尸体。
        let root = ragdoll
            .body(&state.world, ROOT)
            .map(|body| body.position())
            .unwrap_or(position);
        let anchor = summon_anchor(host, level, root);
        state.active.push(Active {
            ragdoll,
            id: id.clone(),
            slim,
            skin: skin.clone(),
            equipment: equipment.clone(),
            anchor,
            anchor_pos: root,
            anchor_retry_at: 0,
        });
        broadcast(
            host,
            level,
            &Message::Spawn {
                id: id.clone(),
                anchor,
                origin: [root.x, root.y, root.z],
                slim,
                skin,
                equipment,
            },
        );
        broadcast(
            host,
            level,
            &Message::Snapshot {
                anchor,
                slim,
                snapshot,
            },
        );
        true
    });
    if spawned { Some(id) } else { None }
}

/// 生成锚点实体：布娃娃在**世界里的位置标记**。
///
/// 客户端给这个实体类型注册了渲染器，渲染器按实体的 network id 找回这具布娃娃
/// 的姿态与皮肤，用玩家模型把它画出来。没有锚点（实体类型没装上等）时返回 0，
/// 客户端会退回线框渲染。
///
/// ⚠️ 锚点**每 tick 都跟着尸体的根节点跑**（见 [`follow_anchor`]）：它是这具尸体
/// 在世界里的位置标记，**必须永远贴着尸体**——尸体滚走了，锚点就得跟着走，
/// 否则锚点的碰撞盒会留在尸体不在的地方（用户实机截图里的那个红圈）。
fn summon_anchor(host: &mut dyn ServerHost, level: LevelRef, position: Vec3) -> u32 {
    // `LevelRef::dimension_id` 给出维度的名字（`minecraft:overworld`），
    // `host.summon` 要的就是它。
    let dimension = level.dimension_id();
    let entity = host.summon(
        &dimension,
        renderer::ENTITY_TYPE,
        [position.x, position.y, position.z],
        anchor_nbt(),
    )
    .unwrap_or(0);
    if entity == 0 {
        return 0;
    }
    // ⚠️ **锚点必须绝对静止**：它是渲染原点。
    //
    // 渲染是「锚点（客户端看到的位置）+ (刚体世界坐标 − origin)」。客户端看到
    // 的锚点位置必须**恰好等于** origin，尸体才会落在物理算出来的绝对位置上。
    //
    // ⚠️⚠️ 模板**不能**用投射物（`minecraft:snowball`）。
    //
    // 实测（2026-11-30，主实例 `horizon`，版本 `native-f00125f-16931f5aab6a`）：
    // **客户端会对投射物类型自己做一套本地物理**——不管服务端把它钉在哪里，
    // 客户端都让它自己往下掉、落到地面上。同一时刻的三个读数：
    //
    // ```text
    // 服务端 entity.position()  = (8, -57.038, 20)   ← 被钉住的原点
    // 服务端 simulation          = (8, -57.038, 20)
    // 客户端 status.projectiles  = (8, -60.001, 20)   ← 地面！差了 2.96 格
    // ```
    //
    // x/z 精确一致、只有 y 掉到地面 ⇒ 客户端在本地重演了自由落体。于是：
    //
    // * 尸体刚生成时：origin 在半空、客户端锚点在地面 ⇒ 整具被画到地下十几格，
    //   **完全看不见**；
    // * 尸体落地、锚点被换到尸体身边时：origin 跟着落到地面，偏差缩到几十分
    //   格，尸体才慢慢「冒出来」；
    // * 换锚点那一帧客户端锚点被重置到新的生成点 ⇒ 画面**突然向上跳**一个
    //   身位，接着又继续往下掉 —— 这正是「布娃娃突然向上一点、然后下落」。
    //
    // 生物（living）模板**没有**这个问题：客户端对生物是服务端权威的，客户端
    // 的锚点位置就是服务端的锚点位置。所以模板用 `minecraft:villager`。
    //
    // 生物模板自带行为（NBT 里全关掉，见 [`anchor_nbt`]），再加两重保险：
    // **每 tick 钉到尸体根节点上**（见 [`follow_anchor`]）与
    // `NoGravity` / `NoPhysics`（实体自己也不会掉、不会被推）。
    //
    // ⚠️ 这里**故意不冻结 tick**（`Entity.setTicksFrozen`）：
    //
    // * 锚点必须**每 tick 都被挪一次**（贴体），冻结的实体在引擎里不参与常规的
    //   追踪更新，客户端就可能跟不住它的位置 ⇒ 尸体整体画偏。
    // * `entity_size` 钩子文档写明它在"实体 tick 前后"被问——实体不 tick，
    //   这个钩子就不会触发，锚点的碰撞箱就清不掉。
    //
    // "尸体永不消失"靠 `PersistenceRequired`（自然消失免疫）+ 每 tick 重建
    // （锚点真没了就在尸体旁边再生成一个，见 [`level_tick_pre`]）保证，
    // 不靠冻结 tick。
    //
    // 另外：投射物模板下 `NoGravity`（生成 NBT）、`set_no_gravity`、
    // `set_no_physics` 对这个 content 实体类型都不生效（SDK 写明「没有可写
    // 标志的实体类型会拒绝写入」）；生物模板则是原版类型，这些标志都写得进去。
    if let Some(ref anchor) = host.entity(entity) {
        anchor.set_no_gravity(&mut *host, true);
        anchor.set_no_physics(&mut *host, true);
    }
    // 碰撞箱：把 `minecraft:scale` 压到最小（见 [`ANCHOR_SCALE`]）。
    //
    // ⚠️ `entity_size` 钩子只在**服务端**对自己的 mob 生效（SDK 文档："a
    // client's copies of other entities … keep vanilla's size"），所以客户端本地
    // 预测里锚点仍带着一个 0.6 × 1.95 的村民盒子 ⇒ 玩家对着尸体右键就会命中
    // 它 ⇒ 原版一直摆手（用户实测）。`minecraft:scale` 是**可同步**属性，服务端
    // 设了客户端也会收到 ⇒ 客户端的盒子跟着缩到 0.0625 倍（≈ 3.7 cm × 12 cm），
    // 实际上就是"0"。
    {
        let anchor = host.entity(entity);
        let living = anchor.and_then(|anchor| host.living(anchor));
        if let Some(living) = living {
            living.set_attribute_base(&mut *host, ANCHOR_SCALE_ATTRIBUTE, ANCHOR_SCALE);
        }
    }
    // 登记 id：`entity_size` 钩子据此把锚点的碰撞箱清零（见 [`is_anchor`]）。
    note_anchor_id(entity);
    entity
}

/// 缩放锚点碰撞箱用的属性名。
///
/// `minecraft:scale` 是引擎注册表里唯一能改实体盒子尺寸的属性（没有
/// `generic.width` / `generic.height`），而且它**可同步**：服务端设了，
/// 客户端的实体副本也会跟着缩。
const ANCHOR_SCALE_ATTRIBUTE: &str = "minecraft:scale";

/// 锚点碰撞箱缩到多少。
///
/// 属性下限是 0.0625，就取下限：村民盒子 0.6 × 1.95 ⇒ 缩完是 0.0375 × 0.122，
/// 实际上就是"0"。
const ANCHOR_SCALE: f64 = 0.0625;

/// 锚点实体的 NBT。
///
/// 锚点是 content 实体类型 `galaxy_physics:ragdoll`，模板是 `minecraft:villager`
/// （**必须是 living 模板**，原因见 [`summon_anchor`]）。客户端的渲染器按它的 id
/// 找回这具布娃娃的姿态，并把它当作坐标系原点。
///
/// 村民模板自带一整套生物行为，全部关掉：它只要**站在原地不动**就行——
///
/// * `NoAI`：不游荡、不开门、不害怕。
/// * `NoGravity` / `NoPhysics`：不掉下去、不被推。
/// * `Invulnerable`：打不动（免得被玩家误伤后消失）。
/// * `Silent`：没有声音（免得世界里凭空多一个村民的咕噜声）。
/// * `PersistenceRequired`：不会因为离玩家远而被自然消失。
/// * `CanPickUpLoot`：不捡东西。
///
/// 真正让它待在尸体旁边的是**每 tick 钉到根节点上**（见 [`follow_anchor`]）；
/// 这些 NBT 是多一层保险（不让它自己乱动、不被误伤、不被自然消失）。
fn anchor_nbt() -> Compound {
    let mut nbt = Compound::new();
    nbt.insert("NoAI".into(), Tag::Byte(1));
    nbt.insert("NoGravity".into(), Tag::Byte(1));
    nbt.insert("NoPhysics".into(), Tag::Byte(1));
    nbt.insert("Invulnerable".into(), Tag::Byte(1));
    nbt.insert("Silent".into(), Tag::Byte(1));
    nbt.insert("PersistenceRequired".into(), Tag::Byte(1));
    nbt.insert("CanPickUpLoot".into(), Tag::Byte(0));
    nbt
}

/// 实体进入世界：把**随存档回来的锚点**拒掉。
///
/// 布娃娃的物理状态只存在服务端内存里——和 Fabric 主模组一样（`ServerRagdolls`
/// 用静态表存状态，`unload()` 直接丢），关服或世界卸载就没了。但锚点实体是
/// 普通实体，会被写进区块存档：重启之后存档里的锚点回到世界里，而对应的
/// 布娃娃早就不在了，留下一堆看不见也用不上的实体。
///
/// 判据是 `loaded_from_disk`：
///
/// * `false` = 刚生成的（`host.summon` 走的就是这条）⇒ 自己的锚点，放行；
/// * `true` = 随区块存档回来的 ⇒ 拒掉。
///
/// 同一局里区块卸载又加载回来的锚点也会被拒掉，这没关系：锚点只是**位置标记**，
/// 布娃娃本身在服务端的物理状态里，不在实体上；服务端的锚点自愈下一 tick 就
/// 会重建一个（见 [`level_tick_pre`]），客户端也会在下一包快照里跟上新 id。
///
/// ⚠️ 这个判断**不能读服务端状态**：实体的加入钩子是在 `host.summon` 里**当场**
/// 触发的，而 `host.summon` 正是拿着 `LEVELS` 的可变借用调用的——在这里再借
/// 一次会 panic（`RefCell already mutably borrowed`）。
pub fn entity_join_level(event: &mut mod_api::EntityJoinLevelEvent<'_>) {
    if is_orphan_anchor(event.kind, event.loaded_from_disk) {
        event.cancelled = true;
    }
}

/// 这个实体是不是「随存档回来的」孤儿锚点？
///
/// 只看两样东西：实体类型是不是我们的锚点类型、它是不是随存档回来的。
fn is_orphan_anchor(kind: &str, loaded_from_disk: bool) -> bool {
    kind == renderer::ENTITY_TYPE && loaded_from_disk
}

/// 新建一个世界的物理状态。
fn new_level_state() -> LevelState {
    let snapshot = Arc::new(Mutex::new(CollisionSnapshot::default()));
    let world = PhysicsWorld::new(
        Vec3::new(0.0, GRAVITY, 0.0),
        Box::new(HorizonCollisionWorld::new(Arc::clone(&snapshot))),
        SolverConfig::defaults(),
    );
    LevelState {
        world,
        snapshot,
        active: Vec::new(),
        tick: 0,
        informed: HashSet::new(),
        grabs: HashMap::new(),
        // 默认允许拖动（用户要求）：不用先敲命令放开。
        policy_allow: true,
    }
}

/// 一个世界的 tick：刷新碰撞、推进物理、驱动锚点实体、广播快照。
pub fn level_tick_pre(host: &mut dyn ServerHost, level: LevelRef) {
    LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        let Some(state) = levels.get_mut(&level) else {
            return;
        };
        if state.active.is_empty() {
            state.tick += 1;
            return;
        }
        refresh_collision(host, level, state);
        // 重力每 tick 从常量刷新（Java 侧每 tick 从调参表读）。
        state
            .world
            .set_gravity(Vec3::new(0.0, GRAVITY, 0.0));
        // 拖动：**先**把被抓住的刚体拉向手前方，**再**推进一步物理。
        //
        // ⚠️ 顺序照搬 Java `ServerRagdolls.tick`：`applyGrabs(state)` 在
        // `state.world.step(STEP_SECONDS)` **之前**。先给速度、再积分，被拖的
        // 那一段才会朝手走；反过来就慢半拍。
        drain_requests(host, level, state);
        apply_grabs(host, level, state);
        let _ = state.world.step(STEP_SECONDS);
        state.tick += 1;

        let tick = state.tick;

        // 锚点实体：**每 tick 钉到尸体的根节点上**（贴体锚点）。
        //
        // 为什么必须贴体：
        //
        // * 尸体是**画在锚点身上的**（不是它自己就是实体），Horizon 对视锥外的
        //   实体**根本不调用渲染器**（SDK `render_living_pre` 文档原话："one
        //   the frame culls is not asked"）⇒ 锚点一旦离开尸体，整具尸体**一帧都
        //   不画** ⇒ 玩家眼前的尸体凭空消失。
        // * 锚点是个**有碰撞盒的实体**（living 模板）⇒ 锚点不在尸体身上时，
        //   那里会留着一个看不见的"墙"（用户实机截图里的红圈）。
        //
        // 贴体之后这两件事同时消失：锚点与尸体的距离恒为 0。
        for active in &mut state.active {
            let Some(root) = active
                .ragdoll
                .body(&state.world, ROOT)
                .map(|body| body.position())
            else {
                continue;
            };
            if active.anchor == 0 || host.entity(active.anchor).is_none() {
                // 先把 id 清零：客户端会退回线框渲染，不会画在半空中。
                //
                // 实体已经没了（被 `/kill` 掉、或区块卸载）⇒ 把它从登记簿里去掉。
                forget_anchor_id(active.anchor);
                active.anchor = 0;
                if state.tick < active.anchor_retry_at {
                    continue;
                }
                active.anchor = summon_anchor(host, level, root);
                active.anchor_pos = root;
                active.anchor_retry_at = if active.anchor == 0 {
                    state.tick + ANCHOR_RETRY_TICKS
                } else {
                    0
                };
                if active.anchor != 0 {
                    // 锚点换了：客户端要知道新的锚点 id 与新的渲染原点。
                    send_spawn(host, level, active);
                }
                continue;
            }
            // 把锚点钉到尸体的根节点上（**每 tick 一次**，无条件）。
            follow_anchor(host, active, root);
        }

        // 后进服的玩家补收一次"生成"消息（皮肤 URL 只在里头，每帧都带太费带宽）。
        inform_new_players(host, level, state);

        let mut updates: Vec<Message> = Vec::with_capacity(state.active.len());
        for active in &state.active {
            updates.push(Message::Snapshot {
                anchor: active.anchor,
                slim: active.slim,
                snapshot: active.ragdoll.snapshot(&state.world, tick),
            });
        }
        for message in &updates {
            broadcast(host, level, message);
        }
    });
}

/// 把锚点**每 tick 钉到**尸体的根节点上（贴体锚点）。
///
/// 这是新架构的核心动作（2026-12-02）：锚点不再"停在死亡点、超出 4 格就换
/// 一个"，而是**一直贴着尸体**。
///
/// * **碰撞盒跟着尸体走**：锚点那个看不见的盒子永远在尸体身上，不会留在
///   尸体已经滚走的地方（用户实机截图里红圈标注的那一块）。
/// * **剔除跟着尸体走**：尸体在不在画面里，取决于尸体自己在不在画面里，
///   而不是取决于一个滞后的锚点 ⇒ 不会再出现"眼前的尸体凭空消失"。
///
/// 两个动作一起做：
///
/// 1. `teleport_to` 把位置挪到根节点；
/// 2. `set_velocity(0)` 把速度清零——**`teleport_to` 不重置速度**
///    （2026-11-26 实测），速度会继续累积，实体自己 tick 时照样加速下坠。
///
/// ⚠️ 锚点**不能冻结 tick**（见 [`summon_anchor`]）：冻结的实体在引擎里不
/// 参与常规的追踪更新，客户端跟不住它的位置 ⇒ 尸体整体画偏。
fn follow_anchor(host: &mut dyn ServerHost, active: &mut Active, root: Vec3) {
    if active.anchor == 0 {
        return;
    }
    let Some(entity) = host.entity(active.anchor) else {
        return;
    };
    let _ = entity.teleport_to(&mut *host, [root.x, root.y, root.z], None);
    let _ = entity.set_velocity(&mut *host, [0.0, 0.0, 0.0]);
    active.anchor_pos = root;
}

/// 一具布娃娃的"生成"消息。
fn spawn_message(active: &Active) -> Message {
    Message::Spawn {
        id: active.id.clone(),
        anchor: active.anchor,
        origin: [
            active.anchor_pos.x,
            active.anchor_pos.y,
            active.anchor_pos.z,
        ],
        slim: active.slim,
        skin: active.skin.clone(),
        equipment: active.equipment.clone(),
    }
}

/// 把"生成"消息发给这个世界里的每个玩家。
///
/// 锚点 id 与**渲染原点**都在里头：客户端拿锚点当坐标系原点，各段按绝对
/// 世界坐标相对它摆。
fn send_spawn(host: &mut dyn ServerHost, level: LevelRef, active: &Active) {
    broadcast(host, level, &spawn_message(active));
}

/// 后进服的玩家补收一次"生成"消息。
fn inform_new_players(host: &mut dyn ServerHost, level: LevelRef, state: &mut LevelState) {
    let players = level.online_players(host).unwrap_or_default();
    for player in players {
        let id = player.entity().id();
        // 已经补收过就跳过。
        if !state.informed.insert(id) {
            continue;
        }
        for active in &state.active {
            send_to(host, player, &spawn_message(active));
        }
    }
}

/// 世界卸载：这一世界的布娃娃全部消失。
pub fn level_unload(level: LevelRef) {
    LEVELS.with(|levels| {
        levels.borrow_mut().remove(&level);
    });
}

/// 关服：全部清空。
pub fn clear() {
    LEVELS.with(|levels| {
        levels.borrow_mut().clear();
    });
}

/// 把这一 tick 用到的方块盒与流体抓一次，放进共享快照。
///
/// 每 tick 抓一次而不是每个子步抓：物理内核的碰撞接口是 `&self`，没法在推进
/// 过程中改世界。查询盒按"刚体位置 ±（包围半径 + 余量 + 速度×dt）"取，一次覆盖
/// 所有可能的接触。
fn refresh_collision(host: &dyn Host, level: LevelRef, state: &mut LevelState) {
    let mut colliders: Vec<PlacedCollider> = Vec::new();
    let mut fluids: Vec<PlacedFluid> = Vec::new();
    let mut seen: HashMap<[u64; 6], ()> = HashMap::new();

    for active in &state.active {
        let Some(bounds) = query_bounds(active, &state.world) else {
            continue;
        };
        let box_array = [
            bounds.min.x,
            bounds.min.y,
            bounds.min.z,
            bounds.max.x,
            bounds.max.y,
            bounds.max.z,
        ];
        if let Some(boxes) = level.collision_boxes(host, box_array) {
            for corners in boxes {
                let key = [
                    corners[0].to_bits(),
                    corners[1].to_bits(),
                    corners[2].to_bits(),
                    corners[3].to_bits(),
                    corners[4].to_bits(),
                    corners[5].to_bits(),
                ];
                if seen.insert(key, ()).is_some() {
                    continue;
                }
                let min = Vec3::new(corners[0], corners[1], corners[2]);
                let max = Vec3::new(corners[3], corners[4], corners[5]);
                let material = material_at(host, level, &min, &max);
                colliders.push(PlacedCollider {
                    position: block_position(&min, &max),
                    collider: BlockCollider::with_material(Aabb::new(min, max), material),
                });
            }
        }
        collect_fluids(host, level, &bounds, &mut fluids);
    }

    if let Ok(mut snapshot) = state.snapshot.lock() {
        snapshot.colliders = colliders;
        snapshot.fluids = fluids;
    }
}

/// 一个碰撞盒所在方块的位置（整格）。
///
/// 方块的碰撞盒通常是整个方块（`min` 就是方块原点），所以取中心点向下取整即可。
fn block_position(min: &Vec3, max: &Vec3) -> [i32; 3] {
    let center = min.add(*max).scale(0.5);
    [
        center.x.floor() as i32,
        center.y.floor() as i32,
        center.z.floor() as i32,
    ]
}

/// 一具布娃娃的查询盒：所有刚体位置 ±（包围半径 + 余量 + 速度×dt）。
fn query_bounds(active: &Active, world: &PhysicsWorld) -> Option<Aabb> {
    let mut min = Vec3::new(f64::MAX, f64::MAX, f64::MAX);
    let mut max = Vec3::new(f64::MIN, f64::MIN, f64::MIN);
    let mut any = false;
    for body in active.ragdoll.bodies(world) {
        any = true;
        let pad = body.shape().bounding_radius()
            + COLLISION_MARGIN
            + body.linear_velocity().length() * STEP_SECONDS;
        let position = body.position();
        min = min.min(position.sub(Vec3::new(pad, pad, pad)));
        max = max.max(position.add(Vec3::new(pad, pad, pad)));
    }
    if !any {
        return None;
    }
    Aabb::try_new(min, max).ok()
}

/// 一个方块盒的表面材质：看它中心那一格的方块状态。
fn material_at(host: &dyn Host, level: LevelRef, min: &Vec3, max: &Vec3) -> crate::physics::collision::SurfaceMaterial {
    let center = min.add(*max).scale(0.5);
    let pos = [
        center.x.floor() as i32,
        center.y.floor() as i32,
        center.z.floor() as i32,
    ];
    level
        .block_state(host, pos)
        .and_then(|state| host.block_state_string(state))
        .map(|name| material_of(&name))
        .unwrap_or(crate::physics::collision::SurfaceMaterial::DEFAULT)
}

/// 抓这个区域的流体：每个流体方块按自己的液面高度给一个体积。
///
/// 枚举范围照搬 Java `MinecraftCollisionWorld.positionsIn` 的口径：查询盒外扩
/// 0.5 格后的整格范围。
fn collect_fluids(host: &dyn Host, level: LevelRef, bounds: &Aabb, out: &mut Vec<PlacedFluid>) {
    let from = [
        (bounds.min.x - 0.5).floor() as i32,
        (bounds.min.y - 0.5).floor() as i32,
        (bounds.min.z - 0.5).floor() as i32,
    ];
    let to = [
        (bounds.max.x + 0.5).floor() as i32,
        (bounds.max.y + 0.5).floor() as i32,
        (bounds.max.z + 0.5).floor() as i32,
    ];
    // 一具布娃娃最多也就两格见方，这个循环不会大。
    for x in from[0]..=to[0] {
        for y in from[1]..=to[1] {
            for z in from[2]..=to[2] {
                let Some(state) = level.fluid_state(host, [x, y, z]) else {
                    continue;
                };
                if state.is_empty() {
                    continue;
                }
                let height = level.fluid_height(host, [x, y, z]).unwrap_or(1.0) as f64;
                let height = height.clamp(0.05, 1.0);
                let material = fluid_material_of(&state.fluid.id(host));
                out.push(PlacedFluid {
                    position: [x, y, z],
                    volume: FluidVolume::new(
                        Aabb::new(
                            Vec3::new(x as f64, y as f64, z as f64),
                            Vec3::new(x as f64 + 1.0, y as f64 + height, z as f64 + 1.0),
                        ),
                        material,
                    ),
                });
            }
        }
    }
}

/// 把一条消息发给这个世界里的每个玩家。
fn broadcast(host: &mut dyn ServerHost, level: LevelRef, message: &Message) {
    let players = level.online_players(host).unwrap_or_default();
    if players.is_empty() {
        return;
    }
    for player in players {
        send_to(host, player, message);
    }
}

/// 把一条消息发给一个玩家。
fn send_to(host: &mut dyn ServerHost, player: PlayerRef, message: &Message) {
    let bytes = net::encode(message);
    let id = PayloadId(net::CHANNEL.to_owned());
    let _ = player.send_payload(&mut *host, &id, PayloadBytes(bytes));
}

// ---------------------------------------------------------------------------
// 拖动
//
// 对应 Java 主模组 `ServerRagdolls` 的 `tryGrab` / `release` / `pick` /
// `applyGrabs`。数值、常量、运算顺序全部照搬。
// ---------------------------------------------------------------------------

/// 排队一条"抓住"请求。
pub fn request_grab(player: u128) {
    push_request(player, super::grab::KIND_GRAB);
}

/// 排队一条"松开"请求。
pub fn request_release(player: u128) {
    push_request(player, super::grab::KIND_RELEASE);
}

/// 往请求队列里塞一条。
fn push_request(player: u128, kind: u8) {
    let mut requests = match GRAB_REQUESTS.lock() {
        Ok(requests) => requests,
        Err(poisoned) => poisoned.into_inner(),
    };
    requests.push(GrabRequest { player, kind });
}

/// 一次"抓住"的结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GrabOutcome {
    /// 抓住了这具布娃娃。
    Grabbed(String),
    /// 没抓住：策略禁止、主手不是空的、或者够不着。
    Refused,
    /// 请求排队了（请求来自别的线程），下一个 tick 生效。
    Deferred,
}

/// 一次"放下"的结果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReleaseOutcome {
    /// 放下了这么多具。
    Released(usize),
    /// 请求排队了（请求来自别的线程），下一个 tick 生效。
    Deferred,
}

/// 尝试让一个玩家抓住面前的布娃娃。
///
/// 对应 Java `ServerRagdolls.tryGrab`。
///
/// ⚠️ **跨线程**：物理状态只在世界 tick 那条线程上。这条函数在别的线程上被
/// 调用时看不到物理世界 ⇒ 把请求排队，交给那个世界的 tick 处理
/// （返回 [`GrabOutcome::Deferred`]）。
pub fn try_grab(host: &mut dyn ServerHost, player: PlayerRef) -> GrabOutcome {
    let Some(level) = player.entity().level(host) else {
        // 连自己都不在世界里了：没得可抓。
        return GrabOutcome::Refused;
    };
    let outcome = LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        match levels.get_mut(&level) {
            Some(state) => Some(grab_in_level(host, state, player)),
            None => None,
        }
    });
    match outcome {
        // 这条线程看得见物理世界：当场给答案。
        Some(Some(id)) => GrabOutcome::Grabbed(id),
        Some(None) => GrabOutcome::Refused,
        // 看不见 ⇒ 排队，等这个世界的 tick 处理。
        None => {
            request_grab(player.uuid());
            GrabOutcome::Deferred
        }
    }
}

/// 松开一个玩家手里的一切布娃娃。
///
/// 对应 Java `ServerRagdolls.release`。
pub fn release(host: &mut dyn ServerHost, player: PlayerRef) -> ReleaseOutcome {
    let Some(level) = player.entity().level(host) else {
        return ReleaseOutcome::Released(0);
    };
    let outcome = LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        match levels.get_mut(&level) {
            Some(state) => Some(release_in_level(state, player.uuid())),
            None => None,
        }
    });
    match outcome {
        Some(count) => ReleaseOutcome::Released(count),
        None => {
            request_release(player.uuid());
            ReleaseOutcome::Deferred
        }
    }
}

/// 在一个世界里执行"抓住"（Java `tryGrab` 的后半截）。
fn grab_in_level(
    host: &mut dyn ServerHost,
    state: &mut LevelState,
    player: PlayerRef,
) -> Option<String> {
    if state.active.is_empty() {
        return None;
    }
    // 交互策略：默认**允许**（用户要求），`/galaxyproline ragdoll policy deny` 可关。
    if !state.policy_allow {
        return None;
    }
    // 只做徒手：主手拿着东西就不抓。
    //
    // ⚠️ Java 侧是"空手走 `canDragByHand`、拿着东西走 `canDragWithItem`"，这里
    // 不实现后者 ⇒ 更严（拿着东西一律不抓）。
    if !hand_is_empty(host, player) {
        return None;
    }
    let eye = player.entity().eye_position(host)?;
    let look = player.entity().view_vector(host)?;
    let (ragdoll_id, body) = pick(state, eye, look)?;
    state.grabs.insert(
        ragdoll_id.clone(),
        Grab {
            player: player.uuid(),
            body,
        },
    );
    // 抓住时立刻清一次冲量缓存，避免"抓的瞬间被上一帧的支撑接触弹一下"。
    state.world.reset_impulse_cache();
    Some(ragdoll_id)
}

/// 在一个世界里松开某个玩家抓着的布娃娃。
fn release_in_level(state: &mut LevelState, player: u128) -> usize {
    let before = state.grabs.len();
    state.grabs.retain(|_, grab| grab.player != player);
    before - state.grabs.len()
}

/// 射线挑选：眼睛沿视线，取垂直距离最近、且在够得到的范围内的刚体。
///
/// 对应 Java `ServerRagdolls.pick`。
fn pick(state: &LevelState, eye: [f64; 3], look: [f64; 3]) -> Option<(String, String)> {
    let length = (look[0] * look[0] + look[1] * look[1] + look[2] * look[2]).sqrt();
    if length < 1.0e-6 {
        return None;
    }
    let dir = Vec3::new(look[0] / length, look[1] / length, look[2] / length);
    let eye = Vec3::new(eye[0], eye[1], eye[2]);

    let mut best: Option<(String, String)> = None;
    let mut best_t = f64::MAX;
    for active in &state.active {
        for body in active.ragdoll.bodies(&state.world) {
            let offset = body.position().sub(eye);
            let t = offset.dot(dir);
            if t < 0.0 || t > GRAB_REACH {
                continue;
            }
            let perpendicular = offset.sub(dir.scale(t)).length();
            if perpendicular > GRAB_PICK_RADIUS {
                continue;
            }
            if t < best_t {
                best_t = t;
                best = Some((active.id.clone(), body.id().to_owned()));
            }
        }
    }
    best
}

/// 主手是不是空着。
fn hand_is_empty(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    match living.hand_item(host, Hand::Main) {
        None => true,
        Some(stack) => stack.count() == 0,
    }
}

/// 把被抓住的刚体拉向手前方（其余肢体靠关节自然甩动）。
///
/// 对应 Java `ServerRagdolls.applyGrabs`：**在物理步进之前**调用。
fn apply_grabs(host: &mut dyn ServerHost, level: LevelRef, state: &mut LevelState) {
    if state.grabs.is_empty() {
        return;
    }
    // 把字段拆开借：`grabs`（可变）、`world`（可变）、`active`（只读）互不打架。
    let LevelState {
        active,
        world,
        grabs,
        ..
    } = state;
    let mut dropped: Vec<String> = Vec::new();
    for (id, grab) in grabs.iter() {
        // 尸体没了 ⇒ 脱手。
        let Some(active) = active.iter().find(|active| active.id == *id) else {
            dropped.push(id.clone());
            continue;
        };
        // 玩家没了 / 换世界了 ⇒ 脱手。
        let Some(player) = host.player(grab.player) else {
            dropped.push(id.clone());
            continue;
        };
        if player.entity().level(host) != Some(level) {
            dropped.push(id.clone());
            continue;
        }
        let Some(eye) = player.entity().eye_position(host) else {
            dropped.push(id.clone());
            continue;
        };
        let Some(look) = player.entity().view_vector(host) else {
            dropped.push(id.clone());
            continue;
        };
        let Some(body) = active.ragdoll.body_mut(&mut *world, &grab.body) else {
            dropped.push(id.clone());
            continue;
        };
        let hand = Vec3::new(eye[0], eye[1], eye[2])
            .add(Vec3::new(look[0], look[1], look[2]).scale(GRAB_HOLD_AHEAD));
        let delta = hand.sub(body.position());
        // 走太远 ⇒ 脱手，避免把布娃娃"隔空拽飞"。
        if delta.length() > GRAB_MAX_DISTANCE {
            dropped.push(id.clone());
            continue;
        }
        let mut desired = delta.scale(GRAB_SPRING);
        if desired.length() > GRAB_MAX_SPEED {
            desired = desired.normalized().scale(GRAB_MAX_SPEED);
        }
        body.set_linear_velocity(desired);
        body.set_angular_velocity(body.angular_velocity().scale(GRAB_ANGULAR_KEEP));
    }
    for id in dropped {
        grabs.remove(&id);
    }
}

/// 处理排队的拖动请求。
///
/// 请求可能从**别的线程**进来（命令线程、网络线程），而物理状态只在世界 tick
/// 那条线程上 ⇒ 排队，等这个世界的 tick 来处理。
fn drain_requests(host: &mut dyn ServerHost, level: LevelRef, state: &mut LevelState) {
    let mut requests = match GRAB_REQUESTS.lock() {
        Ok(requests) => requests,
        Err(poisoned) => poisoned.into_inner(),
    };
    if requests.is_empty() {
        return;
    }
    let mut keep: Vec<GrabRequest> = Vec::new();
    for request in requests.drain(..) {
        // 玩家不在线 ⇒ 丢掉。
        let Some(player) = host.player(request.player) else {
            continue;
        };
        match player.entity().level(host) {
            // 玩家在这个世界 ⇒ 处理。
            Some(player_level) if player_level == level => match request.kind {
                super::grab::KIND_GRAB => {
                    grab_in_level(host, state, player);
                }
                super::grab::KIND_RELEASE => {
                    release_in_level(state, request.player);
                }
                _ => {}
            },
            // 玩家在别的世界 ⇒ 留给那个世界的 tick。
            Some(_) => keep.push(request),
            // 玩家没有实体了（死了还没复活）⇒ 丢掉。
            None => {}
        }
    }
    *requests = keep;
}

// ---------------------------------------------------------------------------
// 命令要用的操作
// ---------------------------------------------------------------------------

/// 生成失败的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnError {
    /// 这个世界的布娃娃已经满了（上限 [`MAX_RAGDOLLS_PER_LEVEL`]）。
    Full,
    /// 玩家当前没有实体（死了还没复活，或者根本不在世界里）。
    NoEntity,
}

/// 给一个玩家生成一具布娃娃（`/galaxyproline ragdoll`）。
///
/// 站在哪儿就生成在哪儿，带着他此刻的皮肤与装备。
pub fn spawn_for(host: &mut dyn ServerHost, entity: u32) -> Result<String, SpawnError> {
    let Some(entity_ref) = host.entity(entity) else {
        return Err(SpawnError::NoEntity);
    };
    let Some(position) = entity_ref.position(host) else {
        return Err(SpawnError::NoEntity);
    };
    let Some(level) = entity_ref.level(host) else {
        return Err(SpawnError::NoEntity);
    };
    let Some(rotation) = entity_ref.rotation(host) else {
        return Err(SpawnError::NoEntity);
    };
    // 尸体不自动消失 ⇒ 满了只能拒绝新尸体（而不是悄悄删旧的）。
    if list(level).len() >= MAX_RAGDOLLS_PER_LEVEL {
        return Err(SpawnError::Full);
    }
    let skin = skin_of(host, entity);
    let equipment = equipment_of(host, entity);
    spawn(
        host,
        level,
        Vec3::new(position[0], position[1], position[2]),
        rotation[0],
        skin.slim,
        skin.location,
        equipment,
    )
    .ok_or(SpawnError::Full)
}

/// 玩家的皮肤（贴图 URL 与手臂粗细）。
fn skin_of(host: &mut dyn ServerHost, entity: u32) -> super::playerskin::Skin {
    let Some(entity_ref) = host.entity(entity) else {
        return super::playerskin::Skin {
            location: None,
            slim: false,
        };
    };
    let uuid = entity_ref.uuid(host);
    uuid.and_then(|uuid| host.player(uuid))
        .and_then(|player| player.profile(host))
        .map(|profile| super::playerskin::skin_of(&profile))
        .unwrap_or_else(|| super::playerskin::Skin {
            location: None,
            slim: false,
        })
}

/// 这个世界里的布娃娃 id（按生成顺序）。
pub fn list(level: LevelRef) -> Vec<String> {
    LEVELS.with(|levels| {
        let levels = levels.borrow();
        let Some(state) = levels.get(&level) else {
            return Vec::new();
        };
        state.active.iter().map(|active| active.id.clone()).collect()
    })
}

/// 这个世界里每具布娃娃的根节点位置（世界坐标）。
pub fn positions(level: LevelRef) -> Vec<(String, [f64; 3])> {
    LEVELS.with(|levels| {
        let levels = levels.borrow();
        let Some(state) = levels.get(&level) else {
            return Vec::new();
        };
        state
            .active
            .iter()
            .map(|active| {
                let root = active
                    .ragdoll
                    .body(&state.world, ROOT)
                    .map(|body| body.position())
                    .unwrap_or(crate::physics::math::Vec3::ZERO);
                (
                    active.id.clone(),
                    [root.x, root.y, root.z],
                )
            })
            .collect()
    })
}

/// 一具布娃娃身上的东西（`/galaxyproline ragdoll info`）。
pub fn equipment_of_id(level: LevelRef, id: &str) -> Option<Equipment> {
    LEVELS.with(|levels| {
        let levels = levels.borrow();
        let state = levels.get(&level)?;
        state
            .active
            .iter()
            .find(|active| active.id == id)
            .map(|active| active.equipment.clone())
    })
}

/// 删掉一具布娃娃（`/galaxyproline ragdoll delete`）。
///
/// 尸体从物理世界里摘掉，客户端那边的姿态也一并清掉。
///
/// ⚠️ **锚点实体也要一起删**：锚点是个实体，删了布娃娃却不删锚点的话，它就变成
/// 一个没人管的村民：还站在原地、还会被存进存档，下一次进来又变成一个没有姿态
/// 的野锚点。
pub fn delete(host: &mut dyn ServerHost, level: LevelRef, id: &str) -> bool {
    let removed = LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        let Some(state) = levels.get_mut(&level) else {
            return (false, 0u32);
        };
        let Some(index) = state.active.iter().position(|active| active.id == id) else {
            return (false, 0u32);
        };
        let mut active = state.active.remove(index);
        let _ = active.ragdoll.remove_from(&mut state.world);
        // 尸体没了 ⇒ 正在拖它的手也松开（Java 侧 `despawn` 同样会清掉抓取）。
        state.grabs.remove(id);
        (true, active.anchor)
    });
    if removed.0 {
        broadcast(host, level, &Message::Remove { id: id.to_owned() });
        remove_anchor(host, removed.1);
    }
    removed.0
}

/// 把锚点实体从世界里摘掉（没有锚点或已经没了就什么也不做）。
fn remove_anchor(host: &mut dyn ServerHost, anchor: u32) {
    if anchor == 0 {
        return;
    }
    forget_anchor_id(anchor);
    let Some(entity) = host.entity(anchor) else {
        return;
    };
    let _ = entity.remove(&mut *host, RemovalReason::Discarded);
}

/// 删掉这个世界里的全部布娃娃（`/galaxyproline ragdoll clear`）。
pub fn clear_level(host: &mut dyn ServerHost, level: LevelRef) -> usize {
    let (ids, anchors): (Vec<String>, Vec<u32>) = LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        let Some(state) = levels.get_mut(&level) else {
            return (Vec::new(), Vec::new());
        };
        let ids: Vec<String> = state.active.iter().map(|active| active.id.clone()).collect();
        state.grabs.clear();
        let mut anchors = Vec::new();
        for mut active in state.active.drain(..) {
            let _ = active.ragdoll.remove_from(&mut state.world);
            anchors.push(active.anchor);
        }
        (ids, anchors)
    });
    for id in &ids {
        broadcast(host, level, &Message::Remove { id: id.clone() });
    }
    for anchor in anchors {
        remove_anchor(host, anchor);
    }
    ids.len()
}

/// 设置布娃娃的交互策略（`/galaxyproline ragdoll policy allow|deny`）。
///
/// 原版是"临时放开（调试用）"，这里按用户要求做成**永久策略**：改了就一直有效。
pub fn set_policy(level: LevelRef, allow: bool) {
    LEVELS.with(|levels| {
        let mut levels = levels.borrow_mut();
        let state = levels.entry(level).or_insert_with(new_level_state);
        state.policy_allow = allow;
    });
}

/// 当前策略：允许拖动吗？
pub fn policy(level: LevelRef) -> bool {
    LEVELS.with(|levels| {
        let levels = levels.borrow();
        levels.get(&level).is_some_and(|state| state.policy_allow)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 刚生成的锚点不是孤儿() {
        assert!(!is_orphan_anchor(renderer::ENTITY_TYPE, false));
    }

    #[test]
    fn 随存档回来的锚点是孤儿() {
        assert!(is_orphan_anchor(renderer::ENTITY_TYPE, true));
    }

    #[test]
    fn 别的实体类型不管() {
        assert!(!is_orphan_anchor("minecraft:snowball", true));
        assert!(!is_orphan_anchor("minecraft:item", true));
    }
}
