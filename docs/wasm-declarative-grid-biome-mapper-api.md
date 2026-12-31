# WASM 声明式网格群系映射器（`grid_fields`）

WASM 模组此前不能注册自定义 `BiomeMapperType`（`DimensionsRegistrar::add_biome_mapper_type` 直接 panic），因此无法用自定义群系源复刻《Desiderio: The False Cure》等模组按固定网格周期性生成麦田群系的行为。本接口提供一个可在 WASM 模组中注册、由 worldgen worker 原生执行的声明式群系映射器类型，通过已有的 mapped biome source 数据包格式使用，不回调 guest。

## 新增接口

```rust
impl Host {
    pub fn register_declarative_biome_mapper(&self, name: &str, kind: &str) -> bool;
}
```

- `name`：使用本模组拥有的命名空间和有效的资源路径，例如 `desiderio:fields`。非法 ID、`minecraft:` 命名空间、其他模组的命名空间以及已有群系源或映射器占用的 ID 都会返回 `false`。
- `kind`：当前支持 `"grid_fields"`。
- 在 `server_about_to_start` 钩子里调用 `host.register_declarative_biome_mapper("desiderio:fields", "grid_fields")`。创建世界生成器时就需要解析群系源，首次 `server_tick` 已经晚于解析。
- 注册在当前游戏会话中有效。同一会话再次打开世界时，重复注册返回 `false`，已有映射器继续生效。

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

网格使用《Desiderio》`FieldLayout` 的默认参数（`CELL_SIZE=640`、`RADIUS=96`、`JITTER=160`）：

- 格子坐标：`floorDiv(block + cell_size / 2, cell_size)`。
- 包含原点的格子 `(0, 0)` 始终是田地，中心固定在世界原点。
- 其他格子的中心为 `(cx * cell_size + jitter(hash), cz * cell_size + jitter(hash >>> 32))`，抖动使用原版确定性哈希与 `floorMod` 取值。
- 除原点所在格子外，田地判定为 `dx² + dz² <= radius²`；坐标为 quart 坐标乘以 4 得到的方块坐标。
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
cargo test -p horizon-world --lib worldgen::mod_biome_sources --offline
cargo test -p horizon-world --test it registered_biome_source --offline
python3 scripts/test-wasm-std.py --prepare-only
```

在准备好的引擎目录执行 Cargo 命令，在 NCLR 仓库根目录执行 `--prepare-only` 检查。测试覆盖网格边界、配置校验、映射器绑定和已注册群系源的兼容性。

ABI 1 保留 `2118` 对应的 `BlockEntityDrawContext::quads`，在 `2119` 追加 `Host::register_declarative_biome_mapper`。使用新接口的模组需要包含该接口的运行时。
