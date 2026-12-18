# Mod API：可寄生方块写入与 Bat 目标读写（issue #56）

本页记录为 MITE 风格生物机制新增的两个小型 host API。它们追加在
`2da1c007` 的 wire import 表末尾，不改变既有调用编号或旧模组的布局兼容路径。

## `BackendMut::level_set_infested(level, pos, infested) -> Result<bool, LevelWriteError>`

把 `pos` 处的方块在普通形态与原版可寄生形态之间转换，例如
`minecraft:stone` ↔ `minecraft:infested_stone`。`infested = true` 写入可寄生形态，
`false` 还原为普通形态。

- 仅接受原版 infest 白名单里的宿主方块（与 `MobEvent::Infest` 同一份
  `mobs::hostile::is_infested_host` 规则）；名称映射复用原版
  `minecraft:` ↔ `minecraft:infested_` 规则，并保留原有 block state properties。
- 写入经服务端方块写入路径（`NEIGHBORS | CLIENTS`），让客户端和邻接更新看到新状态；
  不是直接改存档字节。
- 非白名单/空气、已经处于目标形态、未加载或越界、写入被锁定时返回 `Ok(false)` 且不改变世界；
  level 句柄过期/不可用时返回 `LevelWriteError`，不会 panic。
- 触发寄生与破坏后生成的银鱼仍走引擎原版 `MobEvent::Infest` / infested 方块破坏逻辑；
  本 API 只提供脚本可控的写入入口。

## Bat 飞行目标

- `Backend::mob_bat_target(mob) -> Option<[i32; 3]>`：读取 Bat 的目标点；
  未设置过时返回 `None`。
- `BackendMut::mob_set_bat_target(mob, Option<[i32; 3]>) -> bool`：
  设置或传 `None` 清空 Bat 的 `extra.positions[0]` 目标。

两个调用都只对 `Species::Bat` 生效；其他生物、过期句柄或客户端侧调用返回 `false`/`None`。
坐标任一绝对值超过 2,000,000,000 时 setter 返回 `false` 并保留旧目标。
实现不修改 Bat 的 `pathfinder()`、不强行添加 `GoalSpec::Stroll`，也不改变原版 Bat 的
`customServerAiStep` 飞行逻辑；模组可以在自己的 tick 逻辑中读取/设置目标。

## ABI 与兼容性

当前 import 编号追加为：

| id | owner | method |
|---:|---|---|
| 2073 | `BlockEntityDrawContext` | `draw_local_player_arm`（issue #60） |
| 2074 | `BackendMut` | `level_set_infested` |
| 2075 | `Backend` | `mob_bat_target` |
| 2076 | `BackendMut` | `mob_set_bat_target` |

`abi/nclr-wire-contract.json` 含 2077 个 imports，旧的冻结前缀与
`legacy_abi1.json` 不变。引用新调用的 `.hmod` 需要匹配的 NCLR 版本；在不含新调用的旧构建上
会在链接/调用检查阶段被拒绝。

## 验证

- `cargo check -p horizon-mod-api`、`cargo check -p horizon-client --lib`、
  `cargo check -p horizon-client --tests` 通过。
- `level_set_infested_converts_whitelisted_hosts_and_rejects_others`：stone ↔
  infested_stone、重复/方向不匹配、dirt/空气、越界、还原；`1 passed`。
- `bat_target_reads_writes_and_refuses_other_species`：初始 None、set/get、超界保留旧值、
  清空 None、zombie 拒绝、过期句柄；`1 passed`。
- `horizon-mod-wasm --lib`、ABI gate、`check-media-abi.py` 与旧模组加载回归见仓库
  `docs/upstream-horizon-2da1c007.md`。

## 仍未覆盖 / 边界

- 完整 wasm 自定义 `Goal` / `GoalRegistrar` 协议、mob 攻击前的 projectile pre-launch/cancel
  hook、原版女巫选药替换、需要新核心逻辑的诅咒类药水不在本切片范围内，需单独设计。
- 粒子与随机附魔已有可用 API；mob 破块、自定义药水投射物、`projectile_launch` 修改箭等
  现有组合方式见 issue #56 的维护者回复。
- 未在真实设备/游戏中做银鱼钻入动画、Bat 飞行 AI 端到端验证；新增测试覆盖 API
  语义与底层状态写入。
