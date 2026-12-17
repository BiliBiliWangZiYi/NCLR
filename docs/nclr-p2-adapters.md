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
