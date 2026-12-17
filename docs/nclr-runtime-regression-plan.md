# 旧模组运行时回归：现状（2026-12-18）

## 状态

`crates/horizon-mod-wasm/src/runtime_tests/legacy_exports.rs` 现有 **26 个运行时测试**，随
`cargo test -p horizon-mod-wasm --lib` 一起运行：

- **16 个合成旧 layout WAT guest 测试**：16 个 changed export 各一个，逐字节校验 host
  写出的旧 wire 形状与旧形状回复的 lift/写回。
- **3 个真实 87f37a SDK listener v0.1.0 测试**：真实 `.hmod` 的 `toast_add`（直接 +
  `dispatch_toast_add`）、`play_sound` echo、`nclr87:probe/cancel` → `None`。
- **3 个真实 87f37a SDK listener v0.2.0 测试**：v0.2.0 包实现/订阅全部 16 个 changed
  export；测试实际加载并触发剩余 14 个（8 个 Hooks 直调 + 注册的
  `BlockEntityPart`/`MenuPart`/`CommandArgumentType` + `EntityRenderLayer`/
  `EntityRenderer` handler）。
- **2 个 import 侧 held 渲染回调测试**：`held-EntityRenderLayer::submit` /
  `held-EntityRenderer::submit` 的旧 `EntityRenderStateV1` 入参解码，以及当前 layout
  调用者保留 `item` 的对照。
- **2 个 69ab572 legacy profile 测试**：旧数值 export/import id 映射的正向测试，以及
  非 legacy layout 仍禁止 numeric `horizon.host` 的反向测试。

本机结果（Windows host，Rust 1.99.1 gnu）：

- `cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports` → **26 passed，
  0 failed**（约 40 s）。
- `cargo test -p horizon-mod-wasm --lib` → **154 passed，0 failed，7 ignored**（约 38 s；
  之前 128 passed / 7 ignored）。
- `scripts/check-mod-compat.py --verifier ... --std ios/wasm-std --verbose` →
  `87f37a-wasm-smoke`、`nclr_legacy_listener-0.1.0-87f37a`、
  `nclr_legacy_listener-0.2.0-87f37a` **3/3 met expectations**（这个 runner 仍只证明
  load/init；运行时断言由上面的 lib tests 做）。

## A. 合成旧 layout WAT guest（16 个 changed export）

`legacy_guest(key, old_hash, reply)` 手写一个只有 `horizon_layout` / `horizon_in` /
`horizon_hook` 导出的小 WAT：

- `horizon_layout` 返回 `SYNTHETIC_OLD_LAYOUT = 0x07f37a0000000001`（不等于当前
  `mod_api::wire::LAYOUT`，也不等于 69ab572 legacy profile 的
  `7170628247135325645`），所以 `layout_mismatch == true`。
- `CALLS` 表里是该 hook **真实的 87f37a export signature hash**（来自本地
  `abi-old87-calls.json`，固化为常量）；测试先断言该 hash 与当前 `call_layouts()`
  不同，因此加载成功确实经过 `COMPATIBLE_CHANGED_EXPORTS`。
- `horizon_in(len)` 记录 len 后返回固定 buffer；`horizon_hook` 对非 CALLS 的调用把旧
  形状回复写到固定地址。测试在调用后读 guest memory 的实际请求字节，与 `*V1` 旧 wire
  编码逐字节比较，再断言旧回复被 lift 回当前类型并写回 event。

覆盖的 16 个 hook：`Hooks::{toast_add,play_sound,play_sound_source,
play_streaming_source,item_attribute_modifier,validate_tickets,run_mod_command,
register_render_pipelines,living_model_posed,render_first_person_body}`、
`BlockEntityPart::{screen,can_place_item}`、`MenuPart::menu_screen`、
`EntityRenderLayer::submit`、`EntityRenderer::submit`、`CommandArgumentType::kind`。

注意 `horizon_in` 只是分配缓冲区的请求：在它被调用时 host 还没写入请求字节，最初的
toast_add 草稿在 `horizon_in` 里断言长度/首字节所以永远 trap（表现为回复未应用）。请求
字节只能在 `horizon_in` 返回之后检查。

`CommandArgumentType::kind` 的合成测试用真实旧 enum 变体 `Word`（87f37a 只有
Word/Greedy/Quotable/Id；Integer/Long 是 2da1c007 之后追加的）。

## B. 真实旧 87f37a SDK listener `.hmod`

夹具由 listener-author 用隔离的旧 87f37a `horizon-mod-api` 与旧
`cargo-horizon-mod` 编译（旧树 `D:\clr-hzport-listener\engine87`，说明在
`D:\clr-hzport-listener\README.md`）：

- `fixtures/compat/nclr_legacy_listener-0.1.0-87f37a.hmod`：3,539,967 bytes，
  sha256 `925115dc828939d771270764639f9f5f99f54db39e772e8c30a9a649d84d419f`；只实现
  `toast_add`、`play_sound`。保留作旧版本夹具；3 个 `real_87f37a_listener_*` 测试用它。
- `fixtures/compat/nclr_legacy_listener-0.2.0-87f37a.hmod`：3,550,954 bytes，sha256
  `f66dcfba7193bda35799af9e5720b52d3569b63f4317cd6a6b15cc2b7de3d59b`；实现/订阅全部
  16 个 changed export（以及 `register`/`register_entity_layers`/
  `register_entity_renderers` 这些未改的注册 plumbing）。保留 v0.1.0 的
  toast_add/play_sound 行为（逐字相同）。

`real_87f37a_listener_fixture()` 走生产加载路径：`horizon_mod_package::manifest::
Package::read` → `.wasm()` 取包内 wasm → 配仓库的
`ios/wasm-std/horizon-wasm-std-1.99.1.wasm` 调 `horizon_mod_wasm::load` → 断言
`refused` 空、`mods.len()==1`、无 stopped module → `loaded.initialize(...)` 不拒绝。
测试夹具通过从 `CARGO_MANIFEST_DIR` 向上/兄弟目录查找 NCLR-work 的
`fixtures/compat`、`ios/wasm-std`；环境不是这样布局时用 `NCLR_WORK_ROOT` 指到
NCLR-work checkout。

三个 v0.2.0 测试：

1. `real_87f37a_listener_v020_direct_hooks_roundtrip` — 断言 `subscribed` 含
   `PlaySoundSource` / `PlayStreamingSource`，并实际调用 8 个 Hooks：
   - `play_sound_source` / `play_streaming_source`：listen-only 的**挑战式**探针（输入
     不匹配会 guest panic → trap）。传入与 README §3.3/3.4 完全一致的
     `SoundPlay`（含非默认 `effects` 以证明旧 `SoundPlayV1` 把 effects 丢掉）和
     `ChannelRef`；调用无 refusal 即通过。
   - `item_attribute_modifier`：旧 guest 读 `stack.count()==3` 与两条 modifier，回复
     唯一一条 `nclr87:echo`、amount `32.0`（=3*10+2）、`NamedSlotGroup("curios:ring")`
     且 lift 后 `slots: None`。
   - `run_mod_command`：`Long(41)` 经旧 `CommandArgumentValueV1` 投成 `Number(41.0)`；
     只有全部挑战字段匹配时旧 guest 才 `Flow::Cancel` + `event.cancelled=true`。
   - `validate_tickets`：用 `with_controller_tables` 安装 slot 0 `example:first`、slot 1
     `example:second`；旧 guest 回 u32 slot 1，host lift 后 controller==second、
     slot()==1、id()=="example:second"。v0.2.0 在 guest 的 `Mod::default()` 里用旧 SDK
     的 `install_parts` seed 了两个 guest 侧 controller，旧 `TicketController::from_slot`
     才能解码/构造 slot（此前 v0.2.0 初版的失败原因；不是 host 投影问题）。
   - `living_model_posed`：旧 7 字段 `EntityRenderStateV1`（`item` 丢掉）→
     `model.pose_by_name("head") == PartPose::offset_and_rotation(41.0,0.25,12.5,30.0,
     -10.0,14.0)`。
   - `render_first_person_body`：旧 guest 把 riding 置 true、show 置 false、offset 写成
     `[0.25,30.0,-10.0]`、隐藏 `nclr87:41:12.5`。
   - `register_render_pipelines`：旧 `RenderPipelineV1`（`vertex`/`defines` 不可见）；
     回复 vec 恰为一条 `RenderPipeline::new(nclr87:reply1, example:legacy_glow,
     Additive, ThroughWalls)`，new-only 字段为默认。
2. `real_87f37a_listener_v020_registered_parts_and_argument_kind_roundtrip` — 先调用
   `mod_api::__private::part_tests::install_parts_fixture(&loaded.mods)`（让 host 的
   requested/installed `BlockEntityTypeKey` 表有效；否则 CaptureRegistrar 返回 slot 0
   会被新 host 的 `from_slot` 拒绝 `unknown BlockEntityTypeKey slot`），再用测试侧
   `CaptureRegistrar`（实现全部 36 个 Registrar subtrait，30+ 个不相关方法
   `unimplemented!()`）调用 `module.register(...)`，捕获 guest 通过
   `Hooks::register` 真正附上的 `Arc<dyn BlockEntityPart>`、`Arc<dyn MenuPart>`、
   `Arc<dyn CommandArgumentType>`，随后直接调用：
   - `can_place_item` 挑战（pos `[3,4,5]`、entity id `"example:machine"`、slot 2、
     stack.count 5）→ `Some(true)`，旧 `[i32;3]` pos + u32 slot 回复 lift 为
     `BlockPos(11,-22,33)` / slot 7，state 不变。
   - `screen` (`example:machine`) → `Some(Screen)`，旧 ScreenV1 width 210
     （`nclr87:icon` 等字段照 README §3.12）。
   - `menu_screen` (`example:menu`) → `Some(Screen)` width 230。
   - `CommandArgumentType::kind` → `CommandArgumentKind::Word`；`parse("x") == Ok("x")`、
     `suggest` 空。这个 fake registrar 收到的是未加前缀的 `"probe"` 名（真实 registrar
     会变成 `nclr_legacy_listener:probe`）。
3. `real_87f37a_listener_v020_entity_layer_and_renderer_handlers_roundtrip` — 用 fake
   `EntityLayers` / `EntityRenderers` 接 `module.register_entity_layers(...)` /
   `register_entity_renderers(...)`，断言收到 target `minecraft:zombie`，再对捕获的
   `Arc<dyn EntityRenderLayer>` / `Arc<dyn EntityRenderer>` 调 `submit`：
   - layer：`Err("NCLR87-LAYER|id=41|partial=0.25|age=12.5|yaw=30.0|pitch=-10.0|
     living=false|parts=Some")`（`parts=None` 时尾 `parts=None`）。传入的
     `render_state_with_item()` 有 `item: Some`，旧 guest 看不到该字段；所有旧 7 字段
     都体现在 marker 里。
   - renderer：`Err("NCLR87-RENDERER|id=41|partial=0.25|age=12.5|yaw=30.0|pitch=-10.0|
     living=false")`。

旧 v0.1.0 的 3 个测试（`real_87f37a_listener_toast_add_*`、`..._play_sound_echoes_*`、
`..._play_sound_cancel_*`）在本轮仍通过：toast_add 直接调用返回 `Flow::Cancel`、
`event.kind == Other`、`event.cancelled == false`（旧 guest 不设 cancelled 字段）、
title/description 是 `NCLR87-TOAST[...]` marker；`dispatch_toast_add` 时 `cancel==true`。
play_sound echo 的 `effects` lift 后为 `SoundEffects::NONE`、`instance/starting` 保持；
`nclr87:probe/cancel` → `None`。v0.2.0 测试里也再次覆盖了 8 个原先没有真实 listener
覆盖的 Hooks 以及 6 个注册式 export，因此 **16/16 changed export 都有真实 87f37a SDK
listener 的运行时证据**（toast_add/play_sound 在 v0.1.0；其余在 v0.2.0）。

## C. import 侧 held 渲染回调（已适配 + 已运行时验证）

生成器在 `wire/host.rs` 的 import 参数解码里已把 `mod_api::EntityRenderState` 映射为
`EntityRenderStateV1`（`layout_mismatch` 时）。本轮新增两个运行时测试
`held_entity_render_layer_submit_decodes_the_old_render_state_for_layout_mismatch`、
`held_entity_renderer_submit_decodes_the_old_render_state_for_layout_mismatch`：

- 用 `crate::boundary::serve(import_id, &mut cx, input, &mut reply)` 直接走生成的 serve
  arm；`cx.held.insert_long(Box::new(OwnerThread::new(Arc<dyn EntityRenderLayer>)))` 放
  捕获式假 handler，`cx.frames` 设置 `block_entity_draw_context`，`cx.module` 指旧
  layout 的 WAT module。
- 旧 guest 输入 = `Id` + `EntityRenderStateV1`（7 字段；可带 `Option<PosedParts>`，layer
  版有），断言 handler 收到 `EntityRenderState` 的 `item == None`，且
  `EntityRenderStateV1::from(&seen)` 与原旧值完全相同（旧 7 字段逐字段保留）。
- 对照：同一测试用当前 layout module + 当前 `EntityRenderState`（`item: Some`）调用，断言
  handler 收到的 state 全等且 `item` 仍为 `Some`（非破坏性）。
- `can_place_item` / `screen` / `menu_screen` / `EntityRenderLayer::submit` /
  `EntityRenderer::submit` 的**export** 侧投影（guest 接收旧请求）见上面的合成/真实包
  测试；这里覆盖的是 guest→host 方向的 held 调用入参。

## D. 69ab572 legacy profile（旧数值 ID 映射）

`legacy_69ab_profile_guest_uses_old_numeric_export_and_import_ids` 是一个严格 WAT guest：

- `horizon_layout = 7170628247135325645`（legacy profile）；断言
  `module.legacy_wire() == true`。
- 它只回答旧数值 export id **68**（profile 中 `Hooks::can_eat`），不理会当前 name-hash
  id；host `invoke` 经 `legacy_abi1::export` 映射后调用成功，旧回复按
  `legacy_wire` 的旧字段集合（没有 `can_always_eat`）解码：返回 `Some(true)`、
  `vanilla_can_eat=false`、`can_always_eat` 保持。
- 在 hook 内它用旧通用 transport `horizon.host(id=51, ...)` 调 `Host::is_loaded`
  （profile 的旧 import 序号 51 映射到当前 `Host::is_loaded`），带一个旧 String 参数，
  依赖 host 的 `legacy_abi1::import` 按名字转换后成功 serve；返回非零 reply 才继续，
  否则 trap。
- 该测试需要 World phase 的 host 读：用 `with_mods(empty)` +
  `mark_game_thread()` + `PhaseOwner::scope(ModPhase::World)` 提供 dispatcher backend
  与 phase（否则 `access_allowed` 报 Packages）。

**本轮修的实现 bug**：`runtime.rs::control`（`horizon.host` 通用 transport）曾对任何
非保留 id 直接报 `horizon.host carries the reserved ids only, not <id>`，使
`host()` 里的 `legacy_abi1::import` 映射永远走不到，69ab profile 的 numeric import
调用必然 trap。现在只有 `legacy_abi1::legacy(module.wire_layout)`（正好是该旧 layout
指纹）的 guest 才能用 numeric id；其余 guest 仍被拒绝。反例
`non_legacy_layout_cannot_use_numeric_host_ids` 用非-legacy 的 layout 调同一数值请求，
断言失败原因仍包含 `reserved ids only`。

**仍未完成：真实 69ab 包**。仓库里有真实旧 Keystrokes 3.0.1 夹具
（`fixtures/legacy-wire/keystrokes-3.0.1.hmod`）和旧 probe，但它当前无法用
`fixtures/wasm-std-legacy.wasm` 走生产 loader 加载：

1. 该旧 std（core `Cs1SJTbs…`）的 `horizon_group_state` 没有
   `horizon_group_words` 导出，上游 87f37a 的 `Group` 要求 words 并拒绝
   `words: None`（“this shared std is older than the game…”）；这是上游早已存在的门禁，
   本轮没有放宽。
2. 临时绕过该门禁实验后，Keystrokes 的 `horizon_hook` 又不认识新协议对 CALLS 的查询
   `0xFFFFFF04`，load 退出于 `its calls: case 4294967044 does not exist`（旧 69ab
   SDK 的 CALLS 查询协议与现在不同）。

因此 69ab 的真实端到端回归仍被这两项旧协议差异阻塞；上面的 WAT 严格测试只证明
legacy numeric id 映射算法/接线在 2da1c007 下可用，不代表真实 69ab 模组已兼容。

## 仍未覆盖 / 不能据此宣称

- 真实 69ab Keystrokes 端到端（见上）；没有实际旧 69ab 模组可跑。
- 真实 listener 是探针夹具（固定挑战/marker），不是现实模组；`CommandArgumentType`
  里 87f37a 的 `parse/suggest` 行为只在 v0.2.0 里做了最小 `Ok(input)`/空建议。
- 其它 import 侧 `*V1` 解码/返回（`ModContainer`、`ModEnergyBuffer`、`ModFluidTanks`、
  `ClientFishingHook`、`DimensionSettings`、`CommandInvocationV1` 等）没有纳入本轮
  harness（本轮只覆盖 changed export 与 held 渲染回调）。
- iOS / 真机未验证；只在 Windows host 与 macOS CI 的编译结果上看 iOS 门禁（见
  `docs/upstream-horizon-2da1c007.md`）。
- 没有把 lib tests 接入 GitHub Actions 的独立步骤；CI 的 `check-mod-compat.py` 已自动
  包含新的 v0.2.0 夹具（3/3 load pass）。运行 lib tests 需要 NCLR-work 中相应夹具和
  `ios/wasm-std`，或设 `NCLR_WORK_ROOT`。
- lib tests 因真实包加载从 ~1 s 增加到约 38 s；v0.2.0 测试各自加载一次包，没有共享实例
  优化。
