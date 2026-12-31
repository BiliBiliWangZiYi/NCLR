//! 客户端布娃娃仓库：只存快照并插值，从不做模拟。
//!
//! 对应 Java `dev.noendbymurder.client.physics.ClientRagdolls`。
//!
//! 渲染层拿到的永远是"最近两帧之间的插值姿态"，因此服务端的 20Hz 更新
//! 在任意帧率下都是平滑的。
//!
//! 四处细节是刻意设计的，不是随手写的：
//!
//! * [`RENDER_DELAY_SNAPSHOTS`]：**1**——照搬 Java 原版。渲染时刻用的是
//!   "上一 tick 的姿态到本 tick 的姿态"之间的插值；**故意压着一帧**，让
//!   "当前渲染时刻"落在两次快照之间，而不是一到包就跳到最新姿态
//!   （那会表现为 20Hz 的"走一步停一步"，就是用户报的"一卡一卡"）。
//! * 喂快照的时机：**客户端 tick 开头**（[`on_client_tick`]），不是渲染时。
//!   渲染时喂的话，`partial` 每个客户端 tick 都从 0 重新开始 ⇒ 每次新包一到
//!   就"跳回上一帧再追上来"，同样是一卡一卡。
//! * 渲染原点：**客户端这一帧实际画在哪儿**（[`anchor_position_of`]）。
//!   画布的原点是锚点实体的**插值位置**，不是它的逻辑坐标；两者差着
//!   `(1 − α) × 本 tick 的位移`（下落时可达 0.75 格）⇒ 整具尸体被刚性
//!   拽着以 20Hz 抖。所以这里复原引擎的插值：记两个采样点 + 按 `partial` 插值。
//! * [`STALE_TICKS`]：超过这么多 tick 没更新就丢弃（断线重连/服务端回收的兜底）。

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{LazyLock, Mutex};

use crate::physics::render::PoseInterpolator;
use crate::physics::state::{BodyTransform, RagdollSnapshot};

use super::equipment::Equipment;
use super::topology;

/// 一段肢体：节点名 + 胶囊半径 + 胶囊圆柱段半长。
///
/// 姿态快照只记位置与朝向，不带形状；画线框要靠这里的形状描述。
#[derive(Clone, Debug)]
pub struct Bone {
    /// 物理节点名（`body`、`head`、`armL`…）。
    pub node: String,
    /// 胶囊半径（格）。
    pub radius: f64,
    /// 胶囊圆柱段半长（格，不含两端半球）。
    pub half_length: f64,
}

/// 超过这么多 tick 没有更新就丢弃（断线重连/服务端回收的兜底）。
pub const STALE_TICKS: i64 = 200;

/// 渲染时缓冲里还留着几帧快照不喂给插值器。
///
/// **1** = 照搬 Java 主模组 `ClientRagdolls.RENDER_DELAY_SNAPSHOTS`：
/// 渲染"上一 tick 的姿态到本 tick 的姿态"之间的插值。
///
/// Java 原版的注释写得很直白（`ClientRagdolls.java`）：
///
/// > 1 = 渲染"上一 tick 的姿态到本 tick 的姿态"之间的插值，这是解决
/// > "20Hz 数据 + 60Hz 渲染 ⇒ 一到包就跳"的标准做法。
/// > 设 0 会立刻跳向最新快照（会看到 20Hz 的阶梯感）。
///
/// 配合"在客户端 tick 开头喂"（见 [`on_client_tick`]），插值器手里永远是
/// "上一 tick"与"本 tick"两帧，渲染时用这一帧的 `partial` 在两帧之间插值 ⇒
/// 任意帧率下画面都是连续的。
///
/// ⚠️ 这个数字**必须是 1**。之前写成 0（渲染时喂）时，用户实测报的是
/// "布娃娃的行动轨迹会一卡一卡"——正是 Java 注释里警告的那种 20Hz 阶梯感。
pub const RENDER_DELAY_SNAPSHOTS: usize = 1;

/// 客户端自增时钟：与服务端 tick 无共同原点，绝不能混用。
static CLOCK: AtomicI64 = AtomicI64::new(0);

static RAGDOLLS: LazyLock<Mutex<HashMap<String, RagdollEntry>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 布娃娃 id → 是不是细手臂。
///
/// 服务端先发"生成"再发"快照"，皮肤信息在生成那条里；快照自己不带这个标记，
/// 所以这里按 id 记一份（对应 Java 侧 `ClientRagdollSkins` 的 `Info`）。
static SLIM: LazyLock<Mutex<HashMap<String, bool>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 布娃娃 id → 皮肤贴图在图集里的 sprite 名（皮肤的 URL）。
///
/// 服务端从玩家档案解出后发下来：客户端的 `EntityRef::uuid` 是服务端专用的，
/// 客户端拿不到别人的档案。
static SKINS: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 布娃娃 id → 死者身上的盔甲与手持物。
static EQUIPMENT: LazyLock<Mutex<HashMap<String, Equipment>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 布娃娃 id → 两只手拿着的东西。
///
/// 每只手记一个（物品键，数量）；下标 0 是主手、1 是副手。
///
/// 物品键要在**有 host 的时候**解（`host.item_key(id)`），渲染线程拿不到 host，
/// 所以收包时解好存下来。
static HANDS: LazyLock<Mutex<HashMap<String, [Option<(mod_api::ItemKey, u32)>; 2]>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 锚点实体 id → 布娃娃 id。
///
/// 布娃娃不是一个实体（它是永久的模拟结果），但渲染需要它挂在世界里的某个
/// 位置上。Horizon 的「注册渲染器」只认实体，所以每具布娃娃配一个**锚点实体**：
/// 服务端每 tick 把它挪到布娃娃根节点，客户端的渲染器按实体 id 找回自己的姿态。
static ANCHORS: LazyLock<Mutex<HashMap<u32, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 布娃娃 id → 锚点实体 id。
static ANCHOR_OF: LazyLock<Mutex<HashMap<String, u32>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 锚点实体 id → 客户端坐标的两个采样点。
///
/// 渲染画布的原点是锚点实体的**插值位置**（引擎文档：画布"starts at the entity's
/// **interpolated** position"），也就是
/// `lerp(上一 tick 的坐标, 当前坐标, 本帧 partial)`。
///
/// ⚠️ **不能**直接拿"当前坐标"（`EntityRef::position` 的客户端副本）当渲染原点：
/// 那与画布原点之间差着 `(1 − α) × 本 tick 的位移`，而 α 每个客户端 tick 从 0 涨到
/// 1 再归零 ⇒ **整具尸体被刚性拽动一整个 tick 的位移量，20Hz 锯齿**（用户实测：
/// "整个尸体在卡顿"，下落时单 tick 位移 0.3~0.75 格，肉眼可见地抽）。
///
/// 所以这里存**两个**采样点：
///
/// * `prev`：上一个**不同**的坐标 ⇒ 引擎插值的**起点**（上一 tick 的位置）。
/// * `cur`：当前坐标 ⇒ 引擎插值的**终点**（本 tick 的位置）。
///
/// 二者按本帧 `partial` 线性插值，就等于画布原点本身 ⇒ 偏移量里不再含
/// 任何"这一 tick 走了多远"，卡顿从根上消失。
///
/// ⚠️ 必须记"两个**不同**的坐标"，而不是"两个相邻 tick 读到的坐标"：
/// 一 tick 里要渲染好几帧，逻辑坐标在帧之间是不变的，只有跨 tick 才跳一次。
/// 按"值变了才算新的"来记，才能拿到引擎插值真正用的那一对端点。
#[derive(Clone, Copy, Debug)]
struct AnchorSample {
    /// 上一个坐标（引擎插值的起点）。
    prev: [f64; 3],
    /// 当前坐标（引擎插值的终点）。
    cur: [f64; 3],
}

/// 锚点实体 id → 上面那两个采样点。
static ANCHOR_POSITIONS: LazyLock<Mutex<HashMap<u32, AnchorSample>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 布娃娃 id → 锚点实体在**生成时**的世界坐标。
///
/// ⚠️ 现在它只是**兜底**：渲染原点改成"同一采样时刻插值出来的根节点位置"
/// （见 [`sample_entity`]），因为锚点已经改成**每 tick 跟着尸体跑**的贴体锚点。
///
/// 留着它是为了老服务端（只发坐标、不发姿态根节点）还能画出一个大致对的
/// 尸体，而不是整具不见。
static ORIGINS: LazyLock<Mutex<HashMap<String, [f64; 3]>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// 一具布娃娃的客户端状态。
pub struct RagdollEntry {
    /// 两帧插值器：持有上一帧与当前帧。
    pub interpolator: PoseInterpolator,
    /// 未喂给插值器的快照队列：故意留一帧缓冲。
    pending: VecDeque<RagdollSnapshot>,
    /// 最后一次收到快照时的客户端时钟。
    pub last_seen: i64,
    /// 细手臂（Alex）皮肤？决定用哪套玩家模型几何。
    pub slim: bool,
    /// 各段的胶囊形状（画线框用）。
    pub bones: Vec<Bone>,
}

impl RagdollEntry {
    fn new(first: RagdollSnapshot, slim: bool) -> RagdollEntry {
        RagdollEntry {
            interpolator: PoseInterpolator::of(first),
            pending: VecDeque::new(),
            last_seen: clock(),
            slim,
            bones: bones_of(slim),
        }
    }
}

/// 该拓扑下各段的胶囊形状。
fn bones_of(slim: bool) -> Vec<Bone> {
    let Some(definition) = topology::player(slim) else {
        return Vec::new();
    };
    definition
        .nodes()
        .iter()
        .map(|node| Bone {
            node: node.name.clone(),
            radius: node.capsule_radius,
            half_length: node.capsule_half_length,
        })
        .collect()
}

/// 客户端时钟（每 tick 加一）。
pub fn clock() -> i64 {
    CLOCK.load(Ordering::Relaxed)
}

/// 服务端说"有具布娃娃生成了"：记下它的皮肤类型。
pub fn note_spawn(id: &str, slim: bool) {
    if let Ok(mut map) = SLIM.lock() {
        map.insert(id.to_owned(), slim);
    }
}

/// 服务端说"有具布娃娃生成了"：记下它的皮肤贴图（共享图集里的 sprite 名）。
pub fn note_skin(id: &str, location: &str) {
    if let Ok(mut map) = SKINS.lock() {
        map.insert(id.to_owned(), location.to_owned());
    }
}

/// 这具布娃娃的皮肤贴图（共享图集里的 sprite 名）。
pub fn skin_of(id: &str) -> Option<String> {
    SKINS.lock().ok().and_then(|map| map.get(id).cloned())
}

/// 这具布娃娃是不是细手臂。
pub fn slim_of(id: &str) -> bool {
    SLIM.lock()
        .ok()
        .and_then(|map| map.get(id).copied())
        .unwrap_or(false)
}

/// 服务端说「这具布娃娃身上有什么」：记下来，渲染时照着画盔甲与手持物。
pub fn note_equipment(id: &str, equipment: &Equipment) {
    if let Ok(mut map) = EQUIPMENT.lock() {
        map.insert(id.to_owned(), equipment.clone());
    }
}

/// 这具布娃娃身上的东西。
pub fn equipment_of(id: &str) -> Equipment {
    EQUIPMENT
        .lock()
        .ok()
        .and_then(|map| map.get(id).cloned())
        .unwrap_or_default()
}

/// 记下某只手里物品的物品键与数量（收包时解好，渲染时用）。
pub fn note_hand_item(id: &str, hand: mod_api::Hand, key: mod_api::ItemKey, count: u32) {
    let index = hand_index(hand);
    if let Ok(mut map) = HANDS.lock() {
        map.entry(id.to_owned())
            .or_insert([None, None])[index] = Some((key, count));
    }
}

/// 某只手里物品的（物品键，数量）。
pub fn hand_item_of(id: &str, hand: mod_api::Hand) -> Option<(mod_api::ItemKey, u32)> {
    let index = hand_index(hand);
    HANDS.lock()
        .ok()
        .and_then(|map| map.get(id).and_then(|hands| hands[index]))
}

/// 哪只手：主手 0、副手 1。
fn hand_index(hand: mod_api::Hand) -> usize {
    match hand {
        mod_api::Hand::Main => 0,
        mod_api::Hand::Off => 1,
    }
}

/// 服务端说「这具布娃娃的锚点是那个实体」：记下双向映射。
pub fn note_anchor(entity: u32, ragdoll: &str) {
    if let Ok(mut map) = ANCHOR_OF.lock() {
        if let Some(old) = map.insert(ragdoll.to_owned(), entity) {
            // 锚点换了（旧的碎了，服务器重建了一个）：旧的那条从表里去掉。
            if old != entity {
                if let Ok(mut map) = ANCHORS.lock() {
                    map.remove(&old);
                }
            }
        }
    }
    if let Ok(mut map) = ANCHORS.lock() {
        map.insert(entity, ragdoll.to_owned());
    }
}

/// 服务端说「这具布娃娃现在没有锚点」（锚点没了又没重建出来）。
///
/// 客户端这时退回线框渲染，不会画一个没有位置的玩家模型。
pub fn clear_anchor(ragdoll: &str) {
    if let Ok(mut map) = ANCHOR_OF.lock() {
        if let Some(entity) = map.remove(ragdoll) {
            if let Ok(mut map) = ANCHORS.lock() {
                map.remove(&entity);
            }
            if let Ok(mut map) = ANCHOR_POSITIONS.lock() {
                map.remove(&entity);
            }
        }
    }
}

/// 这具布娃娃的锚点实体 id。
pub fn anchor_of(ragdoll: &str) -> Option<u32> {
    ANCHOR_OF.lock().ok().and_then(|map| map.get(ragdoll).copied())
}

/// 记下锚点实体在**客户端这一帧**的世界坐标（渲染原点的两个端点）。
///
/// 由 `render_living_pre` 钩子调用（见 [`crate::lib`]）：那个钩子在本类型
/// 模组的渲染器**之前**触发，所以同一帧里读到的就是渲染器要用的那个坐标。
///
/// 引擎的画布原点是锚点实体的**插值位置**
/// `lerp(上一个坐标, 当前坐标, 本帧 partial)`，而 `position()` 给的是**当前
/// 坐标**（逻辑坐标，每 tick 一跳）。所以这里记下最近两个**不同**的坐标，
/// 由 [`anchor_position_of`] 按 partial 插值，复原引擎真正用的那个值。
pub fn note_anchor_position(entity: u32, position: [f64; 3]) {
    if let Ok(mut map) = ANCHOR_POSITIONS.lock() {
        match map.get_mut(&entity) {
            Some(sample) => {
                // 坐标变了 ⇒ 引擎的"上一个坐标"退成我们记的"当前坐标"。
                // ⚠️ 用一个很小的阈值过滤浮点抖动：同一个 tick 里读到的值
                // 应该逐位相等，若不相等也只是引擎内部的小数。
                let moved = (position[0] - sample.cur[0]).abs()
                    + (position[1] - sample.cur[1]).abs()
                    + (position[2] - sample.cur[2]).abs()
                    > 1.0e-6;
                if moved {
                    sample.prev = sample.cur;
                    sample.cur = position;
                }
            }
            None => {
                map.insert(
                    entity,
                    AnchorSample {
                        prev: position,
                        cur: position,
                    },
                );
            }
        }
    }
}

/// 这个锚点实体在客户端的世界坐标（渲染画布的原点），按本帧 `partial` 插值。
///
/// `partial` 是引擎这一帧的部分刻（0 = 上一 tick，1 = 当前 tick）。引擎的
/// 画布原点就是锚点实体的**插值位置**，所以这里返回的坐标与画布原点重合
/// ⇒ 偏移量里不含任何"这一 tick 走了多远" ⇒ 不会有 20Hz 锯齿。
pub fn anchor_position_of(entity: u32, partial: f64) -> Option<[f64; 3]> {
    let map = ANCHOR_POSITIONS.lock().ok()?;
    let sample = map.get(&entity)?;
    let alpha = partial.clamp(0.0, 1.0);
    Some([
        sample.prev[0] + (sample.cur[0] - sample.prev[0]) * alpha,
        sample.prev[1] + (sample.cur[1] - sample.prev[1]) * alpha,
        sample.prev[2] + (sample.cur[2] - sample.prev[2]) * alpha,
    ])
}

/// 服务端说「这具布娃娃的锚点在这个世界坐标」：记下来当渲染原点。
pub fn note_origin(ragdoll: &str, origin: [f64; 3]) {
    if let Ok(mut map) = ORIGINS.lock() {
        map.insert(ragdoll.to_owned(), origin);
    }
}

/// 这具布娃娃的渲染原点（锚点实体的世界坐标）。
pub fn origin_of(ragdoll: &str) -> Option<[f64; 3]> {
    ORIGINS.lock().ok().and_then(|map| map.get(ragdoll).copied())
}

/// 这个锚点实体对应哪具布娃娃？
pub fn ragdoll_of(entity: u32) -> Option<String> {
    ANCHORS.lock().ok().and_then(|map| map.get(&entity).cloned())
}

/// 渲染器要的一帧：皮肤 + 各段变换。
pub struct EntityFrame {
    /// 这具布娃娃的 id。
    pub id: String,
    /// 皮肤贴图在图集里的 sprite 名（皮肤的 URL）；拿不到就是 `None`。
    ///
    /// 没有皮肤**不是不画的理由**：渲染器会退回原版默认皮肤。
    pub skin: Option<String>,
    /// 死者身上的盔甲与手持物。
    pub equipment: Equipment,
    /// 细手臂？
    pub slim: bool,
    /// 各段的变换（按节点名）。
    pub bodies: BTreeMap<String, BodyTransform>,
    /// 渲染原点：**画布原点的世界坐标**（= 锚点实体的插值位置）。
    ///
    /// 渲染器画每一段时算 `刚体位置 − origin`，再交给画布（画布本身就以
    /// 锚点实体的位置为原点）⇒ 画出来的世界坐标 = `刚体位置`。
    ///
    /// ⚠️ **必须用插值位置，不能用逻辑坐标**（这是 2026-12-02 的"整个尸体
    /// 在卡顿"的根因）：
    ///
    /// 引擎的画布原点是锚点实体的**插值位置**
    /// `lerp(上一个坐标, 当前坐标, partial)`，而 `EntityRef::position` 给的
    /// 是**逻辑坐标**（每 tick 一跳的阶梯值）。两者差
    /// `(1 − α) × 本 tick 的位移`，而 α 每个客户端 tick 从 0 涨到 1 再归零
    /// ⇒ **整具尸体被刚性拽动一整个 tick 的位移量，20Hz 锯齿**
    /// （用户实测："整个尸体在卡顿"，游戏本体不卡）。
    ///
    /// 所以 [`anchor_position_of`] 复原引擎的插值：记下锚点最近两个**不同**
    /// 的坐标，按本帧 `partial` 线性插值。
    pub origin: [f64; 3],
}

/// 把缓冲的快照喂给插值器（**留一帧缓冲**）。
///
/// 喂的时机是**客户端 tick 开头**（见 [`on_client_tick`]），照搬 Java
/// `ClientRagdolls.onClientTick`。
///
/// Java 的注释写得很直白：
///
/// > 故意压着一帧：让"当前渲染时刻"落在两次快照之间，
/// > 而不是一到包就跳到最新姿态（那会表现为 20Hz 的"走一步停一步"）。
///
/// ⚠️ **千万别改成"渲染时喂"**：`partial` 每个客户端 tick 都从 0 重新开始。
/// 渲染时喂的话，新包一到的瞬间插值器的 `current` 换成新包、`previous` 退回
/// 旧包，而 `alpha` 恰好又从 0 开始 ⇒ 画面"跳回上一帧再慢慢追上来"，
/// 每秒 20 次——就是用户报的"布娃娃一卡一卡"。
fn pump(entry: &mut RagdollEntry) {
    while entry.pending.len() > RENDER_DELAY_SNAPSHOTS {
        let Some(snapshot) = entry.pending.pop_front() else {
            break;
        };
        entry.interpolator.accept(snapshot);
    }
}

/// 取锚点实体 `entity` 这一帧的插值姿态。
///
/// `alpha` 是这一帧的部分刻（0 = 上一 tick，1 = 当前 tick）。
pub fn sample_entity(entity: u32, alpha: f64) -> Option<EntityFrame> {
    let ragdoll = ragdoll_of(entity)?;
    let mut ragdolls = RAGDOLLS.lock().ok()?;
    let entry = ragdolls.get_mut(&ragdoll)?;
    // ⚠️ 这里**不喂**快照：喂入在客户端 tick 开头（见 [`on_client_tick`]）。
    // 渲染时喂会让 `partial` 每 tick 归零时"跳回上一帧"，就是那个"一卡一卡"。
    let bodies = entry.interpolator.sample_by_node(alpha).ok()?;
    let skin = SKINS.lock().ok().and_then(|map| map.get(&ragdoll).cloned());
    // 渲染原点：**画布原点的世界坐标**（= 锚点实体的插值位置）。
    //
    // 渲染器画每一段时算 `刚体位置 − origin`，再交给画布（画布本身就以
    // 锚点实体的位置为原点）⇒ 画出来的世界坐标 = `刚体位置`。
    //
    // ⚠️ 这里必须给**画布真正所在的位置**，不能给"相对画布的形状偏移"——
    // 渲染器那边是 `刚体位置 − origin`，给形状偏移会多加一次画布坐标。
    //
    // 优先级：客户端锚点的插值位置 → 插值出来的 ROOT 世界坐标 → 生成时的锚点坐标。
    let origin = anchor_position_of(entity, alpha)
        .or_else(|| {
            bodies
                .get(super::player_model::ROOT)
                .map(|root| [root.position.x, root.position.y, root.position.z])
        })
        .or_else(|| origin_of(&ragdoll))
        .unwrap_or([0.0; 3]);
    Some(EntityFrame {
        id: ragdoll.clone(),
        skin,
        equipment: equipment_of(&ragdoll),
        slim: entry.slim,
        bodies,
        origin,
    })
}

/// 收下一帧快照。未知 id 就新建一具布娃娃。
pub fn accept(snapshot: RagdollSnapshot) {
    let slim = SLIM
        .lock()
        .ok()
        .and_then(|map| map.get(&snapshot.id).copied())
        .unwrap_or(false);
    let Ok(mut ragdolls) = RAGDOLLS.lock() else {
        return;
    };
    match ragdolls.get_mut(&snapshot.id) {
        Some(entry) => {
            entry.pending.push_back(snapshot);
            entry.last_seen = clock();
        }
        None => {
            ragdolls.insert(snapshot.id.clone(), RagdollEntry::new(snapshot, slim));
        }
    }
}

/// 回收一具布娃娃（服务端说它没了）。
pub fn remove(id: &str) {
    if let Ok(mut ragdolls) = RAGDOLLS.lock() {
        ragdolls.remove(id);
    }
    if let Ok(mut map) = SLIM.lock() {
        map.remove(id);
    }
    if let Ok(mut map) = SKINS.lock() {
        map.remove(id);
    }
    if let Ok(mut map) = EQUIPMENT.lock() {
        map.remove(id);
    }
    if let Ok(mut map) = HANDS.lock() {
        map.remove(id);
    }
    if let Ok(mut map) = ANCHOR_OF.lock() {
        if let Some(entity) = map.remove(id) {
            if let Ok(mut map) = ANCHORS.lock() {
                map.remove(&entity);
            }
            if let Ok(mut map) = ANCHOR_POSITIONS.lock() {
                map.remove(&entity);
            }
        }
    }
    if let Ok(mut map) = ORIGINS.lock() {
        map.remove(id);
    }
}

/// 全部清空（换世界、断线重连）。
pub fn clear() {
    if let Ok(mut ragdolls) = RAGDOLLS.lock() {
        ragdolls.clear();
    }
    if let Ok(mut map) = SLIM.lock() {
        map.clear();
    }
    if let Ok(mut map) = SKINS.lock() {
        map.clear();
    }
    if let Ok(mut map) = EQUIPMENT.lock() {
        map.clear();
    }
    if let Ok(mut map) = HANDS.lock() {
        map.clear();
    }
    if let Ok(mut map) = ANCHORS.lock() {
        map.clear();
    }
    if let Ok(mut map) = ANCHOR_OF.lock() {
        map.clear();
    }
    if let Ok(mut map) = ANCHOR_POSITIONS.lock() {
        map.clear();
    }
    if let Ok(mut map) = ORIGINS.lock() {
        map.clear();
    }
}

/// 每客户端 tick 推进时钟、喂快照给插值器，并清理长期没有更新的条目。
///
/// 喂快照的**时机**照搬 Java `ClientRagdolls.onClientTick`：**客户端 tick 开头**。
/// Java 的注释写得很直白：
///
/// > 故意压着一帧：让"当前渲染时刻"落在两次快照之间，
/// > 而不是一到包就跳到最新姿态（那会表现为 20Hz 的"走一步停一步"）。
///
/// ⚠️ **不要**挪到渲染时喂：见 [`pump`] 的注释。
pub fn on_client_tick() {
    CLOCK.fetch_add(1, Ordering::Relaxed);
    let Ok(mut ragdolls) = RAGDOLLS.lock() else {
        return;
    };
    let now = clock();
    // 只丢掉**过期**的条目。
    //
    // ⚠️ 谓词的方向千万别写反（2026-12-02 实测事故）：`retain` 留下的是谓词为
    // **真**的那些条目。写成 `now - last_seen > STALE_TICKS` 的话，留下的恰好是
    // **过期**的，而每 tick 都会把**新鲜的**条目删掉 ⇒ 渲染那一刻表里空的 ⇒
    // 模型渲染与线框退路都没东西可画 ⇒ 画面上尸体一个像素都没有（实测差分 0）。
    ragdolls.retain(|_, entry| is_fresh(now, entry.last_seen));
    // 喂插值器：每 tick 最多前进一帧，缓冲里**故意留一帧**。
    for entry in ragdolls.values_mut() {
        pump(entry);
    }
}

/// 这条布娃娃的状态还算新鲜吗（还没过期）。
///
/// 超过 [`STALE_TICKS`] 没收到快照的就算过期（断线重连、服务端回收的兜底）。
fn is_fresh(now: i64, last_seen: i64) -> bool {
    now - last_seen <= STALE_TICKS
}

/// 当前所有布娃娃的插值姿态。
///
/// 返回 `(布娃娃 id, 是否细手臂, 各段变换)`；`alpha` 是这一帧的部分刻
/// （0 = 上一 tick，1 = 当前 tick）。
pub fn sample_by_node(alpha: f64) -> Vec<(String, bool, Vec<Bone>, Vec<BodyTransform>)> {
    let Ok(ragdolls) = RAGDOLLS.lock() else {
        return Vec::new();
    };
    let mut out = Vec::with_capacity(ragdolls.len());
    for (id, entry) in ragdolls.iter() {
        // ⚠️ 这里**不喂**快照（喂入在客户端 tick 开头，见 [`on_client_tick`]）。
        let Ok(map) = entry.interpolator.sample_by_node(alpha) else {
            continue;
        };
        let bodies = map.into_values().collect();
        out.push((id.clone(), entry.slim, entry.bones.clone(), bodies));
    }
    out
}

/// 现在有几具布娃娃。
pub fn size() -> usize {
    RAGDOLLS.lock().map(|ragdolls| ragdolls.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 刚收到快照的条目必须**留着**。
    ///
    /// ⚠️ 这个方向写反过一次（2026-12-02）：客户端每 tick 把新鲜的条目全删掉，
    /// 渲染时表是空的 ⇒ 尸体一个像素都不画。
    #[test]
    fn a_fresh_entry_is_kept() {
        assert!(is_fresh(1000, 1000));
        assert!(is_fresh(1000, 999));
        assert!(is_fresh(1000, 1000 - STALE_TICKS));
    }

    /// 很久没更新的条目要丢掉（断线重连、服务端回收的兜底）。
    #[test]
    fn a_stale_entry_is_dropped() {
        assert!(!is_fresh(1000, 1000 - STALE_TICKS - 1));
        assert!(!is_fresh(1000, 0));
    }

    /// 缓冲里**始终留一帧**快照：这是 Java 原版 `RENDER_DELAY_SNAPSHOTS = 1`
    /// 的语义，也是"布娃娃一卡一卡"那个 bug 的正主。
    ///
    /// 设 0（渲染时喂）会让画面每秒跳 20 次；设 1 并在客户端 tick 开头喂，
    /// 渲染时刻永远落在两次快照**之间**，于是任意帧率下都是连续的。
    #[test]
    fn one_snapshot_stays_buffered() {
        let mut entry = RagdollEntry::new(RagdollSnapshot::empty("r", 0), false);
        // 缓冲里只有一帧 ⇒ 还不喂（插值器还停在第 0 帧）。
        entry.pending.push_back(RagdollSnapshot::empty("r", 1));
        pump(&mut entry);
        assert_eq!(entry.pending.len(), 1);
        assert_eq!(entry.interpolator.tick(), 0);
        // 再来一帧 ⇒ 喂掉最老的那一帧，缓冲里**仍然**留一帧。
        entry.pending.push_back(RagdollSnapshot::empty("r", 2));
        pump(&mut entry);
        assert_eq!(entry.pending.len(), 1);
        assert_eq!(entry.interpolator.tick(), 1);
        // 一直喂也不会把缓冲清空：每 tick 最多前进一帧。
        for tick in 3..10 {
            entry.pending.push_back(RagdollSnapshot::empty("r", tick));
            pump(&mut entry);
            assert_eq!(entry.pending.len(), 1);
            assert_eq!(entry.interpolator.tick(), tick - 1);
        }
    }

    /// 渲染原点必须是**插值位置**，不是逻辑坐标（2026-12-02"整个尸体在卡顿"）。
    ///
    /// 引擎的画布原点 = `lerp(上一 tick 的位置, 当前 tick 的位置, partial)`。
    /// 之前直接拿逻辑坐标（当前 tick 的位置）当原点，两者差
    /// `(1 − α) × 本 tick 的位移` ⇒ 整具尸体被刚性拽着以 20Hz 抖。
    ///
    /// 这里锁住三件事：
    /// 1. 同一 tick 里读几次，插值端点**不动**（逻辑坐标在帧之间不变）；
    /// 2. 跨 tick 坐标变了 ⇒ 端点整体前移一格；
    /// 3. 插值结果确实在两个端点之间。
    #[test]
    fn the_canvas_origin_is_the_interpolated_anchor_position() {
        // 用一个不会撞上别的测试的实体 id。
        let entity = 0x00C0_FFEE_u32;
        // 第一次看见这个锚点：两个端点都是它。
        note_anchor_position(entity, [0.0, 10.0, 0.0]);
        // 同一 tick 内又读了几帧，坐标没变 ⇒ 端点不动。
        note_anchor_position(entity, [0.0, 10.0, 0.0]);
        assert_eq!(anchor_position_of(entity, 0.0), Some([0.0, 10.0, 0.0]));
        assert_eq!(anchor_position_of(entity, 1.0), Some([0.0, 10.0, 0.0]));
        // 跨 tick：坐标变了 ⇒ 上一 tick 的位置退成起点，当前位置成终点。
        note_anchor_position(entity, [0.0, 9.5, 0.0]);
        assert_eq!(anchor_position_of(entity, 0.0), Some([0.0, 10.0, 0.0]));
        assert_eq!(anchor_position_of(entity, 0.5), Some([0.0, 9.75, 0.0]));
        assert_eq!(anchor_position_of(entity, 1.0), Some([0.0, 9.5, 0.0]));
        // partial 越界要被夹住，不能画出画布之外。
        assert_eq!(anchor_position_of(entity, -1.0), Some([0.0, 10.0, 0.0]));
        assert_eq!(anchor_position_of(entity, 2.0), Some([0.0, 9.5, 0.0]));
        if let Ok(mut map) = ANCHOR_POSITIONS.lock() {
            map.remove(&entity);
        }
    }
}
