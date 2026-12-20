# WASM 自定义生物导航/移动模式切换（Issue #61，第一版）

给 WASM 模组一个服务端接口，在**地面导航**和**自动飞行导航**之间切换同一只存活
生物；不重建实体，不换 UUID、乘客、属性或持久化数据。按 issue 的验收顺序，第一版
只做这两种模式，骑乘接管模式留待之后。

## 新增接口

- Host import **2081** `Backend::mob_navigation_mode(mob) -> Option<MobNavigationMode>`：
  读取当前可切换的模式。`None` 表示过期/不可用/客户端/dragon，或该生物的
  navigator / move control 不是下面两种可切换组合之一（水生、两栖、自定义等）。
- Host import **2082** `BackendMut::mob_set_navigation_mode(mob, mode) -> bool`：
  切换为 `MobNavigationMode::Ground` 或 `MobNavigationMode::Flying`。
- Wire 枚举 `MobNavigationMode { Ground, Flying }`
  （`crates/horizon-mod-vocab/src/entity/mobs.rs`，经 `mod_api::MobNavigationMode`
  和向导导出；由 `gen-frozen-imports` 与新 contract 保持一致）。

## 语义

- `Ground`：普通 `PathNavigation`（`NavKind::Ground`）+ `MoveKind::Ground`；清掉飞行
  移动留下的 `no_gravity`，地面移动重新受重力。
- `Flying`：自动飞行 `NavKind::Flying` + 悬停 `MoveKind::Flying { max_turn: 20,
  hovers: true }`（同 allay 的飞行参数），`required_path_length = 48`
  （`FlyingPathNavigation.setRequiredPathLength(48)`）。
- 切换前会清空旧路径、`target_pos`、待执行路径、移动愿望（`Operation::Wait`）、
  移动速度与 `yya/zza`，所以两种模式不会同时驱动同一个实体。
- 已经是目标模式时不清理当前路径，直接返回 `true`。
- 只接受当前 `(Ground, Ground)` 或 `(Flying, Flying{..})` 组合的生物；过期/不可用、
  客户端、dragon、水生/两栖/自定义等其他组合返回 `false`（读取为 `None`）。导航正在
  借给骑乘中的控制乘客（`navigation_redirect`）时也返回 `false`，避免切换载具的路径。
- 引擎现有 `mob_move_to` / `mob_move_to_path` / `mob_stop` / `WasmGoal` 写动作在切换
  后按新模式工作：切到 `Flying` 后同一 `mob_move_to` 走飞行寻路。

## 验证

- `cargo check -p horizon-mod-vocab --lib`（Windows，Rust 1.100.1 GNU target）通过；
  `horizon-mod-api-gen::generate_wire_host` 生成的 host 与新 contract 的
  `generated_host_sha256`、1748+ 个 `source_sha256` 一致。
- `scripts/gen-frozen-imports.py`：1472 个冻结 import 保持顺序，总 import 2083。
- `scripts/gen-frozen-imports.py` / `scripts/check-abi-diff.py`：追加的 import 是
  additive，P1 ABI gate 通过（此前 PR #67 的 RenderPipeline/PipelineTexture 布局变更
  已在 main 的 `projected_ids` 声明）。
- 新增 `navigation_mode_switch_ground_flying_drops_the_old_path_and_can_be_reversed`
  单测（`native_mob_navigation.rs`，每日测试）：僵尸地面→飞行→地面，确认旧路径在两
  次切换后都清空，且 cod 被拒绝。
- 本机没有 iPad/Xcode 环境，未做 WASM `.hmod` 演示与真机验收；按 issue 的验收清单
  仍需后续在设备上补一次演示模组验证。

