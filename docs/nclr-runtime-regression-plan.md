# 旧模组运行时回归：下一步设计

16 个 changed export hook 现在都有旧 payload 处理（15 个显式投影 +
`CommandArgumentType::kind` allowlist-safe）。但 `nclr-wasm-verify` 只做
linking / API / initialization，不触发 listener；所以目前的证据仍只是**生成检查、
编译和加载**，还没有旧 guest 实际解码旧 payload 的运行时回归。

## 目标

在 2da1c007 引擎里调用旧 87f37a 构建的 guest listener，验证旧 guest 能正确解码
投影后的请求 payload，并且 host 能解码旧 guest 的回复（写回字段、`Flow`、`Option<Screen>`、
`Option<bool>` 等）。

## 可复用的现有设施

- `crates/horizon-mod-wasm/src/fixture.rs::module(bytes)`：用生产 runtime
  instantiate 一个合成 shared-memory guest（`runtime-fixture` feature）。
- `crates/horizon-mod-wasm/src/runtime_tests/calls.rs::member(imports, table, body)`：
  手写 WAT guest 的样板；`horizon_in`、`horizon_hook`、`CALLS` 表、`horizon_layout`
  都已有现成写法。
- `WasmMod::instantiate(..., allow_mismatch)`：传入 `Some(true)` 可以让 layout
  不等于当前 `mod_api::wire::LAYOUT` 的 guest 通过加载，并令
  `module.layout_mismatch == true`（即生成 wrapper 走 legacy 投影分支）。
- 生成的 hook wrapper 用 `self.module.layout_mismatch` / `self.layout_mismatch`
  决定是否走 V1 编码/解码；`WeakWasmMod.layout_mismatch` 已为 `pub(crate)`。
- 旧 87f37a 的 `CallClass::Hook` 导出哈希可以从旧
  `abi-old87-calls.json`（本地临时产物）读取；重构时应对同一个 key 用旧 hash
  并设置 `export: true`，让 `COMPATIBLE_CHANGED_EXPORTS` 路径被实际触发。

## 建议实现顺序

1. **先做最小可跑 harness**：一个 `#[test]`（cfg `runtime-fixture`）用 WAT
   guest 模拟旧 layout：
   - 自定义 `horizon_layout` 为与当前 `LAYOUT` 不同的值；
   - `CALLS` 表中 `Hooks::play_sound` 用旧 hash（`export: true`）；
   - 实现一个最小 hook 响应：读取 `horizon_in` 给到的 payload，检查旧
     `SoundPlay` 形状（9 字段，无 `effects`）的字节长度/前几个字段，返回旧
     `Option<SoundPlay>` 形状的回复。
   - 用 `module.layout_mismatch == true` 断言走了投影分支；再克隆一个当前 layout
     版本断言新路径不受影响。
2. 同一个 harness 扩展 data-driven 用例：
   - `Hooks::item_attribute_modifier`（旧 NamedSlotGroup 是 String wire）；
   - `BlockEntityPart::can_place_item`（旧事件 4 字段无 state；回复旧
     `answer + [i32;3] pos + slot`），这是最需要用运行时确认的推理布局；
   - `EntityRenderLayer::submit`（旧 `EntityRenderState` 7 字段）；
   - `Hooks::validate_tickets`（旧 u32 slot）。
3. 更真实的回归（推荐最终保留）：用旧 87f37a 的 `horizon-mod-api` 编译一个
   tiny listener mod（订阅 `play_sound` / `item_attribute_modifier` /
   `can_place_item`），保存为 `fixtures/compat/*.hmod`，在
   `scripts/check-mod-compat.py` 的 expectations 增加一个 `runtime` 类别，
   由新的测试 binary 加载并真正 fire 这些 hook。

## 注意

- 旧 87f37a 的 `mod_api::wire::LAYOUT` 值不能从 surface/calls 的 128-bit hash
  直接得到；WAT harness 可以直接选一个与当前不同的 u64，只要
  `allow_mismatch = Some(true)` 且 `layout_mismatch` 为 true。
- 这些测试需要在 `horizon-mod-wasm` 的 test/dev profile 下编译；生产构建不应
  包含 runtime-fixture 测试代码。
- `can_place_item` 的旧回复布局目前依据旧 `CanPlaceItemEvent` 字段顺序（pos,
  entity, slot, stack）推理；运行时测试通过之前，不应把它标为已通过回归。
