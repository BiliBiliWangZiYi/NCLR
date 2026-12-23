# WASM 灵活放置输入

合并版的 `preview_placement_at` 使用 import **2093**。用 #78 预览版（2091）构建的模组需要使用新 SDK 重新编译。

适用于带有此补丁的 NCLR 和配套生成的 SDK。原有 `right_click_block` 与 `placement_input` 签名不变。

`placement_input` 的目标锁定在当前准星方块。灵活放置还需要改变被点击的方块坐标（相邻、偏移或斜向放置），所以新增 `placement_target_input` hook 和 `preview_placement_at` 只读预览。

```rust
fn placement_target_input(
    &self,
    host: &mut dyn mod_api::ClientHost,
    event: &mut mod_api::PlacementTargetInputEvent<'_>,
) -> mod_api::Flow {
    // 示例：把点击目标平移到东侧相邻方块，命中点与目标一起移动。
    let (mut target, mut hit) = (*event.target, *event.hit);
    target.x += 1;
    hit.point[0] += 1.0;
    if host.preview_placement_at(event.click.hand, target, hit).is_some() {
        *event.target = target;
        *event.hit = hit;
    }
    mod_api::Flow::Continue
}
```

- `event.click` 保存原始点击、玩家、手和物品。`event.target` 初始为 `event.click.pos`，`event.hit` 可修改面、世界坐标命中点和 inside。
- 两个 hook 可只监听一个；同时监听时先执行 `placement_input`，再执行 `placement_target_input`。`placement_input` 的无效修改按原规则回退；`placement_target_input` 的最终结果无效时整次放置回退原始点击。
- 修改后的 `target` 必须是已加载、在世界高度和世界边界内的方块，`hit.point` 必须位于该方块内，`hit.face` 必须为单位轴向，且命中点在交互距离内。
- 返回 `Flow::Cancel` 可在预测序号分配、发包和另一只手处理之前终止。无监听器时沿用原版流程，不构建快照。
- `preview_placement_at(hand, pos, hit)` 对指定 `pos` 和 `hit` 预览当前手持原版 BlockItem 的正常放置结果（包括 facing、axis、half 等属性），使用真实玩家朝向，不修改世界、物品或玩家朝向。目标未加载、超出高度/边界/交互距离或预览失败时返回 `None`。
- `rotation` 仍是放置上下文使用的玩家视角 [yaw, pitch]（度），不会旋转摄像机，只有单人集成服务器的房主支持。远程连接忽略 `rotation`；`target`、`hit` 的修改通过普通 `UseItemOn` 发出，服务端校验继续生效。

## 验证

在准备好的 Horizon 源码中运行：

```bash
cargo test -p horizon-client placement_requests_are_owner_bound_and_single_use
HORIZON_TEST_RESOURCES=/path/to/resources \
  cargo test -p horizon-client placement_target_input_moves_the_place_to_another_loaded_block_in_reach -- --ignored
HORIZON_TEST_RESOURCES=/path/to/resources \
  cargo test -p horizon-client placement_input_previews_vanilla_and_cancels_before_prediction -- --ignored
```

iOS 实机需验证相邻/偏移放置、不可达或未加载目标回退、预测与最终方块状态一致、远程原版服务器行为及旧版模组兼容。
