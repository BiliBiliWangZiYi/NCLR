# P2 adapter 工作：从文本投影到声明式注册表（进度）

## P2.1（已完成）：legacy ABI1 hook adapter 注册表

### 之前的问题

`crates/horizon-mod-api-gen/src/wire/host.rs` 的 `legacy_abi1_payloads()` 在生成完
整份 host boundary 文本后做后处理：

- 它用 `line.starts_with("fn play_sound(&self")`、`line.starts_with("fn submit(&self,
  p0: &mod_api::EntityRenderState")` 等**按前缀找生成代码行**；
- 15 个 hook 的名字/旧文本/新文本/`starts_with` 分支全硬编码在 `host.rs` 的一长串
  `if/else if` 中，任何生成器的空格、变量名或行序变化都可能让投影悄悄失效；
- 最后的 `projected != 15` 是手写计数，新增/删除 hook 必须改 Rust 代码。

### 现在

- 新增 `abi/nclr-legacy-hook-adapters.json`（schema 1），15 个条目，每个条目：

  ```json
  {
    "owner": "Hooks",
    "name": "play_sound",
    "ops": [
      { "old": "…) { let mut frame", "new": "…) { let legacy_layout = …" },
      { "old": "w.put(&p1.instance)…", "new": "w.put(&p1.instance)…if legacy_layout…" },
      { "old": "let b_p1_3: Option<…SoundPlay> = r.take()?;", "new": "…SoundPlayV1…" }
    ]
  }
  ```

  条目以 `owner::name` 作为适配键（`Hooks::play_sound`、`BlockEntityPart::screen`、
  `MenuPart::menu_screen`、`EntityRenderLayer::submit`、`EntityRenderer::submit` 等），
  不再依赖生成代码行的前缀或顺序。当前 15 个 adapter 共 31 个 `old→new` 编辑。
- 生成器在**构造每个 hook wrapper 的 `method` 字符串之后、并入整个 host 代码之前**
  调用 `apply_legacy_hook_adapter(&hook_adapters, &m.owner, &m.name, &method)`：
  - 每条 adapter 只作用于它自己的 `owner::name` wrapper；
  - 每个 `old` 必须在自己的 wrapper 内恰好出现一次，否则生成直接报错并指出
    `owner::name` 与第几条编辑；
  - 生成结束要求 registry 中的每条 adapter 都恰好被应用过一次（`adapted_hooks ==
    hook_adapters.len()`），hook 改名/删除会立刻失败，不需要维护手写 15。
- `legacy_abi1_fields` / `legacy_abi1_callbacks` 的已数据化计数检查仍保留在原
  `nclr-payload-projections.json` 中（不是本 registry 的一部分）。
- 模板仍是文本编辑（这是 P2.2 要继续替换的），但已从"生成器 Rust 里手写 15 路
  `if line.starts_with`/字面替换"变成一份独立、带 schema 与 exactly-once 校验的
  adapter 表；owner/name 键使覆盖检查可自动执行。

### 不变性证据

- 重构前后 `horizon-mod-wasm` 重新生成的 `wire_host_generated.rs` **字节完全相同**
  （sha256 `3c1d03839c6a84c11c60fd774c10756cf58b6e335721c873fe3b2d9ef27863ee`，
  2,808,192 bytes）；因此 15 个旧 `*V1` wire codec 与运行时行为的 16 个 synthetic WAT
  + 两个真实 listener 测试的意义不变。
- `abi/nclr-wire-contract.json` 是冻结协议锁：`source_sha256` 中
  `crates/horizon-mod-api-gen/src/wire/host.rs` 的哈希更新为新源文件哈希；
  `generated_host_sha256` 不变；新增 `abi/nclr-legacy-hook-adapters.json` 的源哈希
  条目，使 adapter 表也纳入冻结契约。`scripts/check-media-abi.py` 通过。
- `cargo test -p horizon-mod-wasm --lib`：**155 passed, 0 failed, 7 ignored**
  （51.15 s），包含 `runtime_tests::legacy_exports` 的 27 项（16 WAT、3 v0.1.0
  真实 listener、3 v0.2.0 真实 listener、2 held import、3 个 69ab legacy profile /
  真实 Keystrokes 测试）。
- `scripts/check-mod-compat.py` 仍 3/3；`nclr-wasm-verify ios/wasm-std
  fixtures/legacy-wire/keystrokes-3.0.1.hmod` 仍通过（P2 不改生成输出）。

## 后续 P2.2（未做）建议

1. **typed per-argument codec**：不再对生成出来的 `method` 字符串做 `old→new` 编辑，
   改为在生成 `put`/`take` 时根据参数类型调用类型化的 `LegacyCodec<T>`（旧 `*V1`
   类型已是 `Wire`；例如 `SoundPlay -> SoundPlayV1`、`CommandInvocation ->
   CommandInvocationV1`、`Option<Screen> -> Option<ScreenV1>`）。特殊的
   `ToastKind`、`TicketController` u32、`can_place_item` 旧 4 字段仍需要显式的
   per-hook 适配函数，但可用 typed trait 对象而非字符串。
2. **changed-call adapter registry**：`abi/nclr-call-adapters.json` 目前是 gate
   声明，真实 `COMPATIBLE_CHANGED_CALLS` 与 import 投影仍是生成器里手写分支；
   下一批上游 changed call 之前把它们收敛成 `owner::name` → codec 的注册表，并让
   `check-abi-diff.py` 直接按注册表生成/校验声明。
3. **私有 API 契约**：按 `docs/nclr-private-api-guide.md` 纳入统一冻结；这需要
   `horizon-stage` 的 surface 输出支持私有 API 条目。
4. **数据升级**：把 `nclr-payload-projections.json` 的 fields/callbacks 也并入同一
   `owner::name` / type-keyed schema，最终一处 `source_sha256` 只锁 adapter JSON。

## P2.2 第一切片（已完成）：SoundPlay family 的 typed `LegacyCodec<T>`

本轮把 3 个声音 hook 先升级成类型化 codec，其余 12 个 adapter 暂时留在 P2.1 的
ops 表中：

- 新 trait `horizon-mod-vocab/src/wire/mod.rs::LegacyCodec`：

  ```rust
  pub trait LegacyCodec: Sized {
      type Legacy: Wire;
      fn encode_legacy(&self) -> Self::Legacy;
      fn decode_legacy(legacy: Self::Legacy) -> Result<Self, WireError>;
  }
  ```

  提供 `impl<T: LegacyCodec> LegacyCodec for Option<T>`（`None` 保持 `None`）。
  `SoundPlay` 实现 `LegacyCodec<Legacy = SoundPlayV1>`（`encode_legacy = self.clone().into()`，
  `decode_legacy = Ok(legacy.into())`），复用已有的 `From<SoundPlay>/<SoundPlayV1>`。
  `mod_api::wire::*` 已重新导出，host/generated 代码通过
  `mod_api::wire::LegacyCodec::encode_legacy(...)` / `decode_legacy(...)` 调用。
- 新 schema `abi/nclr-legacy-codecs.json`（schema 1）：
  `types: ["SoundPlay"]`、`hooks: [Hooks::play_sound, Hooks::play_sound_source,
  Hooks::play_streaming_source]`。`nclr-legacy-hook-adapters.json` 中这 3 条的 ops
  已移除（12 adapters 剩余；生成器仍校验 adapter 全部应用）。
- 生成器 `host.rs` 读取 codec schema：
  - 对在 `hooks` 列表中的 wrapper，先在 `setup` 顶部生成
    `let legacy_layout = self.layout_mismatch;`（handler receiver 用
    `self.module.layout_mismatch`）；
  - 请求 leaf 的 **类型** 经 `legacy_codec_named`（剥 `Ref`/`Option`，比对
    `types.defs[*d].rust` 最后一段）匹配后，生成
    `if legacy_layout { w.put(&mod_api::wire::LegacyCodec::encode_legacy(&*p1.sound)); }
    else { w.put(&*p1.sound); }`；不再对完整 method 文本做手写字面替换；
  - 回复 `writeback_fields` 的 leaf 若 `owned` 类型是 codec 类型（含 `Option<...>`），
    生成 `let b_p1_3: Option<SoundPlay> = if legacy_layout {
    LegacyCodec::decode_legacy(r.take()?)? } else { r.take()? };`；
  - 生成完对 typed hooks 计数校验（schema 的 3 条必须全应用到），与 P2.1 的
    adapter 覆盖计数并列。
- 第一批生成的 3 个 wrapper 代码与 P2.1 的文本输出不同（例如先创建 `frame` 再声明
  `legacy_layout`，并用 trait 调用），但语义相同：生成
  `wire_host_generated.rs` 新 sha256 = `31671570c53281357164ceec7e293c2fdb5c1bdc41bb36e1f0906f4cf87eb71f`
  （旧 `3c1d0383…`）。`abi/nclr-wire-contract.json` 更新 `generated_host_sha256`
  以及 `source_sha256` 的 `host.rs`、`host` 的 `wire/mod.rs`、`sound_effects.rs`、
  `nclr-legacy-hook-adapters.json`，并新增 `abi/nclr-legacy-codecs.json` 的源哈希；
  import/export 列表、`legacy_payload_projection` 均未变。
- 验证：`cargo test -p horizon-mod-wasm --lib` **155 passed, 0 failed, 7 ignored**；
  `legacy_exports` 27 passed（含 3 个声音 hook 的旧 WAT/真实 listener 断言与真实
  69ab Keystrokes 回归）。`check-media-abi.py` 通过。
- 仍需迁移（在 `nclr-legacy-hook-adapters.json` 的 12 个 ops adapter，按建议顺序）：
  1. `Hooks::{register_render_pipelines,item_attribute_modifier}` 的
     `RenderPipeline`/`ItemAttributeModifiers`（需要新增 `LegacyCodec` impl 与
     `Vec<T>` blanket，目前只做了 `Option<T>`）；
  2. 渲染 state 类：`Hooks::{living_model_posed,render_first_person_body}` 及
     `EntityRenderLayer::submit` / `EntityRenderer::submit` 的 `EntityRenderState`；
  3. `Hooks::run_mod_command` 的 `CommandInvocation`、`Hooks::toast_add` 的
     `ToastKind` 值映射（不是整类型 codec）、`Hooks::validate_tickets` 的
     `TicketController` u32 slot（wire 值映射）；
  4. `BlockEntityPart::can_place_item` 的旧四字段请求/旧 `[i32;3]`+u32 回复
     （字段删减/重排，需要字段级 typed adapter，不能只靠单类型 codec）；
  5. `BlockEntityPart::screen` / `MenuPart::menu_screen` 的 `Option<Screen>`。

这些迁移完后可删除 `nclr-legacy-hook-adapters.json` 的全部 ops，并把
`nclr-legacy-codecs.json` 升级为带 `direction`/`field` 的 typed per-argument schema；
本轮没有改 changed-call adapter registry（仍是 P2.3 建议）。

## P2.2 第二切片（已提交）：其余 type-shaped hooks + 避开 core-wire 指纹

- `nclr-legacy-codecs.json` 扩到 8 个 types（`SoundPlay`, `EntityRenderState`,
  `CommandInvocation`, `RenderPipeline`, `ItemAttributeModifiers`, `Screen`,
  `ToastKind`, `TicketController`）与 14 个 typed hooks。实现（在
  `crates/horizon-mod-vocab/src/legacy_codec.rs`）：
  - `Vec<T>`/`Option<T>` blanket；`EntityRenderState ↔ EntityRenderStateV1`；
    `CommandInvocation -> CommandInvocationV1`（request-only，decode 显式返回错误）；
    `RenderPipeline ↔ RenderPipelineV1`；`ItemAttributeModifiers ↔ ...V1`；
    `Screen ↔ ScreenV1`；`ToastKind`（`Mod -> Other`）；`TicketController ↔ u32`
    （`from_slot` 校验）；`SoundPlay ↔ SoundPlayV1`。
  - 生成器 `legacy_codec_named` 穿过 `Ref/Option/List/Array/Boxed/Shared` 看底层
    Named 类型；`legacy_codec_owned` 递归剥 `Option<...>`/`Vec<...>`；
    - 请求 leaf（包括顶层参数和 event struct 字段）按类型包
      `if legacy_layout { LegacyCodec::encode_legacy(...) } else { 原表达式 }`；
    - 回复 leaf 与 **方法返回值**（`Option<Screen>` 等）按 owned/return 类型包
      `if legacy_layout { LegacyCodec::decode_legacy(r.take()?)? } else { r.take()? }`。
  - `nclr-legacy-hook-adapters.json` 只剩 **1 个** ops adapter：
    `BlockEntityPart::can_place_item`（旧 4 字段/旧回复，字段级删减重排，不能用单类型
    codec）。待做：字段级 typed adapter。
- **CI #530 ABI gate 修复**：把 `LegacyCodec` trait + 全部 impl 从
  `crates/horizon-mod-vocab/src/wire/mod.rs` 移到 crate root 的新文件
  `crates/horizon-mod-vocab/src/legacy_codec.rs`，`lib.rs` `pub use`，生成代码改调
  `mod_api::LegacyCodec`。原因：`horizon-stage surface` 的 `core:wire` 指纹对整个
  `horizon-mod-vocab/src/wire/`（以及 api 的 wire）**whole-file token** 求哈希；
  在 wire 里新增 trait 会被计为 `core:wire` breaking（wire core hash
  `c500f859… -> 3857bcc7…`）。移出后 core-wire 指纹回到原值，只剩 additive surface
  变更。本机 `scripts/check-abi-diff.py --stage fast/horizon-stage --engine-root
  .local/merge-2da` → **`ABI changes: 16 total, 16 additive; undeclared breaking: 0;
  ABI gate OK`**（新增项为 `LegacyCodec` trait 与类型 implement 等 additive）。
- 生成 host 新 sha256 = `c22e3f3cc465c9ed09b6639f890801e0be61d19f0452b94a5d63474f36917966`
  （P2.2 第一切片 `31671570…`）；contract `generated_host_sha256`、`source_sha256`
  （host.rs / legacy_codec.rs / lib.rs / adapters JSON / codecs JSON）已同步；
  `wire/mod.rs`、`sound_effects.rs` 回退到 P2.1 前内容（Source hash 也回到原值）。
- 验证（本轮）：`cargo test -p horizon-mod-wasm --lib` **155 passed, 0 failed,
  7 ignored**（50.89s）；`legacy_exports` 27 passed；`check-media-abi.py` 通过；
  `check-abi-diff.py` ABI gate OK。

### 剩余（P2.2 → P2.3）

1. `BlockEntityPart::can_place_item` 的字段级 typed adapter（当前仍是唯一
   `nclr-legacy-hook-adapters.json` ops；请求旧 4 字段、回复旧 `[i32;3]`+u32；需要
   在 generator 内做按字段名/类型重排或专用 legacy codec 函数，不是单类型 codec）。
2. P2.3：把 `abi/nclr-call-adapters.json` 从 gate 声明升级成被生成器读取的
   changed-call adapter registry（`COMPATIBLE_CHANGED_CALLS` 的真实投影目前仍在
   calls.rs/生成器手写）。本轮未开始。

## P2.2 收尾：can_place_item 字段级 typed adapter（已完成）

- `abi/nclr-legacy-hook-adapters.json` 的 `adapters`（old/new 文本 ops）现在是
  **空数组**；只保留数据声明：
  `field_adapters: [{owner:"BlockEntityPart", name:"can_place_item",
  kind:"can_place_item_v1"}]`。
- `host.rs` 增加 `legacy_field_adapters()` 解析该数据声明与
  `apply_legacy_field_adapter(...)`：按 kind 生成字段级 legacy 模板（请求省略
  `state` 的 4 字段；回复 `Option<bool>` + `[i32;3]` + u32，lift 为
  `BlockPos`/保留 `p0.state`/slot；当前 guest 走原模板），并新增
  `field_adapter_hooks == field_adapters.len()` 覆盖校验。它仍是字符串级模板
  （旧请求/旧回复必需），但模板参数/字段规则在 Rust 实现，JSON 不再是 old/new 文本表。
- 生成 host 输出与 P2.2 第二切片完全相同（sha256
  `c22e3f3cc465c9ed09b6639f890801e0be61d19f0452b94a5d63474f36917966`）；
  contract `source_sha256` 更新 host.rs / adapters JSON 的哈希，
  `generated_host_sha256` 不变。`runtime_tests::legacy_exports` **27 passed**。

至此 P2.2 的 typed LegacyCodec 框架与全部原 15 个 hook adapter 迁移收尾：
旧 `adapters` 文本 ops 表为空（`nclr-legacy-codecs.json` 14 typed hooks/8 types；
`field_adapters` 只有 can_place_item 声明）。**P2.3 changed-call adapter registry
仍待做**（`nclr-call-adapters.json` 目前仍只是 gate 声明，实际 import/call 适配还在
生成器/calls.rs 手写）。

## P2.3 第一切片（已提交）：changed-call adapter registry 数据化

`abi/nclr-call-adapters.json` 现在不再只是 gate 声明：它同时是生成器/`calls.rs`
读取的真实 legacy ABI1 changed-call 注册表（scratch 的 `abi/` 也保留同一份并由
`wire_contract.source_sha256` 锁定）。

新增 `legacy_abi1_call_adapters`：

- `compatible_changed_imports`（26 条）：旧 `COMPATIBLE_CHANGED_CALLS` 的实际内容；
  被 `horizon-mod-wasm/src/calls.rs:check()` 用来允许旧 changed import 过 `CALLS`
  校验；已删除 Rust 里的硬编码数组。
- `compatible_changed_exports`（16 条）：旧 `COMPATIBLE_CHANGED_EXPORTS`；被同一
  `check()` 用来允许旧 changed export；同样由 LazyLock 从 JSON 读取。
- `legacy_abi1_param_codecs`（7 条：`ModContainer`/`ModEnergyBuffer`/`ModFluidTanks`/
  `SoundPlay`/`DimensionSettings`/`Screen`/`EntityRenderState` → 对应 `*V1`）：
  生成器 `host.rs` 的 import serve 参数投影改用 `call_adapters.param_codec(...)`，
  不再有手写 match 表。
- `legacy_abi1_reply_codecs`（7 条）：`option_map`（level_dimension_type、
  CapabilityProviders block_container/energy/fluids、client_fishing_hook、
  client_command_invocation）与 `ticket_slot`（register_ticket_controller）；生成器
  reply 输出按 `call_adapters.reply(owner,name).kind` 生成相同代码，删除了 7 个手写
  `else if m.owner == …` 分支。

不变性/验证：

- 生成 host 输出与 P2.2 收尾**字节完全相同** sha256
  `c22e3f3cc465c9ed09b6639f890801e0be61d19f0452b94a5d63474f36917966`；
  `generated_host_sha256` 不变。`wire_contract.source_sha256` 新增
  `crates/horizon-mod-wasm/src/calls.rs` 与 `abi/nclr-call-adapters.json` 的哈希
  （并更新 host.rs 哈希）。
- 旧 changed import/export 的 allowlist 内容与旧 Rust 常量逐项相同（已断言，只发现
  reference 列表里有一个过时的 `BackendMut::open_menu_type`，实际未使用；现在由实际
  注册表为准）。
- `cargo test -p horizon-mod-wasm --lib`：**155 passed, 0 failed, 7 ignored**；
  `legacy_exports` 27 passed（真实 87f37a listener、69ab Keystrokes、held 均保留）。
- 本机 `check-abi-diff.py --stage fast/horizon-stage --engine-root .local/merge-2da`
  → `ABI changes: 16 total, 16 additive; undeclared breaking: 0; ABI gate OK`。
- `check-media-abi.py` / 新重建 verifier 的 check-mod-compat + Keystrokes verifier
  在 P2.2 收尾已通过；本切片不改生成 host，verifier 行为不变。

剩余（P2.3 下一步）：`adapted_calls` 仍是为未来上游 changed call 准备的 gate 声明；
真正新的 changed call 仍需往本 registry 添加一条 `param_codec`/`reply_codec`（及若
需要的 `LegacyCodec`/字段级 kind），目前是数据 + 手写 codec 模板，不是完全自动生成
typed adapter。可以把参数字段自动 schema 化作为后续增强。

## 最终收尾验证（代码状态 `318bee9`）

- 从 `318bee9`（scratch `97ca672`）**重新构建**了 `fast` profile 的
  `nclr-wasm-verify`（exe 时间 2026-12-18 07:57:17，75,413,831 bytes；不是沿用上一版
  二进制），随后实际运行：
  - `scripts/check-mod-compat.py --verifier …/fast/nclr-wasm-verify.exe --std ios/wasm-std
    --verbose` → **3/3 PASS**：`87f37a-wasm-smoke`、`nclr_legacy_listener-0.1.0-87f37a`、
    `nclr_legacy_listener-0.2.0-87f37a`。
  - `nclr-wasm-verify ios/wasm-std fixtures/legacy-wire/keystrokes-3.0.1.hmod` → 使用
    `horizon-wasm-std-69ab572-legacy.wasm`（sha256 `123d39c4…`）链接通过，
    `package linking, API and initialization passed for 1 packages`。
  - `nclr-wasm-verify ios/wasm-std fixtures/wasm-smoke/wasm_smoke.hmod` → 使用
    `horizon-wasm-std-1.99.1.wasm`（sha256 `c1d04e08…`），同上 PASS。
  - `scripts/check-media-abi.py .local/merge-2da` →
    `ABI 1: legacy profile, 1459 existing calls, 846 callbacks and 9 media calls verified`。
  - `cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports` →
    **27 passed, 0 failed**（49.62 s）。
  - `git -C .local/merge-2da apply --check --reverse patches/nclr-engine-2da1c007.patch`
    → exit 0；正式仓库与 scratch 在该验证时点均干净。

**边界（唯一剩余的非阻塞后续项）**：P2.3 已完成的是把**当前既有** changed-call
投影全部纳入并数据驱动（`nclr-call-adapters.json` 的
`legacy_abi1_call_adapters` 是 calls.rs/host.rs 的真实输入）。**未来上游又新增
changed call 时**，仍需要人工/agent author 具体的 adapter：给它新增一条
`legacy_abi1_param_codecs` / `legacy_abi1_reply_codecs`（或新的 `LegacyCodec<T>` /
字段 kind 模板），并在 `adapted_calls` 里做 gate 声明——目前不是从 surface diff
全自动生成 typed adapter。这是后续增强，不是当前已知的 legacy 行为缺口；除此之外
没有其它待提交代码。
