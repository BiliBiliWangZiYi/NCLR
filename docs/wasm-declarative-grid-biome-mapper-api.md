# WASM 声明式网格群系映射器（`grid_fields`）

WASM 模组此前不能注册自定义 `BiomeMapperType`（`DimensionsRegistrar::add_biome_mapper_type` 直接 panic），因此无法用自定义群系源复刻《Desiderio: The False Cure》等模组按固定网格周期性生成麦田群系的行为。本接口提供一个可在 WASM 模组中注册、由 worldgen worker 原生执行的声明式群系映射器类型，通过已有的 mapped biome source 数据包格式使用，不回调 guest。

## 新增接口

```rust
impl Host {
    pub fn register_declarative_biome_mapper(&self, name: &str, kind: &str) -> bool;
}
```

- `name`：非 `minecraft:` 命名空间 id，例如 `desiderio:fields`；运行期重复注册、空 id、缺少命名空间或启动期已注册的 id 返回 `false`。
- `kind`：当前支持 `"grid_fields"`。
- 应在打开使用该映射器的世界前注册（例如 `server_tick` 首次执行时）。映射器配置在世界加载时由 worldgen worker 解码，不进入 guest。

## `grid_fields` 配置

映射器配置放在 mapped biome source 的 `config` 对象中：

```json
{
  "field_biome": "desiderio:wheat_field",
  "cell_size": 640,
  "radius": 96,
  "jitter": 160
}
```

- `field_biome`：必填，非空群系 id；落入田地范围内时返回该群系，范围外保留 `base` 群系源的群系。
- `cell_size`：可选，默认 `640`，范围 `16..=1048576`，单位为方块。
- `radius`：可选，默认 `96`，范围 `1..=cell_size / 2`，圆形田地半径。
- `jitter`：可选，默认 `160`，范围 `0..=cell_size / 2`，每格中心的确定性抖动幅度。

定位算法与《Desiderio》原版 `FieldLayout` 一致（默认值即 `CELL_SIZE=640`、`RADIUS=96`、`JITTER=160`）：

- 格子坐标：`floorDiv(block + cell_size / 2, cell_size)`。
- 包含原点的格子 `(0, 0)` 始终是田地，中心固定在世界原点。
- 其他格子的中心为 `(cx * cell_size + jitter(hash), cz * cell_size + jitter(hash >>> 32))`，抖动使用原版确定性哈希与 `floorMod` 取值。
- 田地判定为 `dx² + dz² <= radius²`；坐标为 quart 坐标乘以 4 得到的方块坐标。
- 若 `base` 已经返回 `field_biome`，映射器不再重复追加。

## 数据包示例

在维度或群系源 JSON 中把原来的自定义群系源改成 mapped biome source：

```json
{
  "type": "desiderio:fields",
  "base": {
    "type": "minecraft:fixed",
    "biome": "desiderio:taiga"
  },
  "config": {
    "field_biome": "desiderio:wheat_field",
    "cell_size": 640,
    "radius": 96,
    "jitter": 160
  }
}
```

该格式与已有的 native mapper 一致：`type` 为注册的映射器 id，`base` 为被映射的群系源，`config` 为映射器配置对象。`field_biome` 必须存在于当前世界的群系注册表中，否则世界加载会报错并拒绝打开。

## 行为边界

- 映射器在 worldgen worker 线程无状态执行，种子不参与 `grid_fields` 的田地布局（与原版 `FieldLayout` 一致）。
- 仅处理水平坐标；所有高度使用同一个田地判定。
- 不包含原版 `HomemHouseFeature` / `WheatFillFeature` 的结构模板放置或麦田填充逻辑，那些仍需数据包特征与后续接口配合。

## 验证

```bash
cargo check -p horizon-mod-vocab --lib --offline
cargo check -p horizon-mod-api --lib --offline
cargo check -p horizon-client --lib --no-default-features --offline
cargo test -p horizon-world --lib worldgen::declarative_biome_mappers --offline
cargo test -p horizon-world --lib worldgen::mod_biome_sources::tests::a_runtime_mapper_type_binds_without_native_installation --offline
python3 scripts/test-wasm-std.py --prepare-only
```

前三项编译检查均通过（仅有仓库既有无关 warning），两项 worldgen 单测共 4 个测试通过（`grid_fields` 定位/默认值/非法配置，以及运行期映射器注册与绑定），`--prepare-only` 确认新 overlay 补丁可以正向应用并反向核对。新增 wire 导入编号 `2119`（`Host::register_declarative_biome_mapper`），并同步 `abi/nclr-wire-contract.json` 的源码哈希、生成 host 哈希与 imports 列表（2120 个导入）。
