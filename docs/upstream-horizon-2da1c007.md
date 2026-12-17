# Horizon 2da1c007 上游移植分支

本分支（`upstream/horizon-2da1c007`）把 NCLR 的 Horizon 引擎从
`87f37a793e5d08fbce702adf80f12c1f943157de` 更新到
`2da1c007d805b4090fc10812762944a3d1a59667`（上游 2026-12-17 的 `main`，
比 87f37a 多 144 个提交）。它不合并 `main`，原来的
`upstream/horizon-87f37a` 分支保留不动。

后续上游更新的兼容方案见 [nclr-horizon-update-plan.md](nclr-horizon-update-plan.md)；
给 NCLR 添加私有 Mod API 的步骤见 [nclr-private-api-guide.md](nclr-private-api-guide.md)。

## 接入方式

- `vendor/horizon-2da1c007.tar.gz.??` 是 2da1c007 的上游源码归档。
- `scripts/prepare-horizon.sh` 解压归档、覆盖 `port/horizon-ios`、`port/hzr-*`
  和 `port/winit`、把 `port/horizon-ios` 等加入工作区，然后应用
  `patches/nclr-engine-2da1c007.patch`，最后运行 `scripts/check-media-abi.py`。
- `patches/nclr-engine-2da1c007.patch` 是在 87f37a 的完整 NCLR 层与上游
  2da1c007 之间做三方合并后导出的单一引擎补丁。除大量自动合并外，真实文本冲突
  为 15 个文件、19 处（`game.rs` 的 iOS 指针/模块、`dialogs.rs`、`friends.rs`、
  `inventory_slots.rs`、`audio.rs`、`hud_layout.rs`、`item_use.rs`、
  `native_give_stack.rs`、`resource_load.rs`、`wire/host.rs` 等），以及上游新
  `GuiPointer`/`DisplayKey`/`ModifierRow.coverage` 等类型的编译适配。
- NCLR wire 兼容层按 append-only 处理：
  - `crates/horizon-mod-api-gen/src/wire/calls.rs` 的 `numbered_imports` 把冻结的
    1472 个 import 固定在前面（包含 media 1459..1467 与 NCLR 追加的
    1468..1471），上游新增的 599 个 host call 追加在后，总数 2071；老的数值 ID
    不变，legacy ABI1 仍按名字映射。
  - `legacy_abi1_payloads` 的 `p1.screen.menu_window` 投影从 27 更新到 29：
    2da1c007 在 87f37a 之上又新增了两处 ScreenView payload 写入；legacy guest
    仍不接收 `menu_window`，Cake 的 `can_always_eat` 返回值投影不变。
  - `abi/nclr-wire-contract.json` 重新冻结：1738 个 `source_sha256`、新的
    `generated_host_sha256`、imports 2071 条（旧 1472 前缀原样）、exports 1027 条
    （旧 846 前缀原样 + 上游新增的 181 个回调），并更新
    `legacy_payload_projection` 说明。
  - `crates/horizon-mod-wasm/src/legacy_abi1.json`（69ab572 旧线上客 profile）不变；
    `scripts/check-media-abi.py` 的断言不变并通过。
- 旧的 `patches/nclr-engine-87f37a.patch`、`vendor/horizon-87f37a.tar.gz.??` 和
  `docs/upstream-horizon-87f37a.md` 保留作上一底座的记录。

## 已验证（Windows 宿主）

环境：Horizon Launcher 自带 Rust 1.99.1 x86_64-pc-windows-gnu 与自带 gcc；
target/CARGO_HOME 使用纯 ASCII 路径。

- 从 2da1c007 归档分片 + `scripts/prepare-horizon.sh` 重新 prepare 成功，
  `check-media-abi.py` 通过；重放树与三方合并结果逐文件一致（忽略根
  `Cargo.toml` 的成员顺序与 `third_party/winit/target` 构建产物）。
- `cargo metadata --no-deps` 通过。
- `cargo check -p horizon-mod-api-gen --lib`、`cargo check -p horizon-mod-api`、
  `cargo check -p horizon-client --lib`、`cargo check -p horizon-client --tests`
  通过（client 14 warnings）。
- `cargo test -p horizon-mod-wasm --lib`：128 passed，0 failed，7 ignored。
- `cargo test -p nclrf-engine-api` 通过（17 tests）。
- `scripts/check-launcher-source.sh`、`bash -n scripts/prepare-horizon.sh`、
  `bash -n scripts/build-launcher.sh` 通过。
- 用 Rust 1.99.1（host）+ `wasm32-unknown-unknown` rust-std/rust-src 运行
  `cargo-horizon-mod wasm-std`：重新生成的 std 与现有
  `ios/wasm-std/horizon-wasm-std-1.99.1.wasm` **字节一致**
  （sha256 `c1d04e08…`），所以 std 与 `check-media-abi.py` 的 std 哈希无需改动。
- 从 2da1c007 引擎构建 `cargo-horizon-mod` 并重建
  `fixtures/wasm-smoke/wasm_smoke.hmod`（sha512 见
  `fixtures/wasm-smoke/horizon-mod.toml`，`cc60cecd…`）；
  `nclr-wasm-verify ios/wasm-std fixtures/wasm-smoke/wasm_smoke.hmod` 通过
  （shared-library link、package linking、API and initialization passed for 1
  packages）。
- 旧 87f37a smoke 已作为 `fixtures/compat/87f37a-wasm-smoke.hmod` 加入回归夹具。
  其最初被拒于 `Backend::level_block_shape changed`；上游在 2da1c007 只是给
  `BlockShapeKind` / `ClipBlock` / `ClipFluid` 追加了枚举变体，旧值的判别码不变。
  `horizon-mod-wasm/src/calls.rs` 的 `COMPATIBLE_CHANGED_CALLS` 白名单已放行
  `Backend::level_block_shape`、`Backend::level_clip`、`Backend::level_clip_typed`
  的旧 layout（`cargo test -p horizon-mod-wasm --lib` 仍 128 passed）。
  随后 `Backend::level_dimension_type` 因 `LevelDimensionType` 中间新增
  `hide_sun`、`hide_moon`、`hide_sunrise` 三个 bool 被拒：已新增旧 34 字段的
  `LevelDimensionTypeV1`，生成的 host 在调用方 `layout_mismatch`（旧 ABI 1 layout）
  时把该调用返回编码为 V1，否则保持新类型；contract 已重新冻结。
  2da1c007 还给 `TicketController` 增加了私有字段 `registered_id: &'static str`。
  旧 smoke 的四个相关调用曾被拒；已在 host 生成器中对 `module.layout_mismatch`
  的旧 guest 按旧 `u32(slot)` 形状解码 `TicketController`（新 guest 保持完整
  形状），并放行 `Backend::level_mod_forced_chunks`、`chunk_set_mod_forced`、
  `chunk_set_transient_forced`、`level_request_chunk`；`player_open_mod_menu`
  （仅追加 `OpenMenuError` 变体）也加入白名单。
  2da1c007 还给多个 wire 结构体追加字段/变体。已为 `ModContainer`、`ModEnergyBuffer`、
  `ModFluidTanks`、`SoundPlay`、`ClientFishingHook`、`DimensionSettings`、`Screen`
  生成旧 `*V1` wire 形状与转换，生成 host 对旧 layout guest 解码旧参数（Returns 分别
  为 `CapabilityProviders::{block_container,block_energy,block_fluids}` 与
  `ClientSession::client_fishing_hook` 编码旧 `*V1` 返回）。`CommandArgumentValue`
  在中间插入 `Long` 变体导致 `CommandInvocation` 变化，也加了
  `CommandArgumentValueV1`/`CommandArgumentV1`/`CommandInvocationV1` 返回适配
  （旧 guest 的 `Long` 值映射为 `Number(v as f64)`）；`open_menu_type`、`data_fix`、
  `register_ticket_controller` 等追加型/返回变化已放行（旧 guest 的
  `register_ticket_controller` 返回旧 u32 slot）。诊断开关
  `NCLR_DEBUG_CALL_MISMATCHES=1` 现在同时收集 import 与 export mismatch。
  import 侧只剩 `held-EntityRenderLayer::submit`、`held-EntityRenderer::submit`
  （`EntityRenderState` 新增 `item: Option<ItemRenderState>`；目前仅把 import 侧
  加白名单以允许加载，旧模组真正运行自定义渲染回调仍需旧 render-state payload 适配，
  尚未验证）。export 侧 16 个 changed hook（`BlockEntityPart::{can_place_item,screen}`、
  `CommandArgumentType::kind`、`EntityRenderLayer::submit`、`EntityRenderer::submit`、
  `Hooks::{item_attribute_modifier,living_model_posed,play_sound,play_sound_source,
  play_streaming_source,register_render_pipelines,render_first_person_body,
  run_mod_command,toast_add,validate_tickets}`、`MenuPart::menu_screen`）已加入
  `COMPATIBLE_CHANGED_EXPORTS` 白名单，并为其中 15 个生成旧 payload 投影（新 `*V1`
  wire 类型：`SoundPlayV1`、`ScreenV1`、`CommandInvocationV1`、
  `ItemAttributeModifiersV1` 链、`EntityRenderStateV1`、`RenderPipelineV1`、
  `TicketController` 旧 u32 slot、`toast_add` 的 `Mod`→`Other`、`can_place_item` 旧
  事件/回复）；`CommandArgumentType::kind` 只是追加了枚举变体，allowlist 足够。
  `crates/horizon-mod-wasm/src/runtime_tests/legacy_exports.rs` 先用合成旧 layout
  的 WAT guest（真实 87f37a export hash）对 16 个 hook 各做一个运行时测试：校验 host
  写出的请求字节等于旧 wire 形状，并校验旧形状回复被解码、lift 并写回。另加 3 个
  **真实 87f37a SDK 编译的 listener**测试，夹具是
  `fixtures/compat/nclr_legacy_listener-0.1.0-87f37a.hmod`（3,539,967 bytes，
  sha256 `925115dc…d419f`，只导出 `toast_add` 与 `play_sound`）。测试走生产加载
  路径（`Package::read` + `horizon_mod_wasm::load` + `loaded.initialize`，配
  `ios/wasm-std`）实例化它，再实际触发两个 listener：`toast_add` 的旧 guest 看到
  `Other`、回写 `NCLR87-TOAST[...]` 标记 title 与 `NCLR87-TOAST-ACK` description、
  返回 `Flow::Cancel`（`dispatch_toast_add` 使 `cancel == true`）；`play_sound`
  的旧 9 字段 echo 回复 lift 后 `effects == SoundEffects::NONE`、`instance/starting`
  不变，`nclr87:probe/cancel` 分支 lift 为 `None`。详见
  `docs/nclr-runtime-regression-plan.md`。经此，旧 87f37a smoke 与真实 listener
  夹具都通过 `nclr-wasm-verify ios/wasm-std <fixture>`（package linking、API and
  initialization passed for 1 package），`scripts/check-mod-compat.py` 2/2 pass；
  verifier 本身仍只覆盖加载/初始化。`cargo test -p horizon-mod-wasm --lib`：
  147 passed、0 failed、7 ignored（16 个合成 WAT + 3 个真实旧 `.hmod`；
  `runtime_tests::legacy_exports` 过滤 19 passed）。

## 未完成 / 仍依赖其它环境

- **旧 ABI1 模组兼容仍不完整**：旧 87f37a smoke 已能通过加载/初始化验证；export
  侧 16 个 changed hook 已有旧 payload 投影，并由合成旧 layout WAT guest 做了运行时
  回归（`runtime_tests::legacy_exports`，19 项通过，其中 3 项用真实 87f37a SDK
  编译的 listener `.hmod` 实际触发 `toast_add` 与 `play_sound`）。但真实旧 listener
  只覆盖 2/16 个 changed export，其余 14 个仍只有合成 WAT guest 的字节级断言；
  `held-EntityRenderLayer::submit` / `held-EntityRenderer::submit`
  （`EntityRenderState` 的 `item`）import 侧仍只是白名单放行，旧 render-state
  payload 适配尚未实现/验证；69ab572 legacy profile 的旧数值 id 映射路径也未覆盖。
  payload 投影仍是生成器里的文本级代码，未 schema 化；旧夹具现在有
  `fixtures/compat/87f37a-wasm-smoke.hmod` 与
  `fixtures/compat/nclr_legacy_listener-0.1.0-87f37a.hmod` 两个（都只做 load/init，
  后者的两个 hook 由 lib tests 实际触发）。ABI 差异门禁已实现
  （`scripts/check-abi-diff.py`）；详见
  `docs/nclr-horizon-update-plan.md`、`docs/nclr-runtime-regression-plan.md`。
- **iOS/Xcode 构建未验证**：没有 xcrun/iPhoneOS SDK；`horizon-ios` 静态库、
  `ios/build.sh`、`build-launcher.sh`、IPA 与真机启动/触控/Mod 加载/音频回归
  仍需 macOS + Xcode 27。iOS-only 代码（`#[cfg(target_os = "ios")]`）的
  `GuiPointer`/`DisplayKey` 适配只做了静态检查和 grep 修正，未在 host 编译中覆盖。
- `scripts/test-wasm-std.py` 的 `check_preparation` 仍是旧的逐项补丁反向流程，
  `check_preflight` 依赖 macOS 打包工具链，整脚本仍未适配本接入方式。
- 上游 `main` 可能继续前进；本分支只到 `2da1c007`。
