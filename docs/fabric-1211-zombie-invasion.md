# Zombie Invasion 1.21.1 Fabric 数据包导入

`zombie_invasion-0.1.jar` 是无类的 Fabric 数据包 JAR（模组 ID `mr_zombie_invasion`）。本改动让
`Java Native Server · 1.21.1` 的通用导入保留并加载它的数据、字体、物品定义、模型和贴图。

## 导入

没有 `.class` 的 1.21.1 Fabric JAR 会在 `horizon-mod.toml` 中带上
`[properties] fabric_data_pack = true`。这类 JAR 会：

- 保留 `data/` 下的被动数据：函数、函数标签、进度、谓词和战利品表；
- 允许覆盖 `assets/minecraft/` 下的 `font/`、`items/`、`models/item/` 和 `textures/`；其他
  `minecraft` 资源仍按通用 JAR 的共享命名空间规则过滤；
- 把 1.21.1 战利品表的 `functions` / `function` 归一为引擎读取的 `modifier` / `type`。

导入只接纳静态数据，不执行 JAR 字节码。带类的通用 Fabric JAR 不进入这条通道。

## 引擎

- 新增 `time_check` 谓词：支持整数与 `min`/`max` 范围，并按可选 `period` 对当前维度的
  `day_time` 取模。`diesse:ap.day` 因而不在夜间通过。
- 玩家 NBT 快照同步实时 `HurtTime`，`@a[nbt={HurtTime:9s}]` 可以匹配受伤中的玩家。

## 验证

- 实际 JAR 导入后，资源从 2 个增加到 46 个；`horizon-content` 数据包加载出 16 个函数、5 个
  谓词和 `minecraft:tick` 函数标签，白天/夜间 `diesse:ap.day` 分别返回真/假。
- 数据包中的 `assets/minecraft/font/default.json`、物品定义、模型和贴图进入资源包合成层。
- `HurtTime` 选择器的 Game 回归测试通过。
- 导入回归测试 `fabric_items::tests::classless_121_datapack_keeps_passive_data_and_safe_vanilla_assets`
  和谓词回归测试 `advancements::tests::time_check_wraps_the_day_time_by_its_period` 通过。
- `horizon-mod-package` 236 项通过；`fabric_items` 测试保持 91 项通过、8 个本地夹具缺失导致的原有失败。
