# 第一人称持物时绘制原生玩家手臂（issue #60）

新版 `.hmod` 可以在 `render_hand` 事件里，让引擎在普通持物时额外绘制本地
玩家的**物理左/右原生第一人称手臂**。它与原版空手手臂使用同一套模型、
当前玩家皮肤、宽/窄手型（slim）、袖口、光照、摆动和装备位移。

## API

```rust
// crates/horizon-mod-vocab/src/client/first_person.rs
#[non_exhaustive]
pub enum ArmSide {
    Left,
    Right,
}

// BlockEntityDrawContext，追加在现有方法之后
fn draw_local_player_arm(&mut self, side: ArmSide, transform: PartTransform) -> bool;
```

`ArmSide` 是**物理左右**，不是主/副手：默认右手主手时 `Right` 是主手手位，
`main_hand_left` 设置开启后 `Left` 是主手手位。`PartTransform` 复用已有类型：
`translation` 单位为方块，`rotation` 为 pitch/yaw/roll 度，`scale` 为统一缩放。

```rust
use mod_api::{ArmSide, Flow, PartTransform, RenderHandEvent};

fn render_hand(&self, _host: &dyn mod_api::ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
    let mut transform = PartTransform::IDENTITY;
    transform.translation = [0.0, 0.04, -0.02];
    transform.rotation = [0.0, 0.0, -8.0];
    if !event.draw.draw_local_player_arm(ArmSide::Right, transform) {
        // 拒绝：仍可按旧方式只动画/绘制物品。
    }
    Flow::Continue
}
```

## 空间与姿态

- `transform` 围绕该手臂自己的原版姿态，在 `draw` 的起始手部视图中生效，即
  **手部摆动（sway）之后、该事件整手 `render.translation/rotation/scale` 之前**。
- 不自动叠加 `render.arm`、`render.item` 或整手的 `render` 姿态；它们只移动
  原版默认几何。要与整手/物品动画一起动，模组应把相同的偏移/旋转合入传给本调用的
  `transform`。左右臂独立，可各自传入变换；`render.item` 仍只控制物品。
- 匹配的摆动/装备位移来自该**物理侧对应的手位**：
  `player_arm_pose(left, equip_displacement(height, scale), attack)`。
  手臂按请求顺序（`Left` 再 `Right`）追加在原版手部绘制之后，加入手部顶点流，
  标记为无物品 id 的手部 run，并进入同一个 `RenderArmEvent` 管线。

## 返回值与拒绝条件

`true` 表示本次请求已被当前帧的 hand 绘制接收，将尝试绘制；最终仍可能被
`RenderArmEvent` 取消（取消时模组自绘保留、默认手臂省略）。`false` 表示没有接收，
调用方应回退到只动画物品/自绘几何。以下情况为 `false` 且不改变几何：

- 不在 `RenderHandEvent` 的 `draw` 内（如 block entity submit 的 draw）；
- `translation`/`rotation` 任一坐标或 `scale` 非有限，或 `scale <= 0`；
- 同一帧同一物理侧已经请求；同一事件内重复请求；跨主/副手事件先到先得；
- 当前路径本来就会画该侧：空主手的默认手臂、持地图时地图自带的 `map_arm_poses`；
- 不可见玩家、该物理侧手位被隐藏（如拉弓隐藏副手、F1/HUD 隐藏）、
  legacy block 隐藏副手、没有 native window 的本地玩家、没有手臂皮肤或宽/窄手臂模型；
- 由持有地图的帧统一拒绝显式手臂，保持地图手臂数量/姿态完全不变。

`RenderArmEvent` 也会看到显式请求的手臂（`left=true/false` 对应物理侧）。它的
取消只省略默认手臂网格，不删除模组自己画进事件的顶点。

## ABI 与旧模组兼容

- 新 host call 自动生成 key：
  `BlockEntityDrawContext::draw_local_player_arm`；
  **追加 import id = 2073**，现有 0..2072（含 frozen 0..1471 及
  TradeCycling 的 2071/2072）全部不变；contract 现为 **2074** 条 imports。
- `ArmSide` 是新的 Wire 枚举，经 `exports/first_person.rs` 导出；
  不修改 `RenderHandEvent` v2 的 payload、`Hand` 枚举或 legacy payload 投影。
- 旧 `.hmod` 不导入 2073，链接/加载与行为不变。新 `.hmod` 若直接导入
  2073，在**没有此 call 的旧 NCLR** 上会在链接/调用检查阶段被拒绝：
  `bool` 是请求接受结果，不是链接期能力检测。需要同时支持旧版的模组应提供
  不引用新 call 的 legacy 构建（或按版本选择构建）；可选 import stub 不在
  本次最小实现范围内。

## 验证

`crates/horizon-client/src/game/modding/native_local_player_arm_tests.rs` 的
Game-level 测试（Windows、需要 `HORIZON_TEST_RESOURCES`）：

- `a_requested_arm_uses_the_local_skin_and_adds_a_new_hand_run`：普通持物时
  请求 Right，真实 `Game::hand_geometry` 把原版物品几何保持为前缀，追加使用当前
  皮肤/宽窄手型 rect 的新手部 run，旧空手路径不变；
- `left_and_right_arms_are_independent_and_both_can_be_requested`：左右独立、
  同帧请求两臂、主副手事件去重、`main_hand_left` 物理侧映射；
- `arm_transform_is_validated_around_the_arm_pose_and_not_the_hand_pose`：
  NaN/无穷/scale≤0 拒绝且不占槽，同事件 first-wins，平移/旋转/缩放只影响该臂，
  整手/物品 pose 不移动已请求手臂，`RenderArmEvent` 取消；
- `arm_requests_are_refused_for_a_map_invisible_player_and_hidden_hand`：
  地图、隐身、拉弓隐藏副手、F1 隐藏整手的拒绝与无重复几何。

`native_block_entity_draw::tests::a_render_hand_draw_accepts_one_valid_arm_request_per_physical_side`
覆盖请求槽单元语义（非 hand 上下文、非法变换、blocked 侧、重复、取走即结束）。
实机 iOS/WASM 输入与视觉验收仍需目标设备验证；本轮只覆盖 Windows 主机测试。
