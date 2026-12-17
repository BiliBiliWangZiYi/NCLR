# 旧模组运行时回归：已落地的 harness 与仍未覆盖的部分

## 状态（2026-12-17）

16 个 2da1c007 changed export hook 的旧 payload 投影现在有**运行时**回归，不再只停留在
生成检查 / 编译 / 加载：

- 引擎补丁新增 `crates/horizon-mod-wasm/src/runtime_tests/legacy_exports.rs`，挂到
  `runtime_tests` 下，随 `cargo test -p horizon-mod-wasm --lib` 一起运行。
- 16 个 changed export 每个一个 `#[test]`：15 个显式旧 payload 投影 +
  `CommandArgumentType::kind`（旧枚举变体仍可解码的 allowlist-safe 路径）。
- 本机结果：`cargo test -p horizon-mod-wasm --lib` → **144 passed, 0 failed, 7 ignored**
  （新增 16 个测试；之前是 128 passed / 7 ignored）。
  只跑新 harness：`cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports`。

这里的“运行时”指生产 `WasmMod` / `WasmHandler` 通过生成 wrapper 真的调用了旧 layout
guest 的 `horizon_hook`，检查 host 写进 guest memory 的字节是旧 wire 形状、并能解码/应用
guest 用旧形状写回的回复。**它仍然是合成的 WAT guest，不是旧 SDK 编译的真实 listener
模组**；旧 87f37a `.hmod` 依旧只跑加载/初始化。

## Harness 怎么工作

- `legacy_guest(key, old_hash, reply)` 手写一个只有 `horizon_layout` / `horizon_in` /
  `horizon_hook` 导出的小 WAT：
  - `horizon_layout` 返回 `SYNTHETIC_OLD_LAYOUT = 0x07f37a0000000001`（特意不等于当前
    `mod_api::wire::LAYOUT`，也不等于 69ab572 legacy profile 的 `7170628247135325645`）。
    加载走 `WasmMod::instantiate`；guest 没导出 `horizon_mod_abi`，按 ABI 1 处理，layout
    不匹配但 MOD_ABI 相同所以被接受，`layout_mismatch == true`。
  - `CALLS` 表里写的是 **87f37a 的真实 export signature hash**（来自本地 ABI diff 产物
    `abi-old87-calls.json`，已作为常量固化在测试里），并置 `export: true`。
    `legacy_guest_module` 先断言该 hash 与当前 `call_layouts()` 中同名 hash 不同，因此
    加载成功确实走了 `COMPATIBLE_CHANGED_EXPORTS` 放行（改为按名字查表，不再只是加载
    白名单意义上的空泛通过）。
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

## 16 个 changed export 的运行时覆盖

| export | 旧请求 / 旧回复验证点 |
| --- | --- |
| `Hooks::toast_add` | 新 `ToastKind::Mod` → 旧 `Other`；旧顺序 `Flow, ToastKind, bool, Text, Option<Text>` 的回复写回 kind/cancelled/title/description |
| `Hooks::play_sound` | 请求为 `SoundPlayV1` 的 `original` 与 `Option<SoundPlayV1>` 的 `sound`（`effects` 不下发）；回复 `Option<SoundPlayV1>` lift 回 `Option<SoundPlay>`，同时写回 instance/starting |
| `Hooks::play_sound_source` | `SoundPlayV1` + `ChannelRef` 请求；`()` 回复 |
| `Hooks::play_streaming_source` | 同上 |
| `Hooks::item_attribute_modifier` | 请求 `ItemStack` + `ItemAttributeModifiersV1`（旧 `NamedSlotGroup` 是 String，带 slots 的 group 被丢成仅名字）；回复 `ItemAttributeModifiersV1` lift 回当前类型，named group 变 `slots: None` |
| `Hooks::validate_tickets` | 请求的 controller 只发 u32 slot；旧回复的 u32 slot 经 controller 表解析回新 `TicketController` |
| `Hooks::run_mod_command` | 请求 `CommandSource` + `CommandInvocationV1`（`Long` → `Number` 的旧值形状）+ cancelled；回复 `Flow` + cancelled 写回 |
| `Hooks::register_render_pipelines` | 请求 `Vec<RenderPipelineV1>`（`vertex`/`defines` 不下发）；旧回复 lift 回当前 `RenderPipeline`（新字段空） |
| `Hooks::living_model_posed` | 请求 `EntityRenderStateV1`（丢 `item`）+ layer + `FrameModelPoseEdit`；回复的 pose edit 写回 |
| `Hooks::render_first_person_body` | 请求 `EntityRenderStateV1` + riding + `FirstPersonBody`；回复的 riding/body 写回 |
| `BlockEntityPart::screen` | 请求只有 `block`；回复 `Option<ScreenV1>` lift 回 `Option<Screen>` |
| `MenuPart::menu_screen` | 请求只有 `menu`；回复 `Option<ScreenV1>` lift 回 `Option<Screen>` |
| `BlockEntityPart::can_place_item` | 旧请求四字段（pos, entity, slot, stack，无 state）；旧回复 `Option<bool>` + `[i32;3]` pos + u32 slot lift 回 `BlockPos`/slot 并保留当前 state |
| `EntityRenderLayer::submit` | 请求 `EntityRenderStateV1` + `Option<PosedParts>`；`Result` 回复返回 `Ok(())`；handler id 前缀按当前 wire |
| `EntityRenderer::submit` | 请求 `EntityRenderStateV1`；`Result` 回复返回 `Ok(())` |
| `CommandArgumentType::kind` | allowlist-safe 路径：旧 guest 只收 handler id，用旧变体（带 bounds 的 `Integer`）回复仍能解码 |

## 仍未覆盖 / 不能据此宣称

- **真实旧 SDK listener 模组**：没有用 87f37a（或更旧）`horizon-mod-api` 编译并触发 listener
  的 `.hmod`；`fixtures/compat/87f37a-wasm-smoke.hmod` 仍只是 load/init 夹具。
- **import 侧 held 回调**：`held-EntityRenderLayer::submit` / `held-EntityRenderer::submit`
  在 2da1c007 的 `EntityRenderState::item` 变化下仍只是白名单放行，没有旧 render-state
  入参适配，也没有运行时验证（旧模组实际调用自定义 renderer/layer 回调仍不兼容）。
- **69ab572 legacy profile 路径**：`legacy_abi1::legacy(layout)`（layout
  `7170628247135325645`，旧数值 import/export id 映射）没有覆盖；合成 guest 用的是
  不匹配 layout 的 `layout_mismatch` 分支。87f37a 的真实 layout 指纹也没有从旧产物里
  恢复，合成值只满足“不等于当前值”。
- **其它 2da1c007 的 import 侧 V1 适配**没有纳入这次 harness（只覆盖 changed export）。
- **iOS / 真机**没有跑；本次只在 Windows 宿主 Rust 1.99.1 gnu 工具链上验证。
- 没有把新测试接入 GitHub Actions 的独立步骤；现有 CI 的 `horizon-mod-wasm` 构建与旧
  夹具 load runner 不变，lib tests 仍是本地/常规验证命令。

## 原始设计（保留作背景）

设计目标是在 2da1c007 引擎里调用旧 87f37a 构建的 guest listener，验证旧 guest 能正确
解码投影后的请求 payload，并且 host 能解码旧 guest 的回复（写回字段、`Flow`、
`Option<Screen>`、`Option<bool>` 等）。当时建议先做合成 WAT guest，再升级到真实旧 SDK
模组；现在第一步（WAT guest）已完成并接入 lib tests，第二步仍待做。
