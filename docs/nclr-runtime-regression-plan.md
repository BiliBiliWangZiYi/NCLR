# 旧模组运行时回归：已落地的 harness 与仍未覆盖的部分

## 状态（2026-12-18）

16 个 2da1c007 changed export hook 的旧 payload 投影现在都有**运行时**回归；其中
`toast_add` 与 `play_sound` 还由**真实 87f37a SDK 编译的旧 listener `.hmod`** 实际触发：

- 引擎补丁的 `crates/horizon-mod-wasm/src/runtime_tests/legacy_exports.rs`（挂到
  `runtime_tests`，随 `cargo test -p horizon-mod-wasm --lib` 一起运行）里有：
  - 16 个**合成旧 layout WAT guest** 测试：15 个显式旧 payload 投影 +
    `CommandArgumentType::kind`（旧枚举变体仍可解码的 allowlist-safe 路径）。
  - 3 个**真实旧 `.hmod`** 测试（`real_87f37a_listener_*`）：
    `toast_add`（含 `dispatch_toast_add`）、`play_sound` 的旧字段 echo、以及
    `nclr87:probe/cancel` → `None` 分支。
- 新夹具 `fixtures/compat/nclr_legacy_listener-0.1.0-87f37a.hmod`
  （3,539,967 bytes，sha256
  `925115dc828939d771270764639f9f5f99f54db39e772e8c30a9a649d84d419f`）由 listener-author
  用隔离的旧 87f37a `horizon-mod-api` 与旧 `cargo-horizon-mod` 编译；只实现/导出
  `Hooks::toast_add` 与 `Hooks::play_sound`，没有 host imports。源码在
  `D:\clr-hzport-listener\engine87\local-mods\legacy-listener`，说明见
  `D:\clr-hzport-listener\README.md`。旧的 `87f37a-wasm-smoke.hmod` 保持不动，仍是
  load/init 夹具。
- 本机结果：
  - `cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports` →
    **19 passed, 0 failed**（16 WAT + 3 真实 `.hmod`）。
  - `cargo test -p horizon-mod-wasm --lib` → **147 passed, 0 failed, 7 ignored**
    （之前 128 passed / 7 ignored；新增 16 + 3 个测试；含真实包加载约 21.7 s）。
  - `scripts/check-mod-compat.py --verifier ... --std ios/wasm-std --verbose` →
    旧 smoke 与真实 listener **2/2 met expectations**（两个都只证明 load/init）。

## Harness A：合成旧 layout WAT guest（16 个 changed export）

- `legacy_guest(key, old_hash, reply)` 手写一个只有 `horizon_layout` / `horizon_in` /
  `horizon_hook` 导出的小 WAT：
  - `horizon_layout` 返回 `SYNTHETIC_OLD_LAYOUT = 0x07f37a0000000001`（特意不等于当前
    `mod_api::wire::LAYOUT`，也不等于 69ab572 legacy profile 的 `7170628247135325645`）。
    加载走 `WasmMod::instantiate`；guest 没导出 `horizon_mod_abi`，按 ABI 1 处理，layout
    不匹配但 MOD_ABI 相同所以被接受，`layout_mismatch == true`。
  - `CALLS` 表里写的是 **87f37a 的真实 export signature hash**（来自本地 ABI diff 产物
    `abi-old87-calls.json`，已作为常量固化在测试里），并置 `export: true`。
    `legacy_guest_module` 先断言该 hash 与当前 `call_layouts()` 中同名 hash 不同，因此
    加载成功确实走了 `COMPATIBLE_CHANGED_EXPORTS` 放行。
  - `horizon_in(len)` 把 len 记录到 guest memory 的 `RECORD_AT` 并返回 `INPUT_AT`；
    host 随后才把请求字节写进 `INPUT_AT`。`horizon_hook` 对非 `CALLS` 的 export id
    在 `REPLY_AT` 写出旧形状回复并返回 `(ptr << 32) | len`。
- 测试在调用后用生产 runtime 的 group store 读回 guest memory 里 `INPUT_AT..+len`，
  与用 `*V1` 类型（即旧 SDK 会读写的形状）编码出的 expected 字节**逐字节比较**；再断言
  host 把旧形状回复 lift 回了当前类型（`Option<SoundPlay>`、`Option<Screen>`、
  `ItemAttributeModifiers`、`BlockPos`/slot、`TicketController`、pose edit、
  `FirstPersonBody`、`Flow`、`Result` 等）并写回 event。
- 需要注意的坑：`horizon_in` 只是分配缓冲区的请求，**在它被调用时 host 还没写入请求
  字节**。最初的 toast_add 草稿在 `horizon_in` 里断言长度/首字节，永远 trap
  （`unreachable`），表现成“回复没有应用”。请求字节只能在 `horizon_in` 返回后、在
  `horizon_hook` 里或调用结束后检查。

## Harness B：真实 87f37a `.hmod` 的运行时测试（2 个 hook）

`real_87f37a_listener()`（测试辅助）走生产加载路径，而不是自己拼 WAT：

1. 用 `horizon_mod_package::manifest::Package::read` 读 `.hmod`、`.wasm()` 取包内
   `mod.wasm`，连同仓库的 `ios/wasm-std/horizon-wasm-std-1.99.1.wasm` 交给
   `horizon_mod_wasm::load`（`crate::load`）：断言 `refused` 为空、`mods.len() == 1`、
   无 stopped module。这一步会过旧的 `Hooks::subscribed` 回复、订阅检查与
   `COMPATIBLE_CHANGED_EXPORTS` 放行。
2. 用该包的 `PackageInfo` 调用 `loaded.initialize(...)`（INIT），断言初始化没有停掉它。
3. 用 `loaded.modules[0]` 直接调生成的 `WasmMod` Hooks wrapper，并用
   `mod_api::testing::with_mods(loaded.mods.into(), || dispatch_...)` 走引擎级 dispatch。

测试文件在 `docs` 之外的 NCLR-work 里找 `.hmod`：从 `CARGO_MANIFEST_DIR` 向上找
`fixtures/compat/...`，也找它的兄弟目录（覆盖 `prepare-horizon.sh` 默认把引擎放在
`<repo>/../horizon` 的布局）；`NCLR_WORK_ROOT` 可显式指定 NCLR-work 根。

断言（与 listener 源码/README 的确定行为一致）：

- `toast_add`（直接调用 `WasmMod::toast_add`）：输入 `ToastKind::Mod`、title
  `NCLR87 input title`、description `NCLR87 input description`（Some）→ 返回
  **`Flow::Cancel`**；旧 guest 看到的是旧 `Other`，因此 `event.kind == Other`；旧格式
  回复的 `cancelled` 字段是 false（旧 guest 通过 `Flow` 取消，不设 cancelled 字段），
  `title == Text::literal("NCLR87-TOAST[kind=Other;title=NCLR87 input title;description=NCLR87 input description]")`，
  `description == Some(Text::literal("NCLR87-TOAST-ACK"))`。
- `toast_add`（`mod_api::dispatch_toast_add` over `loaded.mods`）：同一输入下
  `cancel == true`，title/description 仍是上面的标记；`loaded.modules[0].subscribed`
  含 `HookId::ToastAdd`。
- `play_sound` echo（直接调用与 `dispatch_play_sound` 各一次）：当前 `SoundPlay` 带非默认
  `effects`（`gain: 0.5`, `lowpass: 4000.0`）、`volume 0.75`、`pitch 1.25`、
  `position [10,20,30]`、`looping true`、`delay 7`、`relative false`、`source Blocks`。
  旧 guest 回写的 9 字段被 lift 后得到：`identifier == "nclr87:echo/nclr87:probe/echo"`、
  `volume == 1.25`、`pitch == 0.75`、`position == [11,22,33]`、`looping == false`、
  `delay == 18`、`relative == true`、`source/attenuation` 保持；**`effects` 为
  `SoundEffects::NONE`（默认）**；`instance`/`starting` 原样写回。`subscribed` 含
  `HookId::PlaySound`。
- `play_sound` cancel：`original.identifier == "nclr87:probe/cancel"` → 旧 guest 返回
  `sound = None`，host lift 后 `event.sound == None`，`instance`/`starting` 不变，且不是
  调用被拒（`take_refusal()` 仍是默认值）。

## 16 个 changed export 的运行时覆盖

“WAT”列为合成旧 layout guest 的逐字节请求/回复验证；“真实 .hmod”列是旧 87f37a SDK
编译的包实际触发该 hook。

| export | WAT | 真实 .hmod | 旧请求 / 旧回复验证点 |
| --- | --- | --- | --- |
| `Hooks::toast_add` | ✓ | ✓（直接 + dispatch） | 新 `ToastKind::Mod` → 旧 `Other`；旧顺序 `Flow, ToastKind, bool, Text, Option<Text>` 的回复写回 kind/cancelled/title/description；真实包标记字符串见上 |
| `Hooks::play_sound` | ✓ | ✓（echo 直接 + dispatch，cancel） | 请求为 `SoundPlayV1` 的 `original` 与 `Option<SoundPlayV1>` 的 `sound`（`effects` 不下发）；回复 `Option<SoundPlayV1>` lift 回 `Option<SoundPlay>`（`effects` 默认 `NONE`），同时写回 instance/starting |
| `Hooks::play_sound_source` | ✓ | — | `SoundPlayV1` + `ChannelRef` 请求；`()` 回复 |
| `Hooks::play_streaming_source` | ✓ | — | 同上 |
| `Hooks::item_attribute_modifier` | ✓ | — | 请求 `ItemStack` + `ItemAttributeModifiersV1`（旧 `NamedSlotGroup` 是 String，带 slots 的 group 被丢成仅名字）；回复 `ItemAttributeModifiersV1` lift 回当前类型，named group 变 `slots: None` |
| `Hooks::validate_tickets` | ✓ | — | 请求的 controller 只发 u32 slot；旧回复的 u32 slot 经 controller 表解析回新 `TicketController` |
| `Hooks::run_mod_command` | ✓ | — | 请求 `CommandSource` + `CommandInvocationV1`（`Long` → `Number` 的旧值形状）+ cancelled；回复 `Flow` + cancelled 写回 |
| `Hooks::register_render_pipelines` | ✓ | — | 请求 `Vec<RenderPipelineV1>`（`vertex`/`defines` 不下发）；旧回复 lift 回当前 `RenderPipeline`（新字段空） |
| `Hooks::living_model_posed` | ✓ | — | 请求 `EntityRenderStateV1`（丢 `item`）+ layer + `FrameModelPoseEdit`；回复的 pose edit 写回 |
| `Hooks::render_first_person_body` | ✓ | — | 请求 `EntityRenderStateV1` + riding + `FirstPersonBody`；回复的 riding/body 写回 |
| `BlockEntityPart::screen` | ✓ | — | 请求只有 `block`；回复 `Option<ScreenV1>` lift 回 `Option<Screen>` |
| `MenuPart::menu_screen` | ✓ | — | 请求只有 `menu`；回复 `Option<ScreenV1>` lift 回 `Option<Screen>` |
| `BlockEntityPart::can_place_item` | ✓ | — | 旧请求四字段（pos, entity, slot, stack，无 state）；旧回复 `Option<bool>` + `[i32;3]` pos + u32 slot lift 回 `BlockPos`/slot 并保留当前 state |
| `EntityRenderLayer::submit` | ✓ | — | 请求 `EntityRenderStateV1` + `Option<PosedParts>`；`Result` 回复返回 `Ok(())`；handler id 前缀按当前 wire |
| `EntityRenderer::submit` | ✓ | — | 请求 `EntityRenderStateV1`；`Result` 回复返回 `Ok(())` |
| `CommandArgumentType::kind` | ✓ | — | allowlist-safe 路径：旧 guest 只收 handler id，用旧变体（带 bounds 的 `Integer`）回复仍能解码 |

## 仍未覆盖 / 不能据此宣称

- **真实旧 SDK listener 只覆盖 2/16 个 changed export**：`toast_add` 与 `play_sound`
  有真实 87f37a `.hmod` 运行时证据；其余 14 个仍只有合成 WAT guest 的字节级断言。
  真实 listener 是只实现这两个 hook 的合成探针，不是完整旧模组。
- **旧 smoke 仍只是 load/init**：`fixtures/compat/87f37a-wasm-smoke.hmod` 没有被触发
  listener；新的 `nclr_legacy_listener-...hmod` 在 `check-mod-compat.py` 里也就是
  load/init，运行时断言由 lib tests 完成。
- **import 侧 held 回调**：`held-EntityRenderLayer::submit` / `held-EntityRenderer::submit`
  在 2da1c007 的 `EntityRenderState::item` 变化下仍只是白名单放行，没有旧 render-state
  入参适配，也没有运行时验证（旧模组实际调用自定义 renderer/layer 回调仍不兼容）。
- **69ab572 legacy profile 路径**：`legacy_abi1::legacy(layout)`（layout
  `7170628247135325645`，旧数值 import/export id 映射）没有覆盖；合成 guest 用不匹配
  layout 的 `layout_mismatch` 分支（真实 `.hmod` 的 `horizon_layout` 是旧 87f37a 值，
  也不是 69ab572 profile）。也没有专门断言真实 87f37a layout 指纹的数值。
- **其它 2da1c007 的 import 侧 V1 适配**没有纳入这次 harness（只覆盖 changed export）。
- **iOS / 真机**没有跑；本次只在 Windows 宿主 Rust 1.99.1 gnu 工具链上验证。
- 没有把新测试接入 GitHub Actions 的独立步骤；现有 CI 的 `horizon-mod-wasm` 构建与旧
  夹具 load runner 不变（`expectations.json` 现在多一个真实 listener fixture），
  lib tests 仍是本地/常规验证命令。运行 lib tests 需要 NCLR-work 里的
  `fixtures/compat/nclr_legacy_listener-0.1.0-87f37a.hmod` 与
  `ios/wasm-std/horizon-wasm-std-1.99.1.wasm`（找不到会报错并提示设置
  `NCLR_WORK_ROOT`）。
- 新增的真实包测试每个都重新加载 ~16 MB wasm + std，3 个并行时整套 lib tests 约
  21.7 s（原 1 s 左右）；没有做共享实例优化。

## 原始设计（保留作背景）

设计目标是在 2da1c007 引擎里调用旧 87f37a 构建的 guest listener，验证旧 guest 能正确
解码投影后的请求 payload，并且 host 能解码旧 guest 的回复（写回字段、`Flow`、
`Option<Screen>`、`Option<bool>` 等）。先做合成 WAT guest（已完成，16 个），再升级到
真实旧 SDK 模组（已完成 `toast_add`/`play_sound` 的 3 个测试）。
