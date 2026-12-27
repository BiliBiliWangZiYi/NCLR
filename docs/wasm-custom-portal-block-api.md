# WASM 自定义传送门方块接口

面向内容/代码模组需要在自定义维度间使用原版风格传送门方块（如 The Sift 的 `the_sift:sift_portal`）时，新增一个 host 接口把已注册方块声明为传送门方块并指定目标维度。

## 新增接口

`Host::register_portal_block(block: &str, destination: &str) -> bool`

- `block`：已注册的方块 id，通常使用 `minecraft:nether_portal` 模板（带 `axis` 属性），例如 `the_sift:sift_portal`。
- `destination`：目标维度 id，支持原版三维度与已注册的自定义维度，例如 `the_sift:sift`。
- 返回值：方块不存在、id 非法或客户端注册表缺失时为 `false`；同一方块重复注册会覆盖目标维度。
- 双端生效：请在服务端 tick 与客户端 tick（或等价的双方都会执行的入口）各调用一次；进入传送门后的命中、冷却、实体扫描、跨维度与返回逻辑复用原版传送门管线。

## 行为

- 被注册方块的状态通过 `Behaviours::portal_axis` 被识别为传送门，服务端实体扫描、玩家踩入、弹射物/载具检测和传送冷却与 `minecraft:nether_portal` 一致。
- 站在该方块中进入 `destination`；当已经在 `destination` 时再次进入同一方块返回主世界。
- 若目标维度没有现成出口，仍走原版传送门出口搜索/创建逻辑。
- 未注册方块不受影响，`minecraft:nether_portal` 行为保持不变。

## 验证

```bash
cargo check -p horizon-mod-vocab --lib
cargo check -p horizon-client --lib --no-default-features
cargo check -p horizon-mod-wasm --lib
```

上述检查已通过（wire 契约已按 append-only 规则在末尾追加 `Host::register_portal_block` 并更新哈希）。
