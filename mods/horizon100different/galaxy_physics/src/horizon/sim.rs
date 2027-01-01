//! 布娃娃的生成、推进与回收。
//!
//! 线程模型：这里的全部状态放在线程局部，只有客户端 tick 钩子会碰它；渲染钩子只读写
//! [`crate::horizon::state`] 里的姿态快照（带锁）。因此渲染与 tick 不同线程也没问题：
//! 模拟是 tick 线程私有的，姿态是跨线程传递的。
//!
//! 每 tick 的顺序是：生成待产的布娃娃 → 刷新世界方块碰撞盒 → 推进物理 → 发布姿态 → 回收。
//!
//! 宿主调用方式：Horizon 的 API 把"按句柄读"的接口放在隐藏的 backend 层，对外只暴露
//! 句柄方法——`entity.position(host)`、`level.collision_boxes(host, aabb)`。所以这里所有
//! 取状态都走句柄方法，而不是 `host.entity_position(entity)`。

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use mod_api::{ClientHost, Host};

use crate::physics::collision::{Aabb, BlockCollider, SurfaceMaterial};
use crate::physics::core::PhysicsWorld;
use crate::physics::math::{Quat, Vec3};
use crate::physics::ragdoll::{data, Ragdoll, RagdollDefinition, RagdollJson};
use crate::physics::solver::SolverConfig;
use crate::physics::state::RagdollSnapshot;

use super::collision::{material_of, CollisionSnapshot, HorizonCollisionWorld};
use super::state::{self, Bone, PoseFrame};

/// 一个客户端 tick 的秒数。
const TICK: f64 = 1.0 / 20.0;

/// 重力：Minecraft 的 0.08 格/tick² 等于 32 格/s²。
///
/// 原 Java 库的 demo 用的是 -9.81，那是 demo 世界的取值，不是 Minecraft 的；
/// 物理内核本身与重力无关（`PhysicsWorld::new` 的参数），这里取 Minecraft 的值，
/// 布娃娃才会和掉落物、其它实体以同样的速度落地。
const GRAVITY: Vec3 = Vec3::new(0.0, -32.0, 0.0);

/// 刚体与地面的摩擦系数，与原 Java 库 demo 一致。
const FRICTION: f64 = 0.8;

/// 关节的 twist 轴：绕身体的竖直轴。
const TWIST_AXIS: Vec3 = Vec3::UNIT_Y;

/// 碰撞查询盒在包围球之外再留的余量（格）。
const COLLISION_MARGIN: f64 = 0.5;

/// 判定"已经静止"的线速度阈值（格/秒）。
const REST_LINEAR_EPS: f64 = 0.05;

/// 判定"已经静止"的角速度阈值（弧度/秒）。
const REST_ANGULAR_EPS: f64 = 0.1;

/// 连续静止多少个 tick 后让布娃娃休眠（休眠的刚体不再参与求解）。
const REST_TICKS_TO_SLEEP: i64 = 20;

/// 休眠后再过多少个 tick 把布娃娃从世界里摘掉。
const TICKS_TO_REMOVE: i64 = 200;

/// 布娃娃的最长寿命（tick）：60 秒。
const MAX_LIFETIME_TICKS: i64 = 20 * 60;

/// 同时存在的布娃娃上限，超出就摘掉最早的那个。
const MAX_RAGDOLLS: usize = 32;

/// 材质缓存的有效期（tick）：每秒重读一次方块状态。
///
/// 碰撞盒每 tick 都要读一次方块状态才能知道摩擦与回弹，而方块很少变；缓存一秒
/// 的读数，把每 tick 的宿主调用量降下来。
const MATERIAL_CACHE_TICKS: i64 = 20;

thread_local! {
    static SIM: RefCell<Sim> = RefCell::new(Sim::new());
}

/// 一具布娃娃的运行时记录。
struct RagdollEntry {
    /// 实体网络 id：姿态快照按它归档。
    entity: u32,
    /// 物理侧的布娃娃。
    ragdoll: Ragdoll,
    /// 骨架形状（给渲染画线框用）。
    bones: Vec<Bone>,
    /// 上一 tick 的姿态；刚生成时还没有。
    previous: Option<RagdollSnapshot>,
    /// 当前 tick 的姿态。
    current: RagdollSnapshot,
    /// 活了多少个 tick。
    age: i64,
    /// 连续静止了多少个 tick。
    rest_ticks: i64,
    /// 休眠后过了多少个 tick。
    asleep_ticks: i64,
}

/// 模拟侧的全部状态。
struct Sim {
    /// 一个物理世界装下所有布娃娃。
    world: PhysicsWorld,
    /// 与 `HorizonCollisionWorld` 共享的方块碰撞盒快照。
    snapshot: Arc<Mutex<CollisionSnapshot>>,
    /// 布娃娃所在的世界（生成时从实体问出来）。
    level: Option<mod_api::LevelRef>,
    /// 活着的布娃娃。
    ragdolls: Vec<RagdollEntry>,
    /// 物理世界的 tick 计数（写进快照）。
    tick: i64,
    /// 方块位置 → 表面材质的缓存。
    materials: std::collections::HashMap<[i32; 3], SurfaceMaterial>,
    /// 材质缓存已经用了多少个 tick（到 [`MATERIAL_CACHE_TICKS`] 就清空）。
    material_age: i64,
}

impl Sim {
    fn new() -> Sim {
        let snapshot = Arc::new(Mutex::new(CollisionSnapshot::default()));
        let world = PhysicsWorld::new(
            GRAVITY,
            Box::new(HorizonCollisionWorld::new(Arc::clone(&snapshot))),
            SolverConfig::defaults(),
        );
        Sim {
            world,
            snapshot,
            level: None,
            ragdolls: Vec::new(),
            tick: 0,
            materials: std::collections::HashMap::new(),
            material_age: 0,
        }
    }

    /// 生成一具布娃娃。
    fn spawn(&mut self, host: &dyn Host, request: state::PendingSpawn) {
        if self
            .ragdolls
            .iter()
            .any(|entry| entry.entity == request.entity)
        {
            return;
        }
        if self.ragdolls.len() >= MAX_RAGDOLLS {
            self.remove_oldest();
        }

        let Some(entity) = host.entity(request.entity) else {
            return;
        };
        let Some(definition) = topology(request.player) else {
            return;
        };
        let Some(position) = entity.position(host) else {
            return;
        };
        let Some(level) = entity.level(host) else {
            return;
        };

        // 记住关卡句柄：后面每一 tick 都要用同一个关卡做碰撞查询。
        self.level = Some(level);

        // Minecraft 的 yaw：0 朝南（+Z），90 朝西（-X）。朝向向量是
        // (-sin yaw, 0, cos yaw)，所以绕 +Y 转 -yaw 才对得上。
        let yaw = entity.rotation(host).map(|rotation| rotation[0]).unwrap_or(0.0);
        let yaw_rad = (yaw as f64).to_radians();
        let orientation = Quat::from_axis_angle(Vec3::UNIT_Y, -yaw_rad);

        // 继承实体死亡瞬间的运动（死亡时通常是零，击退或下落时不是）。
        let velocity = entity
            .velocity(host)
            .map(|[x, y, z]| Vec3::new(x, y, z))
            .unwrap_or(Vec3::ZERO);

        let name = if request.player { "player" } else { "humanoid" };
        let Ok(mut ragdoll) = Ragdoll::create(
            name,
            &definition,
            Vec3::new(position[0], position[1], position[2]),
            orientation,
            TWIST_AXIS,
            FRICTION,
        ) else {
            return;
        };
        if ragdoll.add_to(&mut self.world).is_err() {
            return;
        }
        ragdoll.release(&mut self.world, velocity, Vec3::ZERO);

        let bones: Vec<Bone> = definition
            .nodes()
            .iter()
            .map(|node| Bone {
                node: node.name.clone(),
                radius: node.capsule_radius,
                half_length: node.capsule_half_length,
            })
            .collect();
        let current = ragdoll.snapshot(&self.world, self.tick);
        self.ragdolls.push(RagdollEntry {
            entity: request.entity,
            ragdoll,
            bones,
            previous: None,
            current,
            age: 0,
            rest_ticks: 0,
            asleep_ticks: 0,
        });
    }

    /// 推进一个 tick：刷新碰撞盒 → 跑物理 → 发布姿态 → 回收。
    fn step(&mut self, host: &dyn Host) {
        if self.ragdolls.is_empty() {
            return;
        }
        self.refresh_collision(host);
        let _ = self.world.step(TICK);
        self.tick += 1;
        self.publish();
        self.recycle();
    }

    /// 把世界里与布娃娃相关的方块碰撞盒抓一次，喂给物理内核。
    ///
    /// 每 tick 抓一次而不是每个子步抓：物理内核的碰撞接口是 `&self`，没法在推进
    /// 过程中改世界；查询盒按"刚体位置 ±（包围半径 + 余量 + 速度×dt）"取，
    /// 一次覆盖所有可能的接触。
    ///
    /// 按布娃娃逐个查询，而不是把所有刚体并成一个巨盒：巨盒一旦横跨太远就会被
    /// Horizon 拒掉（"over about a million blocks"），而逐具查询天然不会超限。
    /// 逐具查询可能重复拿到同一个方块盒，所以这里按盒子的坐标去重。
    fn refresh_collision(&mut self, host: &dyn Host) {
        let Some(level) = self.level else {
            return;
        };
        self.material_age += 1;
        if self.material_age >= MATERIAL_CACHE_TICKS {
            self.material_age = 0;
            self.materials.clear();
        }

        let mut colliders: Vec<BlockCollider> = Vec::new();
        let mut seen: HashSet<[u64; 6]> = HashSet::new();
        for entry in &self.ragdolls {
            let Some(bounds) = query_bounds(entry, &self.world) else {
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
            collision_boxes(
                host,
                level,
                box_array,
                &mut colliders,
                &mut seen,
                &mut self.materials,
            );
        }
        if let Ok(mut snapshot) = self.snapshot.lock() {
            snapshot.colliders = colliders;
        }
    }

    /// 把当前姿态写进跨线程的快照里，供渲染插值。
    fn publish(&mut self) {
        for entry in &mut self.ragdolls {
            let snapshot = entry.ragdoll.snapshot(&self.world, self.tick);
            entry.previous = Some(std::mem::replace(&mut entry.current, snapshot));
            state::put_pose(
                entry.entity,
                PoseFrame {
                    bones: entry.bones.clone(),
                    previous: entry.previous.clone(),
                    current: entry.current.clone(),
                },
            );
        }
    }

    /// 生命周期：静止 → 休眠 → 摘掉。
    fn recycle(&mut self) {
        let mut expired: Vec<u32> = Vec::new();
        for entry in &mut self.ragdolls {
            entry.age += 1;
            let at_rest = entry
                .ragdoll
                .is_at_rest(&self.world, REST_LINEAR_EPS, REST_ANGULAR_EPS);
            if at_rest {
                entry.rest_ticks += 1;
            } else {
                entry.rest_ticks = 0;
            }
            if entry.rest_ticks >= REST_TICKS_TO_SLEEP && !entry.ragdoll.is_asleep(&self.world) {
                entry.ragdoll.sleep(&mut self.world);
            }
            if entry.ragdoll.is_asleep(&self.world) {
                entry.asleep_ticks += 1;
            }
            if entry.asleep_ticks >= TICKS_TO_REMOVE || entry.age >= MAX_LIFETIME_TICKS {
                expired.push(entry.entity);
            }
        }
        for entity in expired {
            self.remove(entity);
        }
    }

    /// 把一具布娃娃从物理世界里摘掉（刚体与关节都要摘，否则它还在参与求解）。
    fn remove(&mut self, entity: u32) {
        let Some(index) = self
            .ragdolls
            .iter()
            .position(|entry| entry.entity == entity)
        else {
            return;
        };
        let mut entry = self.ragdolls.remove(index);
        let _ = entry.ragdoll.remove_from(&mut self.world);
        state::remove_pose(entity);
    }

    /// 摘掉最早的那具（布娃娃数量超上限时）。
    fn remove_oldest(&mut self) {
        let Some(entity) = self.ragdolls.first().map(|entry| entry.entity) else {
            return;
        };
        self.remove(entity);
    }
}

/// 客户端 tick：生成待产的布娃娃、推进物理、刷新碰撞盒、回收。
pub fn client_tick_pre(host: &mut dyn ClientHost) {
    // 句柄方法要的是 `&dyn Host`；`ClientHost` 是它的子 trait，向上一跳即可。
    let host: &dyn ClientHost = &*host;
    let host: &dyn Host = host;
    let pending = state::take_pending();
    SIM.with(|cell| {
        let mut sim = cell.borrow_mut();
        for request in pending {
            sim.spawn(host, request);
        }
        sim.step(host);
    });
}

/// 取布娃娃拓扑：玩家用 6 段那套（`player6`），其它生物用 11 段的通用人形。
fn topology(player: bool) -> Option<RagdollDefinition> {
    let text = if player {
        data::PLAYER6_JSON
    } else {
        data::HUMANOID_JSON
    };
    RagdollJson::read(text).ok()
}

/// 一具布娃娃的查询盒：所有刚体位置 ±（包围半径 + 余量 + 速度×dt）。
fn query_bounds(entry: &RagdollEntry, world: &PhysicsWorld) -> Option<Aabb> {
    let mut min = Vec3::new(f64::MAX, f64::MAX, f64::MAX);
    let mut max = Vec3::new(f64::MIN, f64::MIN, f64::MIN);
    let mut any = false;
    for body in entry.ragdoll.bodies(world) {
        any = true;
        let pad = body.shape().bounding_radius()
            + COLLISION_MARGIN
            + body.linear_velocity().length() * TICK;
        let position = body.position();
        min = min.min(position.sub(Vec3::new(pad, pad, pad)));
        max = max.max(position.add(Vec3::new(pad, pad, pad)));
    }
    if !any {
        return None;
    }
    Aabb::try_new(min, max).ok()
}

/// 抓一次世界空间里的方块碰撞盒，并给每个盒子配上表面材质。
///
/// 材质由方块所在格子的方块状态决定：冰、粘液块、蜂蜜块各有各的摩擦与回弹，
/// 其它方块用默认值。客户端没持有那一列时读不到方块状态，按默认材质处理。
///
/// `out` 里追加新盒子，`seen` 记下已经收过的盒子（逐具查询会重复拿到同一个方块，
/// 重复的碰撞盒会让求解器施加双倍冲量）。
fn collision_boxes(
    host: &dyn Host,
    level: mod_api::LevelRef,
    aabb: [f64; 6],
    out: &mut Vec<BlockCollider>,
    seen: &mut HashSet<[u64; 6]>,
    materials: &mut std::collections::HashMap<[i32; 3], SurfaceMaterial>,
) {
    let Some(boxes) = level.collision_boxes(host, aabb) else {
        return;
    };
    for bounds in boxes {
        if !seen.insert(box_key(bounds)) {
            continue;
        }
        let min = Vec3::new(bounds[0], bounds[1], bounds[2]);
        let max = Vec3::new(bounds[3], bounds[4], bounds[5]);
        let center = min.add(max).scale(0.5);
        let pos = [
            center.x.floor() as i32,
            center.y.floor() as i32,
            center.z.floor() as i32,
        ];
        let material = match materials.get(&pos) {
            Some(cached) => *cached,
            None => {
                let material = level
                    .block_state(host, pos)
                    .and_then(|state| host.block_state_string(state))
                    .map(|name| material_of(&name))
                    .unwrap_or(SurfaceMaterial::DEFAULT);
                materials.insert(pos, material);
                material
            }
        };
        out.push(BlockCollider::with_material(Aabb::new(min, max), material));
    }
}

/// 碰撞盒的哈希键：六个坐标的位模式。
fn box_key(bounds: [f64; 6]) -> [u64; 6] {
    [
        bounds[0].to_bits(),
        bounds[1].to_bits(),
        bounds[2].to_bits(),
        bounds[3].to_bits(),
        bounds[4].to_bits(),
        bounds[5].to_bits(),
    ]
}
