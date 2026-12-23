# WASM 生物带进度破坏方块

给 WASM 模组两个服务端 host call：让一只存活生物按自己的挖掘速度逐 tick
破坏指定位置的方块，破坏过程中向附近玩家发送裂纹进度，进度满 1 时才真正移除
方块。

## 新增接口

- Host import **2091** `BackendMut::mob_break_block(mob, pos, drop) -> bool`：
  让 `mob` 开始（或继续）破坏 `pos` 处的方块；`drop` 表示完成时是否掉落物品。
  模组侧方法为 `mob.break_block(host, pos, drop)`。
- Host import **2092** `BackendMut::mob_stop_breaking_block(mob) -> bool`：
  停止 `mob` 当前的破块任务并清除裂纹。模组侧方法为
  `mob.stop_breaking_block(host)`。

## 语义

- 每个服务端生物 tick 对任务方块累加一次挖掘进度。单 tick 进度来自方块的
  `BlockBehaviour.getDestroyProgress`：方块硬度、生物主手工具对该方块的挖掘
  速度与是否满足掉落工具要求（工具速度缺省为 1），生物不在地面时除以 5；
  硬度为 0 的方块一 tick 完成。生物不移动，不暂停 AI，主手工具不掉耐久。
- 进度在 0 到 1 之间时，按 `(progress * 10) as i32` 取 0..=9 的裂纹阶段，阶段
  变化时通过与玩家挖掘相同的 `ServerLevel.destroyBlockProgress` 发给 32 格内
  的玩家。
- 进度达到 1 时先清除裂纹，再走游戏原有的 `MobEvent::BreakBlock`：触发
  `LivingDestroyBlockEvent`（可取消）、破坏粒子与音效，`drop` 为真时正常掉落
  物品。
- 任务持续期间每 tick 重新检查：生物必须仍存活且未被移除、脚到方块中心
  不超过 6 格、方块状态未变、方块不是空气且硬度有限且不小于 0、允许
  mob griefing（`EntityMobGriefingEvent`）且 `canEntityDestroy` 通过。任一
  条件失效则取消任务并清除裂纹。
- 同一生物对同一位置重复调用保持已有进度并更新 `drop`；换一个位置会先取消
  旧任务再开新任务。
- 以下情况返回 `false`：非逻辑服务端（客户端）、过期句柄、不是生物、生物
  死亡或已被移除、超出 6 格、目标是空气、方块不可破坏、实体破坏规则拒绝或方块状态不合法。`mob_stop_breaking_block` 仅在实际停下任务时返回 `true`。
- 切换世界（`finish_open_world`）会清空所有进行中的任务。

## 验证

在准备好的引擎目录中运行以下测试，检查破坏进度、裂纹、完成和中途取消。

```bash
HORIZON_TEST_RESOURCES=/path/to/resources cargo test -p horizon-client breaks_with_progress_and_only_removes_when_done -- --ignored
```
