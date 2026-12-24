# WASM 出生点区块范围

给 WASM 模组一个两端（服务端与客户端）可读的 host call，直接返回主世界出生点区块
范围：出生点方块坐标、所在区块中心与半径。客户端的 HUD / 区块可视化不再需要只靠
服务端半部，也不需要客户端自己模拟 `spawn_chunk_radius` 规则。

## 新增接口

- Host import **2098** `Backend::level_spawn_chunk_range(level)
  -> Option<SpawnChunkRange>`。模组侧方法为 `level.spawn_chunk_range(host)`。
- 新 Wire 类型 `SpawnChunkRange`（`mod_api::SpawnChunkRange`）：
  - `spawn: [i32; 3]`：世界出生点的方块坐标，与 `level_respawn_data` 的 `pos` 一致。
  - `center: [i32; 2]`：包含出生点的区块坐标
    `[floor(spawn.x / 16), floor(spawn.z / 16)]`（负数使用欧几里得除法）。
  - `radius: i32`：出生点区块半径，优先读取游戏已注册的
    `spawn_chunk_radius` 规则（Int 值），未知时回退到原版默认值 `2`。

## 语义

- 仅主世界（`minecraft:overworld`）有出生点区块；其他维度返回 `None`。
- **逻辑服务端（含单机集成服务端线程）**：读取已加载主世界的世界出生点
  （`level.world_spawn`）；出生点尚未确定时返回 `None`。
- **客户端**：读取服务器发来的 `SetDefaultSpawnPosition` 包缓存的出生点，因此在
  单机世界和远程服务器上都能用（只要客户端已收到出生点包）；半径来自客户端当前
  已知的游戏规则，未知时为默认 `2`。
- 过期句柄、未加载 / 不可用维度、客户端尚未收到出生点包时返回 `None`。
- 本版本原版规则表中尚无 `spawn_chunk_radius` 规则，所以当前 `radius` 恒为 `2`；
  以后引擎注册该规则后无需改接口，返回值会自动跟随规则值。

## 示例

```rust
use mod_api::{Host, LevelRef};

fn draw_spawn_chunks(level: &LevelRef, host: &dyn Host) {
    let Some(range) = level.spawn_chunk_range(host) else {
        return;
    };
    let [cx, cz] = range.center;
    let r = range.radius.max(0);
    // 覆盖 [cx - r, cx + r] × [cz - r, cz + r] 的区块范围。
    let min_x = (cx - r) * 16;
    let min_z = (cz - r) * 16;
    let max_x = (cx + r + 1) * 16;
    let max_z = (cz + r + 1) * 16;
    draw_chunk_rectangle([min_x, min_z], [max_x, max_z], range.spawn);
}
```

## 验证

在准备好的引擎目录中运行：

```bash
cargo check -p horizon-mod-wasm --lib
cargo check -p horizon-client --lib --no-default-features
```

有测试资源时运行相关单测：

```bash
HORIZON_TEST_RESOURCES=/path/to/resources cargo test -p horizon-client spawn_chunk_range -- --ignored
cargo test -p horizon-client spawn_chunk_range_centres_negative_coordinates_euclideanly --no-default-features
```