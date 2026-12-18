# wasm 自定义 mob Goal（Issue #56，第一版核心子集）

本分支提供让 wasm 模组声明并运行自定义 mob AI Goal 的 append-only 扩展。它不改
native `Goal` trait 的 ABI：引擎为匹配的生物挂一个 native `WasmMobGoal` 适配器，
复用现有 `ModGoal` / `GoalSelector` / `GoalCx` 调度，在生命周期节点回调 guest。

## 新增接口

- host import **2077** `Registrar::attach_wasm_goal(entity, kind, priority, target, flags, every_tick, interruptable, name)`：
  只接受 wasm 模组注册；声明按 `(entity, kind)` 保存。`entity` 必须带命名空间。
- export hook **299241672** `Hooks::wasm_mob_goal`：服务端回调，带 `kind`、`instance`、
  `op`、`MobRef`、只读 `Host`；只有注册该 kind 的模组会被调用。
- 生命周期操作 `WasmGoalOp { CanUse, CanContinue, Start, Stop, Tick }`。
- guest trait `WasmGoal`（flags/name/requires_update_every_tick/is_interruptable、
  can_use/can_continue/start/stop/tick），逐实例状态以 `(kind, instance)` 保存；
  提供 `WasmGoalCx` 读视图与 `WasmGoalAnswer { value, writes }`。
- 排队写动作 `WasmGoalWrite { MoveTo, MoveToPath, StopNavigation, LookAt, SetTarget,
  Jump, SetDeltaMovement, AddDeltaMovement }`；callback 返回后按顺序经现有
  `GoalContext` 应用。`WasmGoalCx` 的写输入会做有限值/速度校验，无效输入不排队。
- 模组 ergonomic 入口：`Registrar` 的 wasm helper `wasm_goal::<P>()`（游客端），以及
  `mod_api::dispatch_registered_wasm_goal`。

## 集成方式

- `crates/horizon-mod-vocab/src/entity/goals.rs`：新增 Wire 类型、guest trait/registry、
  dispatcher；`Registrar` 增加 `WasmGoalsRegistrar` supertrait。
- `crates/horizon-client/src/mobs/part_goals.rs`：`WasmMobGoal` 实现 native
  `mod_api::Goal`，构造 Mob 时按已安装声明挂进 `ai.goals` / `ai.targets`。
- `crates/horizon-client/src/game/native_hooks/wasm_mob_goal.rs`：native hook 接线。
- `crates/horizon-mod-api-gen/src/wire/host.rs`：只精确重写 `WasmMod` / `WasmHandler`
  两个内部类型，避免把新 Wire 类型误改成 `crate::Wasm*`。
- 旧 native `Goal` / `EntityPart` 路径不变；旧 wasm 模组不注册即不受影响。

## ABI

当前合并树的 contract：**2078 imports**（末尾 2077 `Registrar::attach_wasm_goal`）、
**1029 exports**（原有 1028 条目含 1024 `Hooks::mob_projectile_launch`，再追加
299241672 `Hooks::wasm_mob_goal`）。既有 import 0..2076、export 0..1024 编号不动；
`legacy_abi1.json` 不变。`generated_host_sha256` 已按合并后的 host 生成结果刷新。

## 验证

- 外部 macOS 验证（独立 prepared-engine，基于相同 WIP + fix）：`cargo check
  -p horizon-mod-vocab -p horizon-mod-api -p horizon-client --lib` exit 0；
  vocab `wasm_goal` **3 passed**；api `wasm_goal` **1 passed**；
  `horizon-mod-wasm --lib` **152 passed / 0 failed / 13 ignored**。
- 本地合并前/后：`cargo check -p horizon-mod-api --lib`（含契约/generator gate）通过；
  最终合并 prehook+arrow+Goal 后 `cargo check -p horizon-client --lib` 通过（7m18s）；
  FROZEN_IMPORTS、media ABI 通过。
- 已包含 generator host-boundary 修复（`WasmMobGoalEvent` 等不再被错误替换为
  `crate::...`）、旧 `CaptureRegistrar` 测试桩补齐、`HandRender` 测试初始化补齐，
  以及一个真实生命周期/跨回调状态测试。

## 已知限制（第一版）

- 只在服务端运行，不提供 wasm `EntityPart`；不实现 wasm `BehaviorRegistrar`/brain behavior。
- `flags/name/requires_update_every_tick/is_interruptable` 在注册时取 `Default`
  prototype；每实例状态懒创建且不持久化、无显式 Drop/卸载清理，随模块生命周期存在。
- `WasmGoalCx::delta_movement()` 回调内以零为起点，只反映本回调此前已排队的
  set/add（暂无通用 Host velocity 读取；文档措辞以此为准）。
- 写操作是 callback 后按序排队应用，`set_target`/移动返回入队接受而非引擎最终成功；
  未返回 random stream，target goal 语义仅复用 selector 选择。
- client Game-level 真实 mob AI 行为测试仍未在本地资源环境跑过；外部验证覆盖
  API/client lib 编译、guest/vocab dispatcher 单测与 wasm runtime lib 测试。
