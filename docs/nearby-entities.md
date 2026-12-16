# 客户端附近实体 API（`NearbyEntity`）

对应引擎补丁：`patches/0073-nclr-nearby-entities.patch`（NCLR issue #49 之后，作为 PR #50 的正确替代方案）。

## 为什么不是直接合入 PR #50

PR #50 只尝试把 vendor 的 `0025-nearby-wire-contract.patch` 加进 NCLR 的 vendor series；该文件后已随 PR #51 删除。该补丁有两个前提在 NCLR 不成立：

- NCLR 的 `abi/nclr-wire-contract.json` 由后面的 top-level `0022-legacy-wire-abi1.patch` 才创建，而 vendor series 在此之前应用，因此 0025 会以 `abi/nclr-wire-contract.json: No such file or directory` 失败。
- 0025 是 NclRf `0024-nearby-entities`（以及 NclRf `0023-player-food-sync` 的 notes 改动）之后按 NclRf 源码状态计算的契约重冻结；NCLR 不含 `NearbyEntity`/`client_entities_in_range` 源码，且 NCLR 的 wire contract 在 0022/0023/0045/0062 之后已经形成自己的哈希与 import 布局。即使改变应用顺序，它的预计算哈希也无法通过 NCLR 的 `wire_guard`。

正确做法是把**功能本身**移植到 NCLR，并按 NCLR 当前源码重新冻结契约：这就是 `0073-nclr-nearby-entities.patch` 所做的工作。它应用在 0072 之后；PR #50 已关闭并由本补丁取代。若仍希望保留 PR #50 的一行 series 修改，则需要把 NclRf 源码、notes 改动、NCLR 自有 ABI 重冻结全部纳入，并接受它不再是原来的一行补丁。

## API

```rust
pub struct NearbyEntity {
    pub id: u32,
    pub kind: String,
    pub position: [f64; 3],
    pub distance: f32,
}
```

`ClientViewClientHost`（客户端 host 能力）新增：

```rust
fn client_entities_in_range(
    &self,
    level: LevelRef,
    origin: [f64; 3],
    radius: f64,
    limit: u32,
) -> Vec<NearbyEntity>;
```

语义：

- 只读地返回**服务器已跟踪并发送给当前客户端**、且在当前显示 level 内、位于 `origin` 周围 `radius` 格内的实体；按 `distance` 从近到远排序。
- `limit` 会被限制在 256 以内（`MAX_NEARBY`）；`radius` 最大按 512 格计算；`radius` 非有限值或 `<= 0` 时返回空列表。
- 窗口自己的玩家不在结果中（服务器不把自己跟踪给自己；本地玩家请用 `local_player`）。
- 不携带 NBT、背包或生命值，不可写回；未登录、level 不同或没有客户端世界时返回空列表。
- 返回实体只包含 `id`、类型 id、位置和距离；这是客户端本来就用于自身渲染的信息。反雷达需求可按模组 id 拒绝模组，与其他模组能力一致。

## ABI 与集成

- 新 host 调用 `ClientHost.client_entities_in_range` 追加为 **import id 1471**（在 1468 `fake_player_shown`、1469 `player_food_rules`、1470 `player_set_food_rules` 之后），旧 import 0..1470 不变。
- 新 wire 类型 `NearbyEntity` 是纯追加；`MOD_ABI` 仍为 1，`legacy_abi1.json` 未改动；旧模组按 ABI 1 兼容策略加载。
- `horizon-world`、`PlayerFood`、`HealthInputs` 等已有类型不变；新模组需要包含 `NearbyEntity`/`client_entities_in_range` 的 SDK 重新编译。
- 引擎实现把原有的 `native_client_tracked`/`client_entities_in` 暴露给同模块，并在 `native_world_columns.rs` 中增加带边界限制的查询；不写回任何服务端状态。

## 限制

- 仅客户端 API；服务端模组没有对应的“附近实体”读取。
- 返回当前客户端已同步的实体，不额外请求服务器；未加载/未跟踪的实体不会出现。
- 不提供旋转/朝向数据（minimap 的旋转显示不属于本补丁）。
- 与 NCLR 其他引擎补丁一样，需要重新构建引擎/启动器后生效。
