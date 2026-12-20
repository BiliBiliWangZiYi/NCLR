# WASM 精准放置输入

适用于带有本补丁的 NCLR 和配套生成的 SDK。旧版 SDK 没有此接口。原有 `right_click_block` 签名不变。

在 `Hooks` 实现中监听 `placement_input`。下面的示例演示热键已按下时如何让活塞或发射器面向东。实际模组应先判断热键和物品。侦测器的朝向规则不同，使用预览结果判断。

```rust
fn placement_input(
    &self,
    host: &mut dyn mod_api::ClientHost,
    event: &mut mod_api::PlacementInputEvent<'_>,
) -> mod_api::Flow {
    let Some(_normal) = host.preview_placement(event.click.hand, *event.hit) else {
        return mod_api::Flow::Continue;
    };
    *event.rotation = Some([90.0, 0.0]);
    mod_api::Flow::Continue
}
```

- `event.click` 保存原始命中、玩家、手和物品。`event.hit` 可修改面、世界坐标命中点和 inside。目标锁定为当前准星方块。修改后的点须位于方块内且不超过交互距离，面须为单位轴向。无效修改回退原始输入。
- 返回 `Flow::Cancel` 可在预测序号分配、发包和另一只手处理之前终止。无监听器时沿用原版流程。
- `preview_placement` 对当前准星目标和指定手的原版 BlockItem 使用预测模拟世界。返回的 BlockState 可读取 facing、axis、half 等属性。预览使用真实朝向，不保证服务端允许放置。
- `rotation` 是放置上下文使用的玩家视角 [yaw, pitch]（度），不会旋转摄像机。只有单人集成服务器的房主支持。按请求序号、目标和手匹配，单次消费。远程连接忽略此字段，命中修改仍通过普通 UseItemOn 发出。

## 验证

在准备好的 Horizon 源码中运行 `cargo test -p horizon-client placement_requests_are_owner_bound_and_single_use`。配置 HORIZON_TEST_RESOURCES 后运行 `cargo test -p horizon-client placement_input_previews_vanilla_and_cancels_before_prediction -- --ignored`。

iOS 实机需验证活塞、侦测器和发射器的热键开关、反向放置、碰撞拒绝、冒险模式、数量、预测回滚和远程回退。旧版模组应继续使用原来的回调。
