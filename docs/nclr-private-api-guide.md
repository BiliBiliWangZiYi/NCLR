# NCLR 私有 Mod API 添加指南

本指南说明如何在 NCLR 的 Horizon 引擎里新增私有 API，并用它编译、运行只属于
NCLR 的私有模组。配套的长期兼容方案见
[nclr-horizon-update-plan.md](nclr-horizon-update-plan.md)。

> 下面的引擎路径都相对于 **prepared 引擎目录**（`HORIZON_DIR`，默认
> `NCLR-work/.local/horizon`），不是 NCLR-work 仓库根目录。引擎改动最终要进入
> `patches/nclr-engine-<上游短 SHA>.patch`，NCLR-work 的源码目录不直接包含引擎。

## 1. 先决定 API 类型

| 需求 | 选择 | 声明放哪里 |
| --- | --- | --- |
| 模组读取/修改游戏数据、触发游戏动作 | host call（模组 → 游戏） | `crates/horizon-mod-vocab/src/host/nclr_*.rs` |
| 游戏在某个时机通知模组，或让模组改一个值 | hook（游戏 → 模组） | `crates/horizon-mod-vocab/src/hooks/nclr_*.rs` |
| 只是加方块/物品/配方等数据 | content mod | 不改引擎 |
| 只在 NCLR 内部使用的逻辑 | 引擎内部代码 | 不必暴露为 API |

原则：

- **一律用 `nclr_` 前缀**，放进独立文件/独立 trait，避免改上游已有接口，这样
  上游更新时冲突小。
- **只追加，不改旧签名**。以后要改行为就新增 `nclr_xxx_v2`，旧方法保留。
- 每加一个 API 都会扩大需要冻结和维护的 ABI 面；能用现有 host/hook 或 content
  mod 解决的，不要新增。

## 2. 准备环境

1. 在 NCLR-work 生成 prepared 引擎：
   ```bash
   HORIZON_DIR="$PWD/.local/horizon" bash scripts/prepare-horizon.sh
   ```
   （Windows 上用 Git Bash；需要 python3。）
2. 工具链：Rust 1.99.1，含 `wasm32-unknown-unknown` 目标；以及从该引擎构建的
   `cargo-horizon-mod`（见第 6 节）。
3. 编辑 prepared 引擎中的源码。**不要手改 `OUT_DIR` 里的生成代码**——它们会在
   `cargo check`/build 时从声明自动重建。

## 3. 方法 A：加 host call（模组调用游戏）

以“读取 NCLR 私有的某个数值”为例。

### A1. 声明 host 方法

新建 `crates/horizon-mod-vocab/src/host/nclr_private.rs`：

```rust
//! NCLR private host API (only in the NCLR fork).
#![allow(unused_variables)]
use crate::*;

/// NCLR's own host area, implemented by the game and reached through the mod API.
#[horizon_mod_api_macros::host_area]
pub trait NclrPrivateHost {
    /// Side: both.
    /// Read a value only NCLR knows about.
    #[access(WorldOnly)]
    fn nclr_my_value(&self, key: &str) -> Option<u32>;
}
```

要点：

- `use crate::*;` 与 `#![allow(unused_variables)]` 照现有 host 文件的开头写；
- `#[access(...)]` 决定调用阶段/线程。可选值照现有 host 文件（如
  `WorldOnly`、`Metadata` 等），不确定就选一个只读、最保守的，再按需放宽；
- 参数和返回值必须是 mod API 能编码的类型：现有基本类型、`Option<_>`、已有
  `Wire` 类型、`String`/`&str` 等；先看同目录的 host 文件用什么。

### A2. 在游戏侧实现

新建 `crates/horizon-client/src/game/modding/native_nclr_private.rs`，照
`native_block_states.rs` 的写法实现同名方法：

```rust
use super::*;

impl Game<'_> {
    pub(super) fn nclr_my_value(&self, key: &str) -> Option<u32> {
        // Read your own state here.
        None
    }
}
```

要点：

- 方法名必须与 trait 里完全一致；缺少实现会导致生成宿主转发代码时编译失败。
- 只读数据用 `&self`；要写状态、改世界时参考现有写接口的签名和 `Game` 的
  可变借用写法，同时注意客户端/服务端哪一侧有这段状态。
- 若数据只在客户端，确认生成器给你的是 `ClientHost` 路径的访问；在真实游戏
  状态中测试，不只是单测空实现。

### A3. 编译与测试

```bash
cd "$HORIZON_DIR"
cargo check -p horizon-mod-vocab -p horizon-mod-api -p horizon-client
```

- 生成器会自动扫描 `host/` 目录并重新生成 host 转发与 guest API；无需在生成
  文件里登记。
- 新 host call 会作为 **新 import 追加在冻结的旧 import 之后**（`FROZEN_IMPORTS`
  保证旧编号不动）。不要手动把它插到旧列表中间。
- 在 `native_nclr_private.rs` 里加 `#[cfg(test)]` 单测，并在引擎测试里覆盖
  参数边界与无数据情况。

### A4. 更新冻结契约

新 host call 会让生成的 host 代码/源文件哈希变化。构建时会触发
`NCLR wire compatibility gate`（`horizon-mod-api` 的 `build.rs` →
`wire_guard::verify`）。此时需要重新冻结 `abi/nclr-wire-contract.json`：

- 加入新生成代码涉及的 `source_sha256` 条目并刷新已有哈希；
- 更新 `generated_host_sha256`；
- 把新调用追加到 `imports`（旧条目原样保留）；
- 更新 `legacy_payload_projection` 说明（如有）。

当前 NCLR 2da1c007 分支是用脚本完成这一步的；正式维护时应把它做成一个
`scripts/refreeze-wire-contract.*` 工具（见兼容方案 P1）。刷新后重新
`cargo check -p horizon-mod-api`，门禁应通过。

## 4. 方法 B：加 hook（游戏通知模组 / 让模组改值）

### B1. 声明 hook

新建 `crates/horizon-mod-vocab/src/hooks/nclr_my_event.rs`，照现有 hook 的格式：

```rust
//! The `nclr_my_event` hook: NCLR-private hook declarations read by the API generator.

pub trait Hooks {
    /// Called when ... . Set `my_value` to replace the game's value.
    #[hook(
        side = "client",
        contract = "replace",
        out = "my_value",
        neoforge = "none"
    )]
    fn nclr_my_event();
}
```

- `side` 取 `client` / `server` / `both`，`contract`、`out` 照同类现有 hook；
- 文档注释会进入生成的 API 文档，写清楚触发时机、参数含义与默认行为；
- hook 名称同样以 `nclr_` 开头；一旦发布/使用就不要改名。

### B2. 在游戏里触发

按现有 native hook 的写法，在合适的游戏逻辑处调用生成的 `fire_...` 方法。
例如现有 `zoom` 的触发点是在 `crates/horizon-client/src/game/native_hooks/base.rs`
中调用 `self.fire_zoom(zoom);`。你的 hook 同理：

```rust
let mut my_value = current_value;
self.fire_nclr_my_event(/* 参数 */, &mut my_value);
// 读 my_value 的修改结果
```

如果修改某类游戏逻辑很复杂，可在 `crates/horizon-client/src/game/native_hooks/`
新建 `nclr_my_event.rs` 写 native hook 实现，把分发逻辑与调用点放在那里。

### B3. payload 变化与旧模组

- 给已有 hook 的 payload **加字段**时，旧 guest 不能收到新字段：必须按兼容方案
  在 payload 投影表里声明旧字段列表（现有 `legacy_abi1_payloads` 对
  `ScreenView.menu_window` 和 `can_eat` 就是这种投影）。不要只加字段不处理
  旧 guest。
- 新增只属于新 hook 的类型/payload 不影响旧模组（旧模组根本不导出该 hook）。
- 若新类型需要跨 wasm 传输，确保它实现了 mod API 的 `Wire`/layout 机制；
  沿用现有类型的定义方式最稳妥。

## 5. 方法 C：只是数据/内容，不要改引擎

如果私有模组只是新方块、物品、配方或数据驱动行为，用 content mod / datapack
机制（`horizon-mod.toml` + 数据文件）即可。只有现有机制表达不了的**新能力**
才加 host/hook，以减少 ABI 面。

## 6. 编译私有模组（本地 SDK）

私有 API 不在上游发布的 SDK 里，所以你的私有模组必须针对 **NCLR 引擎源码**
编译。

### 6.1 模组工程

可以从 NCLR 的 `fixtures/wasm-smoke` 起步，`Cargo.toml` 的关键是：

```toml
[dependencies]
horizon-mod-api = { path = "<HORIZON_DIR>/crates/horizon-mod-api" }
```

`fixtures/wasm-smoke` 的原始路径是 SDK 占位路径，`scripts/build-wasm-smoke.sh`
在构建前会把它替换成 prepared 引擎的 `crates/horizon-mod-api`；你的私有工程同样
用 prepared 引擎的路径（或你自己的本地 SDK 导出），不要用 crates.io/上游 SDK。

`horizon-mod.toml` 至少包含：

```toml
id = "my_private_mod"
name = "My private mod"
version = "0.1.0"
api = "0.2"
side = "client"
capabilities = ["registries"]
```

`[wasm]` 的 `sha512`/`toolchain` 由打包工具写入，不用先手填。

### 6.2 构建工具

在 prepared 引擎里构建 NCLR 版的 `cargo-horizon-mod`：

```bash
cd "$HORIZON_DIR"
cargo build --profile fast -p cargo-horizon-mod
```

把生成的工具放到 PATH 或直接指定路径，然后在模组工程里构建 wasm：

```bash
cargo horizon-mod build --wasm
# 产物：target/horizon-mod/<id>.hmod
```

前提：所用工具链支持 `wasm32-unknown-unknown` 且版本与 NCLR 引擎一致
（当前为 Rust 1.99.1）。`cargo horizon-mod` 不能使用上游 SDK 构建私有 API 模组。

### 6.3 验证

- 用当前引擎构建的 `nclr-wasm-verify`：
  ```bash
  nclr-wasm-verify "$NCLR/ios/wasm-std" path/to/my_private_mod.hmod
  ```
- 2da1c007 的 std 已用新引擎重新生成且与旧版字节一致（sha256 `c1d04e08…`）；
  smoke 包也已重建并通过验证。若旧模组的调用表里包含上游改过签名的 host call
  （例如 `Backend::level_block_shape`），它会被 `Call{changed}` 拒绝——这是旧
  `.hmod` 自身的问题，不是 std 文件的问题；需要用新 SDK 重建它，或为旧调用加
  changed-call adapter。
- 真机/游戏内验证：加载模组、触发你新增的 hook/host，检查日志与行为。

## 7. 私有 API 的 ABI 规则（必须遵守）

1. **前缀**：所有私有 host trait/hook/字段用 `nclr_` 前缀，与上游 API 区分。
2. **只追加**：新方法放在已有冻结列表的后面；旧 import/export 的编号与顺序
   绝不移动、绝不重排；`FROZEN_IMPORTS` 与契约只增不改。
3. **不改旧签名**：需要改语义就加新版本（如 `nclr_my_value_v2`），旧方法继续
   提供旧行为；旧 guest 的 payload 只按冻结字段列表发送。
4. **冻结**：私有 API 发布/使用后，把它的名字、布局、payload 一并纳入
   `abi/nclr-wire-contract.json`（或专门的 `nclr-private` 段）。以后每次上游
   更新把它当作公共冻结列表的一部分检查。
5. **访问控制（可选）**：`nclr_` 前缀只是避免冲突，不是安全边界。如果只想让
   自己的模组调用，可以在 host 实现里按调用者 `module.id` / manifest 的
   capability 检查；不需要限制就不必加，但记住编进引擎的 API 对所有 wasm
   模组可见。
6. **变更管理**：无法兼容的私有 API 改动要提升私有版本并在文档写明；旧版本
   仍按旧规则加载，或明确宣告 breaking。

## 8. 每次新增/修改私有 API 的检查清单

- [ ] 明确是 host call、hook 还是 content mod；用了 `nclr_` 前缀独立文件。
- [ ] 声明 + 原生实现 + 单元测试。
- [ ] `cargo check -p horizon-mod-vocab -p horizon-mod-api -p horizon-client` 通过。
- [ ] 确认旧 import 编号没有移动；新调用追加在冻结列表后。
- [ ] 刷新 `abi/nclr-wire-contract.json`，`NCLR wire compatibility gate` 通过。
- [ ] 重建 `horizon-wasm-std` 与 smoke 包并更新哈希（API 布局/签名变化时）。
- [ ] 用 NCLR 本地 SDK 编译私有 `.hmod`，`nclr-wasm-verify` 加载通过。
- [ ] 真机/游戏内回归；更新文档、契约说明与变更记录。
- [ ] 引擎改动并入 `patches/nclr-engine-<sha>.patch`，提交/推送独立分支。

## 9. 常见错误对照

| 现象 | 原因 | 处理 |
| --- | --- | --- |
| 构建报 `NCLR wire contract changed: numeric IDs or codecs may be incompatible...` | 生成结果与 `abi/nclr-wire-contract.json` 的哈希/内容不一致（常见于加 API 或上游更新后） | 重新冻结契约（source hashes、generated host hash、imports/exports、投影说明） |
| 加载报 `Call { call: "X", changed: true }` | 上游/引擎改了 X 的签名布局，旧模组按旧签名调用 | 为 X 加旧→新适配器，或要求模组用新 SDK 重编 |
| 报 `Layout { built, game }` 或 `built for another version...` | 旧 guest 的 layout 指纹不被接受（或 layout 改变但 ABI 不匹配） | 保持 `MOD_ABI = 1` 的兼容路径；确认旧 layout 放行逻辑；不要把 ABI 乱改 |
| `legacy ABI1 codec changed (...)` | 新上游改了 payload 写入点，投影计数/结构没同步 | 更新 payload 投影表并复核旧 guest 字段顺序 |
| hook 没触发/编译找不到 `fire_nclr_*` 或 host 方法 | 文件不在生成器识别的目录、方法名/签名不匹配 | 照同目录现有文件结构声明；重新 `cargo check` 触发生成 |
| 旧 `.hmod` 在新引擎加载被拒绝，报 `Backend::level_block_shape changed` | 旧 `.hmod` 的调用表用了旧签名的 host call（旧 std 本身重新生成后与新版字节一致，不是 std 文件的问题） | 用新 SDK/引擎重建该模组；要兼容它就为旧签名加 changed-call adapter |
| `cargo horizon-mod` 找不到自定义 API | 用了上游 SDK/旧 `.horizon/sdk` | 改用当前 NCLR 引擎的 `crates/horizon-mod-api` 路径或本地 SDK |

## 10. 最小示例流程（汇总）

1. `HORIZON_DIR=.local/horizon bash scripts/prepare-horizon.sh`。
2. 在 `$HORIZON_DIR/crates/horizon-mod-vocab/src/host/nclr_private.rs` 声明
   `NclrPrivateHost::nclr_my_value`。
3. 在 `$HORIZON_DIR/crates/horizon-client/src/game/modding/native_nclr_private.rs`
   实现 `nclr_my_value`。
4. `cargo check -p horizon-mod-vocab -p horizon-mod-api -p horizon-client`；
   刷新 `abi/nclr-wire-contract.json`。
5. 建私有模组工程，`horizon-mod-api` 指向 `$HORIZON_DIR/crates/horizon-mod-api`，
   实现 `Hooks` 并调用 `host.nclr_my_value(...)`。
6. `cargo build --profile fast -p cargo-horizon-mod`，再用它 `cargo horizon-mod
   build --wasm` 得到 `.hmod`。
7. 重建对应 wasm std 后：`nclr-wasm-verify ios/wasm-std my_private_mod.hmod`；
   进游戏/真机验证。
8. 引擎改动重新生成到 `patches/nclr-engine-<sha>.patch` 并提交到独立上游分支。
