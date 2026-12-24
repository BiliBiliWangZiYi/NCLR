# WASM 客户端读取世界种子

扩展现有 host call **519** `Backend::level_seed(level) -> Option<i64>`：签名、ID 和
线协议编码都不变，但客户端（单机）现在也能读到当前世界的种子，模组可以在客户端
按 Java Random 公式计算史莱姆区块或结构候选区块。

## 语义

- **逻辑服务端 / 单机集成服务端线程**：和以前一样，任意已加载的服务端维度返回该世界
  的种子；过期句柄、未加载维度返回 `None`。
- **客户端（单机世界）**：返回客户端所连集成服务端打开的那个世界的种子。种子在
  集成服务端 `finish_open_world` 完成后通过共享原子值发布，客户端无需额外同步包。
- **客户端（远程服务器）**：返回 `None`。原版 / Horizon 协议不下发原始世界种子，
  客户端不能伪造一个值。
- 过期句柄、尚未登录或不是当前显示的维度返回 `None`。

## 示例

```rust
use mod_api::{Host, LevelRef};

fn slime_seed(level: &LevelRef, host: &dyn Host) -> Option<i64> {
    // 单机客户端和逻辑服务端都可用；远程服务器返回 None。
    level.seed(host)
}
```

拿到种子后，史莱姆区块按原版 `SlimeChunkGenerator` / `ChunkGenerator` 使用的
`Java Random` 公式（先在 `world_seed` 上混合区块坐标，再判断
`nextInt(10) == 0`）在客户端计算，不需要再请求服务端。

## 验证

在准备好的引擎目录中运行：

```bash
cargo check -p horizon-mod-wasm --lib
cargo check -p horizon-client --lib --no-default-features
cargo test -p horizon-client the_integrated_handle_shares_the_seed_only_once_the_world_is_open --no-default-features
```