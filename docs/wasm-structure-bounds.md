# WASM 结构完整包围盒

给 WASM 模组一个服务端 host call：读取当前已加载区块中指定结构的每个结构起点，
同时返回起点包围盒与各拼图片（piece）放置后的包围盒，用于绘制完整结构范围，
不再只能画起点区块范围框。

## 新增接口

- Host import **2097** `Backend::level_loaded_structure_bounds(level, structure)
  -> Option<Vec<StructureStartBounds>>`。模组侧方法为
  `level.loaded_structure_bounds(host, structure)`。
- 新 Wire 类型 `StructureStartBounds`（`mod_api::StructureStartBounds`）：
  - `structure: String`：结构注册名（`#tag` 选择器会展开成匹配集合中的实际名字）。
  - `chunk: [i32; 2]`：拥有该起点的区块坐标。
  - `bounds: [i32; 6]`：结构起点包围盒，和存档 `BB` 一样是闭区间
    `[min_x, min_y, min_z, max_x, max_y, max_z]`。会随地形调整的结构（`terrain_adaptation`
    非 `none`）包含原版 12 格的膨胀范围。
  - `piece_bounds: Vec<[i32; 6]>`：每个拼图片**放置后**的包围盒
    （`StructurePiece.getBoundingBox`），顺序与起点内的拼图片顺序一致。像沉船这类
    会下沉的 legacy 拼图片可以伸出起点的 `bounds` 之外。

## 语义

- 只读当前已加载（resident）的区块数据：不搜索区块生成器、不加载新块，适合在 WASM
  hook 的 tick 预算内调用。
- 与 `level_loaded_structure_starts` 使用同一套结构选择器解析：接受完整注册名
  （`minecraft:shipwreck`）或 `#` 标签（`#minecraft:village`）；未知结构返回 `Some`
  空列表（不是 `None`）。
- 服务端语义：逻辑服务端（含单机集成服务端线程）上的已加载维度返回 `Some`，
  过期句柄、未加载的维度返回 `None`。
- 客户端语义：`None`（和现有 `level_loaded_structure_starts` 一致，结构起点是服务端数据）。

## 示例

```rust
use mod_api::{Host, LevelRef};

fn draw_shipwreck_boxes(level: &LevelRef, host: &dyn Host) {
    let Some(starts) = level.loaded_structure_bounds(host, "minecraft:shipwreck") else {
        return;
    };
    for start in starts {
        let [x0, y0, z0, x1, y1, z1] = start.bounds;
        draw_box([x0, y0, z0], [x1, y1, z1]);
        for piece in &start.piece_bounds {
            let [px0, py0, pz0, px1, py1, pz1] = *piece;
            draw_box([px0, py0, pz0], [px1, py1, pz1]);
        }
    }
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
HORIZON_TEST_RESOURCES=/path/to/resources cargo test -p horizon-client loaded_structure_bounds -- --ignored
```