# WASM 多噪声群系参数表接口

为模组维度开放原版 `minecraft:multi_noise` 的数据包群系参数表引用，让 The Sift 等需要完整 11 群系气候参数、深度洞穴群系分布的模组不必再手工压缩为少量 `BiomePoint`。

## 使用方式

`DimensionSettings` 新增公开字段：

```rust
pub biome_parameter_list: Option<String>
```

- 设为数据包里的 `worldgen/multi_noise_biome_source_parameter_list/<path>.json` 的命名空间 id，例如 `the_sift:the_sift`。
- 仅与 `BiomeSourceKind::MultiNoise` 搭配；设置后生成的原版维度 stem 为 `{"type":"minecraft:multi_noise","biomes":"the_sift:the_sift"}`，不再使用 `biome_preset`。
- `biome_preset` 仍保留 `minecraft:overworld` / `minecraft:nether` 兼容行为；未设置 `biome_parameter_list` 时行为与旧版本完全一致。
- 领域校验拒绝空命名空间/路径、非法字符及路径中的 `.`/`..`，返回明确字段错误。
- 参数表文件支持含 `biomes` 数组的对象。每项使用与内联气候点相同的 `biome` 和 `parameters` 结构。也可以用 `{"preset":"minecraft:nether"}` 引用已加载的预设。数据包优先级和过滤规则照常生效。

## V2.2.1 二进制兼容

V2.2.1 和 #118 的全局 ABI 相同，`Registrar::add_dimension` 的参数布局不同。宿主根据 WASM 模组的 `CALLS` 表识别 V2.2.1 的调用指纹 `776dec3a5a222959`。只有这个版本的维度注册请求会在 `biome_preset` 后补入 `biome_parameter_list = None`。原有的时间、坐标缩放、天空显示和光照等设置全部保留，无需重新编译模组。

新版调用保留参数表 ID。更早的 `DimensionSettingsV1` 和数字 ID 模组仍走各自的兼容路径。若参数表缺失或无效，报错会带上资源 ID，便于检查对应的数据包文件。

## 验证

```bash
cargo test -p horizon-mod-wasm --lib dimension_221
cargo test -p horizon-world --lib parameter_list_tests
```

第一个测试组用 V2.2.1 SDK 写出的原始字节和新版 SDK 的请求分别经 WASM 注册维度，并检查截断、尾随数据。第二个测试组覆盖参数表引用、数据包覆盖和原版预设。
