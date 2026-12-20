# 旧模组运行时回归：现状（2026-12-18）

## 状态

`crates/horizon-mod-wasm/src/runtime_tests/legacy_exports.rs` 现有 **27 个运行时测试**，随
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
- **3 个 69ab572 legacy profile 测试**：旧数值 export/import id 映射的正向测试、
  非 legacy layout 仍禁止 numeric `horizon.host` 的反向测试，以及**真实 Keystrokes 3.0.1
  经旧 std candidate 加载/初始化/注册的回归**（见 D）。

本机结果（Windows host，Rust 1.99.1 gnu）：

- `cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports` → **27 passed，
  0 failed**（约 44 s）。
- `cargo test -p horizon-mod-wasm --lib` → **155 passed，0 failed，7 ignored**（约 50 s；
  之前 128 passed / 7 ignored）。
- `scripts/check-mod-compat.py --verifier ... --std ios/wasm-std --verbose` →
  `87f37a-wasm-smoke`、`nclr_legacy_listener-0.1.0-87f37a`、
  `nclr_legacy_listener-0.2.0-87f37a` **3/3 met expectations**（这个 runner 仍只证明
  load/init；运行时断言由上面的 lib tests 做）。`nclr-wasm-verify ios/wasm-std
  fixtures/legacy-wire/keystrokes-3.0.1.hmod` 也通过（package linking、API and
  initialization passed for 1 package）。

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

### D.1 真实 Keystrokes 3.0.1：旧 std + 旧 CALLS 协议的向后兼容

上面两点曾经使真实 69ab 包无法加载；本轮已实现兼容并加了真实回归
`real_69ab_keystrokes_3_0_1_loads_initializes_and_registers_with_the_legacy_std`：

1. **旧 std 仍随候选发货，但只供 frozen legacy layout**。把历史 std
   （652,933 bytes，sha256
   `123d39c44516ea2fed47f9a8099b5a96e35a675cf802a7e9aa4d149cb781296b`，core
   `Cs1SJTbsAhpUU`；与 `fixtures/wasm-std-legacy.wasm` 字节相同）作为
   `ios/wasm-std/horizon-wasm-std-69ab572-legacy.wasm` 加入 `manifest.json`
   （历史编译器/SDK/provenance 如实为 `null`）。新 std 仍排序在它前面，所以正常新模组
   行为不变：候选循环先试 `horizon-wasm-std-1.99.1.wasm`，只有链接/订阅失败才落到旧
   std。`link.rs` 的 words 门禁只对这个精确 sha256 放行 `horizon_group_words` 缺失；
   另一个 std 缺 words 仍按原错误拒绝。`runtime.rs` 在读出 mod layout 后再确认：
   使用这个旧 std 的 mod 必须正好是 `legacy_abi1::legacy(layout)`（69ab572
   `7170628247135325645`），否则拒绝。密码学 sha256 门禁保证不是任意旧/恶意 std。
2. **legacy profile 不再问 CALLS 表**。`horizon_hook` 的保留 CALLS 查询
   `0xFFFFFF04` 是 69ab 之后才有的；对 legacy profile guest，`runtime.rs` 跳过
   `calls_of` / `calls::check`（旧 SDK 是 numeric id，没有 per-name call table 可对）。
   其它 guest 仍然完整验证 CALLS 表。`check_subscriptions` 不用跳过：旧数值 export 0
   (`Hooks::subscribed`) 经 `legacy_abi1::export` 映射后正常应答旧 4 项订阅
   （`MouseButtonPre`、`ClientResourcesReloaded`、`RenderFramePre`、`RenderGuiPost`，
   priority 0、`receive_cancelled=false`）。

真实回归测试走生产 `standard_library::Inventory::read(ios/wasm-std, …)` +
`inventory.load_packages(...)`：第一个 candidate（1.99.1）因缺旧 core 符号失败，第二个
（69ab572 legacy）加载成功；断言 `refused` 空、`wire_layout == 7170628247135325645`、
`legacy_wire()`、4 个订阅 hook、`initialize` 成功、`install_parts_fixture(&loaded.mods)`
（real Registrar、World phase）成功且 `stopped_modules()` 空。另实际调用了订阅的
`client_resources_reloaded`（FakeHost、World phase）无 refusal；`render_frame_pre`
会走到 `Host::on`，而测试 `FakeHost` 对此 unimplemented（harness 缺口，不是 loader
缺口），所以没有把它作为断言。CI 的 `nclr-legacy-wire-probe` 契约就是
load/initialize/register，`nclr-wasm-verify ios/wasm-std
fixtures/legacy-wire/keystrokes-3.0.1.hmod` 通过。

仍然不是现实模组的完整游戏内运行：真实 Keystrokes 的 4 个订阅 hook 中只有
`client_resources_reloaded` 在本 harness 实际调用成功，其余需要 `Host::on` 等 host
能力（由真实游戏提供）；真机/游戏内键盘覆盖不是本回归。`verify-wasm-std.sh` 的
`--check-launcher` 仍要在 macOS 上跑；本机重建 verifier 后已验证两个 candidate 的
standalone shared-library link 与 Keystrokes package。

## 仍未覆盖 / 不能据此宣称

- 真实 69ab Keystrokes：生产加载/初始化/注册 + 一个订阅 hook 已在 lib test 验证；完整
  4 个渲染/GUI 订阅 hook 需要真实 host 回调（`Host::on` 等 FakeHost 未实现），没有在
  本 harness 触发。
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
- lib tests 因真实包加载从 ~1 s 增加到约 50 s；v0.2.0 测试各自加载一次包，没有共享实例
  优化。新增的旧 std 候选使 `check-mod-compat.py` 先对两个 std 各做一次共享库 link
  （都 pass）。

### 测试稳定性：`an_oversized_guest_log_line_is_cut_before_it_is_copied` 偶发失败

原因已查明并修复：`runtime_tests::a_hook_that_runs_past_its_budget_keeps_its_group`
曾把**进程级** `runtime::CALL_BUDGET` 设为 1（约 1 ms epoch tick），跑完才恢复 0。
lib tests 默认并行，同一进程中的
`an_oversized_guest_log_line_is_cut_before_it_is_copied` 若恰好在此期间做 50 KB log
调用，非-load call 的预算就被压到 1 ms；debug build 下一次调用偶尔超过 1 ms → 返回
`None`（断言 `Some(())` 失败）。这是时间窗竞态，所以只在全量并行时偶发。
修复：`State` 增加 per-module 的 `call_budget_override: Option<u64>`，`try_call` 先看它、
再看进程级 `CALL_BUDGET`（`copy_probe::with_load_budget` 的进程级 30 s 行为不变）；该
预算测试只把自己的 module store 的 override 设为 `Some(1)`，不再写全局。修改后连续两次
全量 `cargo test -p horizon-mod-wasm --lib` 都是 155 passed / 0 failed / 7 ignored。

## CI #531 step 13 负向 probe 文案 & 失败诊断（已修）

CI `Regression - frozen SDK real Keystrokes registration` 的负向运行
（`NCLR_TEST_DISABLE_LEGACY_IDS=1`）原先期望在 `nclr-compat-before.log` 里 grep 到旧
wire 解码错误 `Decode(Tag(`。P2.2 的 legacy-std 兼容之后，关闭 legacy id 映射会让
`runtime.rs` 在 link/initialize 之前直接以
`libkeystrokes.so: the pre-87f37a std only serves the frozen 69ab572 legacy profile;
this mod has layout 7170628247135325645 and needs the current std` 拒绝旧 std candidate
（同时 1.99.1 std 因缺旧 core 符号失败），所以旧的 `Decode(Tag(` 文案不再出现，CI
在 `grep -F 'Decode(Tag('` 处以 exit 1 失败，而重定向到 `RUNNER_TEMP` 的 before.log
没有被 cat，看起来只有 `Process completed with exit code 1`。

本地用从 `318bee9`/`0cb131a` 重建的 `nclr-legacy-wire-probe`（fresh `cargo build
--profile fast`）实跑证实：negative exit 101（上述 legacy-profile refusal），
positive exit 0（`PASS: unchanged real Keystrokes linked, initialized and registered
through production Pulley loader`）。`.github/workflows/ios-build.yml` 已改：
negative 期望改为 grep `the pre-87f37a std only serves the frozen 69ab572 legacy
profile`；negative 意外成功、negative grep 不匹配、或 positive 失败时都会把完整
before/after log `cat` 到 job output 再 exit 1。probe 代码不改。

## E. 2026-12-18：旧 NCLR 数值 ID profile 与历史 std（Twilight 等社区模组）

**问题**：更新到 87f37a 后，社区里用旧 NCLR 69ab572 SDK 构建的模组几乎全部无法加载。
发布包（registry revision 124）的 `twilightforest 4.10.3972+horizon.2` 报
`all wasm standard-library candidates failed`：当前 std 缺旧 core 符号，旧 legacy std
又被 layout 检查拒绝。进一步发现这不是 Twilight 一个包：

- `twilightforest 4.10.3972+horizon.2`、`chain 0.3.2`：core hash
  `Cs1SJTbsAhpUU`，对应旧 std `123d39c4…`；layout `1390890841654478048`。
- `appleskin 0.3.1`、`jei 0.8.2`：另一份 Rust 1.99.1 macOS 编译出的旧 std
  `3e961c6b…`（core hash `CsiancVaMSlX`），同样使用旧 NCLR numeric ABI。

旧 NCLR SDK 的生成代码（`D:\nclrf-ref-0021` 的
`target/fast/build/horizon-mod-api-069a778a926de6f0/out/wire_guest_generated.rs`）
给导出和 `horizon.host` 使用顺序数字 ID，且早于 `CALLS` 查询协议。原加载器只识别
upstream 69ab572 的 layout `7170628247135325645` 与 `legacy_abi1.json`；NCLR 当时另
一套 layout `1390890841654478048` 及其数字映射没有登记。

**修复**：

1. `crates/horizon-mod-wasm/src/legacy_nclr.json`：从上述旧 NCLR 生成代码导出的
   1366 个已解析 import（1444 个槽位，78 个空槽；旧 SDK 共 1430 个有数值定义的
   import）与 842 个 export numeric ID 映射，布局 `1390890841654478048`。
2. `legacy_abi1.rs` 按 layout 选择两份 profile；`runtime.rs` 对旧 numeric profile
   跳过 `CALLS` 表校验，并把旧导出/导入 ID 映射到当前按名调用；旧 profile 里的
   导出形状/兼容适配仍走既有 compat 层。
3. `link.rs` 同时认可两份**精确 sha256** 的历史 std：`123d39c4…`（69ab572）与
   `3e961c6b…`（旧 NCLR/macOS 1.99.1）。两者都缺少 `horizon_group_words`，但旧
   SDK 源码的 `GROUP_WORDS` 同为 32，故只放行旧 numeric layout；其它 layout 仍拒绝。
4. `ios/wasm-std` 新增 `horizon-wasm-std-1.99.1_legacy-darwin.wasm`（sha256
   `3e961c6b…`）并更新 manifest/README；候选顺序为当前 87f37a std → 该历史
   macOS std → 69ab572 legacy std。
5. `port/horizon-ios/Cargo.toml` 的 `horizon-client` 恢复
   `horizon-extras`：这是标题 `RUST EDITION` 与 Horizon Settings/Mods 页的编译开关。
   之前的 iOS 构建漏了它，所以页面图标和 RUST 标题一起消失，与 WASM 拒绝无关。

**验证**（本机 Windows host，debug verifier）：

- 四个真实 registry hmod 经 `nclr-wasm-verify ios/wasm-std <hmod>` 全部
  `package linking, API and initialization passed for 1 packages`：
  Twilight、AppleSkin、JEI、Chain。Twilight/Chain 落到 69ab572 std；
  AppleSkin/JEI 落到 macOS 旧 std。
- `cargo test -p horizon-mod-wasm --lib`：**156 passed / 0 failed / 7 ignored**
  （含 `runtime_tests::legacy_exports` 27 passed 与新增
  `nclr_69ab_numeric_profile_maps_to_current_calls`）。
- `scripts/check-mod-compat.py`：既有三份 87f37a/69ab fixture **3/3 pass**。
- 这仍不是完整游戏内行为验证；旧 profile 有 64 个 import 槽位置空
  （`ItemsCapabilityProviders` 60 个、`LevelWriteHost` 4 个），用到它们的旧模组
  仍会得到明确的 unknown-host-call 拒绝，需继续补映射后才能声称全量兼容。

## F. 2026-12-19：旧 numeric profile 闪退、注册级门禁与按包指纹选 profile

**问题**：E 节的 `legacy_nclr.json` 只代表 `nclrf-ref-0021` 那一份旧 NCLR 生成代码
（`Registrar::item_key` 编号 1217），但用户实际安装的 **Twilight Forest
4.10.3972+horizon.1** 与 **Netease Flow 0.1.8** 来自 `nclr-media-engine-1214` 的
旧 SDK 快照（另一份生成代码，`item_key` 是 **1232**，`registration_refusal` 是
1247）。两份 SDK 的 wire layout 都是 `1390890841654478048`，所以按 layout 选择
profile 一定会选错：

- Twilight 调用 `item_key` 时被当成 `registration_refusal`（没有返回数据），guest
  在 `wire_guest_generated.rs` 的注册 wrapper 里 panic：
  `the host answered with a value of the wrong type: Eof`；
- Netease 在同一错配下 `Decode(Tag(15))`；
- 随后 `Mod parts refused: twilightforest:magic_map`，游戏保存 crash report 并闪退。

另：AppleSkin 0.3.1 / JEI 0.8.2 / Chain 0.3.2 实际是 **7170 的 Frozen69ab** profile
（此前 E 节误记为 139 旧 NCLR profile）；Netease/Twilight 才是 139 的 media 快照。

**修复**：

1. **止血**：移除 `layout 139…` 的全局 numeric profile；`legacy_abi1::profile_by_layout`
   只保留唯一无歧义的 7170 → Frozen69ab（直接测试路径用）。生产加载中，139… 旧
   numeric 包若没有验证过的包指纹，会在初始化/注册前被明确拒绝；不会进入 guest 注册
   代码。Keystrokes 等 7170 已知包保持可用。`legacy_nclr.json`（nclrf-ref 表）删除。
2. **注册级门禁**：`nclr-wasm-verify` 在 `loaded.initialize` 之后执行
   `mod_api::__private::install_parts`（`rule_schema`，dimension shape 用 permissive
   validator；verifier 没有真实世界，真实客户端仍用真实校验），即真实跑
   `Hooks::register` + Part 注册，再检查 `loaded.stopped_modules()`。`release-verifier`
   feature 打开 `mod_api/testing`。verifier 现在安装 log logger，所以 trap/拒绝原因
   会直接打印。`check-mod-compat.py` 的 fixture 集新增 5 个真实旧 numeric 包
   （Twilight horizon.1、horizon.2、Netease 0.1.8、AppleSkin 0.3.1、Keystrokes 3.0.1；
   前四个是只保留原 manifest+mod.wasm 的 trimmed 副本，guest 字节完全一致）。
3. **profile 识别与正确旧 SDK 映射**：
   - `legacy_abi1::LegacyProfile`：`Frozen69ab`（`legacy_abi1.json`, layout 7170）与
     `NclrMedia`（`legacy_nclr_media.json`, layout 139）。`legacy_nclr_media.json` 由
     `nclr-media-engine-1214` 的真实 `wire_guest_generated.rs` 生成（1390 个 import、
     843 个 export）；旧生成代码的拆分 trait owner（`ItemsRegistrar`、`prelude ::
     LevelsBackend` 等）规范化为当前 boundary owner（`Registrar`、`Backend` 等），
     并验证所有 import/export 名字都在当前 boundary 中。
   - **不再用 layout 猜 profile**：`legacy_packages.json` 用精确
     `mod.wasm` SHA-512 → profile 的 allowlist。目前条目：Frozen69ab——Keystrokes
     3.0.1、AppleSkin 0.3.1、JEI 0.8.2、Chain 0.3.2；NclrMedia——Twilight horizon.1、
     Twilight horizon.2、Netease Flow 0.1.8。未列出的 numeric 包一律 fail-closed 并
     提示重编，不再可能用错表触发 panic。
   - `legacy_abi1::adapt_host_call`：旧 media `add_dimension` 的
     `DimensionSettings` 是 49 字段（无 `flat`、无 `hide_*`），而当前旧 layout 的
     generated decoder 期望 `DimensionSettingsV1`（50 字段）。在 `horizon.host` 分发前
     把 `String + 49-field` 转成 `String + V1`（在 generator 后插入默认
     `FlatGenerator`），其余字节不动；Twilight 的 `add_dimension` 因此能正常注册。

**验证**（本机 Windows host，debug verifier）：

- `check-mod-compat.py`：既有 3 个 + 新增 5 个 = **8/8 PASS**（每个都到
  `package registration passed`）。
- `cargo test -p horizon-mod-wasm --lib`：**158 passed / 0 failed / 7 ignored**
  （含新增 profile/allowlist/owner-boundary 4 个 legacy_abi1 测试）。
- 手工逐包验证：上面 7 个真实旧包均 `package registration passed`；`appleskin 0.4.1`
  仍被清晰拒绝（它的 layout 16269… 不是已验证旧 numeric profile，维持不加载、不崩）。
- `nclr-wasm-verify` 的 `NCLR_TEST_DISABLE_LEGACY_IDS=1` 负向路径仍得到旧的 pre-87
  std 拒绝文案（CI grep 保持匹配；`nclr-legacy-wire-probe` 走同一
  `profile_by_module_sha512` 禁用路径）。
- 未在真实 iPhone / 游戏中实测，也未覆盖 Twilight 所有世界生成/玩法 hook 的旧
  payload 差异；注册阶段已验证，运行时其余差异按后续实测/报告继续补。


## G. 旧 SDK 接口回归（取代 F 节中的逐包指纹匹配）

生产加载器不再读取模组名单。它读取 WASM 导出的方法和实际调用指令，
交叉检查 SDK 的多个接口编号、历史标准库、ABI 和布局。新版标准库继续执行
命名 CALLS 验证。包完整性和标准库哈希校验保留。

- Frozen69ab 与 PreMedia 使用相同的线上编号。PreMedia 在模组内部先做了一次转换，
  例如 `declare_block_entity_type` 在生成代码中使用 1190，送达宿主时已经是 1165。
- NclrMedia 的 1468 个导入、843 个回调与冻结接口表逐项比对。NclrFood 在其后
  增加 4 个调用，保留旧表的上界。
- 注册维度时先补充 flat。更早的 SDK 缺少五个可选光照字段，只有补充默认值后
  能完整解码且没有多余字节，才接受该转换。

在干净的引擎目录执行 `scripts/prepare-horizon.sh` 后构建验证器。
运行 `python3 scripts/check-mod-compat.py --verifier PATH --community-dir DIR`
可逐包测试目录内能单独加载的 WASM 包。纯数据包需另行检查资源和数据加载。
验证器不会代替真机渲染、进入世界、多人联机和多模组组合测试。
