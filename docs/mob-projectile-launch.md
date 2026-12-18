# 生物投射物预发射 hook（issue #56 第 2 项）

`mob_projectile_launch` 在**原版生物/AI 真正把一个投射物加入服务端世界之前**触发：
位于 `Game::launch_mob_projectile` 的最前面，早于分配实体 id、早于 LlamaSpit 等
生成粒子、早于 `Flame`/附魔的 `projectile_spawned` 效果，也早于旧的
`projectile_launch`（后者仍是投射物加入世界后的监听）。它是弓/弩箭的
`EntityShootBowEvent` 式预发射点，并覆盖所有经该入口的 AI 投射物（箭、雪球、
火球、凋灵头颅、潜影贝导弹、羊驼唾沫、女巫药水等）。

## Hook 声明

```rust
fn mob_projectile_launch(
    &self,
    host: &mut dyn ServerHost,
    event: &mut MobProjectileLaunchEvent<'_>,
) -> Flow
```

事件字段：

- `mob: Option<EntityRef>`：发射的生物（当投射物的 owner 仍是本层内的生物时）。
- `weapon: Option<&ItemStack>`：弓/弩射击的武器栈（来自箭的 `firedFromWeapon`）；其他
  投射物为 `None`。
- `projectile: &mut MobProjectile`：可编辑的快照，见下。
- `cancelled: bool`：设为 `true`（或返回 `Flow::Cancel`）取消本次发射。

`MobProjectile` 是新的导出的 Wire 类型（`client/mob_projectile.rs`）：

| 字段 | 含义 |
|---|---|
| `entity_type: String` | 投射物实体类型 id |
| `position: [f64;3]` | 初始位置（block） |
| `velocity: [f64;3]` | 初始速度（blocks/tick） |
| `yaw: f32`, `pitch: f32` | 初始旋转（度） |
| `fire_ticks: i32` | 剩余燃烧 tick；对箭读写 `ArrowState.fire_ticks`（凋灵骷髅/Flame 箭初始 2000） |
| `critical: bool` | 箭的 `isCritArrow`；生物三叉戟的 critical；其他类型忽略 |
| `base_damage: Option<f64>` | 箭的 `AbstractArrow.getBaseDamage`；`None` 保持原值 |
| `pierce_level: Option<u8>` | 箭的 `getPierceLevel`；`None` 保持原值 |

辅助方法：`MobProjectile::new(entity_type, position, velocity)` 构造默认快照，
`is_arrow()` 判断 arrow/trident 家族。

## 语义与边界

- **改动**：`position`/`velocity`/`yaw`/`pitch`/`fire_ticks` 对所有投射物生效；
  `critical`/`base_damage`/`pierce_level` 对箭（`critical` 对三叉戟也有效）。
  修改 `fire_ticks` 会同步箭的 `ArrowState`/共享 fire flag。位置变更同时把
  `previous` 设为同一位置，旋转同理，避免首帧插值跳变。
- **类型转换**：`entity_type` 改为 `minecraft:arrow`、`minecraft:trident`、
  `minecraft:snowball`、`minecraft:egg`、`minecraft:ender_pearl`、
  `minecraft:small_fireball`、`minecraft:fireball`、`minecraft:dragon_fireball`、
  `minecraft:llama_spit`、`minecraft:wind_charge`、
  `minecraft:breeze_wind_charge`、`minecraft:shulker_bullet`、
  `minecraft:wither_skull`、`minecraft:experience_bottle` 时转换整套 kind：
  arrow 家族重建干净 `ArrowState`（新箭默认伤害 2.0，除非 `base_damage` 指定），
  非 arrow 清除 arrow-only 状态；风弹/火球等设置其构造默认（`acceleration`、
  `no_deflect_ticks`、fire charge item）。未改动的自定义 `Thrown` 类型保留；
  改为未知/未支持类型被拒绝。
- **无效修改**：position/velocity/yaw/pitch 或 `base_damage` 含非有限值，或
  `base_damage < 0`，或 `entity_type` 改成不支持的类型，则**整个编辑被忽略**，原
  投射物仍正常发射；不会部分应用，也不会消耗随机/实体 id。
- **取消**：不增 `next_entity`、不加入 `creatures.projectiles`、不发送 spawn 粒子、
  不触发 `projectile_launch`。不修改的 listener 不改变原始随机/生成行为。
- **范围**：仅服务端 AI 路径（`MobEvent::Projectile`、`BowShot`、`CrossbowShot` 的
  箭）；`mob_bow_ammo`/`arrow_from_ammo` 与 `LivingGetProjectile` 的弹药替换发生在
  hook 之前（与 `EntityShootBowEvent` 看到已确定弹药一致）。**不触发**：
  玩家直接发射、命令/刷怪蛋/dispenser、投射物反弹重新入队，以及装填烟花火箭的
  弩（走 `launch_angled_rocket` 的独立 rocket 路径）。`CrossbowShot` 的普通箭仍覆盖。
- **追加同类多发**：本次为单投射物可编辑+取消的最小里程碑；需要额外箭时 listener 可
  取消原弹并自行生成（当前 `spawn_projectile_from_rotation` 的 arrow 支持仍是后续
  小项），或等后续列表式事件；本 hook 不提供 `projectiles: Vec` 批量返回。

## ABI / 兼容

- 新 hook 自动生成 **export** `Hooks::mob_projectile_launch`，追加在 contract
  exports 末尾（id 1024，exports 总数 1028；旧 export id 不变）。
- **imports 完全不变，仍为 2077 条**（frozen 1472 前缀不变）。`MobProjectile` 是
  新增导出 Wire 类型；`MobProjectileLaunchEvent` 是新借贷事件（不进入旧 payload
  投影）。Render/Arm 与其他旧 hook 的 ABI 不变。
- 新类型/方法/字段的 ABI gate：29 total / 29 additive / 0 undeclared breaking。
  旧 `.hmod` 不订阅新 hook，无需重编；新 `.hmod` 订阅该 hook 在不支持它的旧引擎上
  不会收到（未知/未订阅的旧 hook 处理沿用现有加载/调用检查规则）。
- `FROZEN_IMPORTS OK: 1472 frozen imports match contract prefix (of 2077 total)`；
  `check-media-abi.py` PASS。contract `generated_host_sha256` =
  `180e11ced43bc71379e77c2272d23794c0f68c0a77adfc3df7081da8e1058b95`。

## Windows 测试

`crates/horizon-client/src/game/mobs/creatures/mob_projectile_launch_tests.rs`
（`HORIZON_TEST_RESOURCES`）：

- `mob_projectile_launch_edits_an_arrow_before_it_is_added`：hook 在分配 id 前触发，
  `mob`/`weapon` 可见，修改全部箭字段后 `creatures.projectiles` 中的实际对象（kind、
  ArrowState fire/pierce/synced、position/previous、velocity、yaw/pitch）生效，
  且 hook 先于 `projectile_launch`。
- `mob_projectile_launch_changes_type_and_cancels_or_keeps_invalid_edits`：无操作
  listener 保留原箭；arrow→snowball 清 arrow 状态；snowball→arrow 重建 ArrowState
  并采用新 base_damage/critical/fire/pierce；无效类型与 NaN 速度整体忽略后原弹照常；
  cancel 不增 projectile 数量、不耗 entity id、不触发后置 `projectile_launch`。

实机 iOS/WASM 的 `.hmod` 绑定与游戏内手感仍未在 Windows 上验证；生成器已为
`Hooks::mob_projectile_launch` 生成 guest/wire 绑定，待目标设备验收。
