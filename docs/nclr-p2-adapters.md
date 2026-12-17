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
