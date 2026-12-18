# NCLR × Horizon 上游更新兼容方案（定制）

本方案面向 NCLR 的长期维护：在持续吸收 Horizon 上游更新的同时，让旧的 ABI 1
模组（尤其是固定 `MOD_ABI = 1` 的模组）尽量不改代码就能继续加载；并让 NCLR
自己的私有模组 API 也能在同一套规则下长期稳定。相关操作手册见
[nclr-private-api-guide.md](nclr-private-api-guide.md)。

## 0. 目标与边界

目标（按优先级）：

1. **旧模组尽量不坏**：老引擎能运行的模组，上游更新后大部分仍能在 NCLR 上加载。
2. **NCLR 特性不丢**：iOS 触控/输入/手把、NclRf ABI 1 层、资源链、性能改动随
   上游更新继续保留。
3. **私有模组可持续**：NCLR 新增的私有 API 不被上游更新冲掉，旧私有模组也不
   用反复重编。
4. **过程可验证**：Windows 上做完宿主能做的检查；iOS/Xcode 构建与真机验证
   明确标记为最后一步，不伪造。

约束：只在 NCLR 仓库的独立上游分支工作（如 `upstream/horizon-2da1c007`），
不合并 `main`，不 force-push，旧分支保留可回退；不触碰其它线程的 worktree。

边界：不可能保证“任意 API 语义变化都不影响旧模组”；本方案要让绝大多数
**可适配的变化**自动/半自动吸收，并把不可适配的 breaking 明确列出来，而不是
靠 `MOD_ABI = 1` 一个数字兜底。

## 1. 现状基线（2026-12-17）

- 当前正式分支：`upstream/horizon-2da1c007`，远端见 git log；底座上游
  `2da1c007d805b4090fc10812762944a3d1a59667`（比 `87f37a793e` 多 144 个提交）。
- 迁移分支：`9ff3d72 feat(engine): port NCLR from Horizon 87f37a to upstream 2da1c007`
  + `ff19fd5 docs`；`upstream/horizon-87f37a` 仍为 `a51bf3c`。
- 这次已经做的兼容工作：
  - 冻结的 1472 个 host import 固定在前面，上游新增的 599 个调用追加在后
    （2026-12-18 main 合并前共 2071；TradeCycling 追加 2071/2072、issue #60 追加 2073 后共 2074），
    media 1459..1467 与 NCLR 追加的 1468..1471 编号不变；
  - `legacy_abi1_payloads` 的 `ScreenView.menu_window` 投影 27→29；
  - `abi/nclr-wire-contract.json` 重新冻结：1738 个 source hash、2071 imports（TradeCycling 后 2073，issue #60 后 2074）、
    1027 exports（旧 846 前缀 + 181 新回调）、新的 generated-host 哈希；
  - `crates/horizon-mod-wasm/src/legacy_abi1.json`（69ab572 legacy profile）不变。
- 已验证：2da1c007 归档 + `prepare-horizon.sh` 重放成功；`check-media-abi.py`
  通过；`cargo check` 通过 `horizon-mod-api-gen` / `horizon-mod-api` /
  `horizon-client --lib` / `horizon-client --tests`；`cargo test -p horizon-mod-wasm
  --lib` **155 passed / 0 failed / 7 ignored**（其中 `runtime_tests::legacy_exports`
  27 个：16 个合成 WAT + 3 个真实 v0.1.0 listener + 3 个真实 v0.2.0 listener +
  2 个 import 侧 held 渲染回调 + 2 个 69ab legacy profile 测试 + 1 个真实 69ab
  Keystrokes 加载/初始化/注册回归）；`copy_probe::with_load_budget` 的进程级预算之外，
  单测的 1 ms 预算已改为 per-module，修掉全量并行时偶发失败（见 runtime 文档）；
  `nclrf-engine-api` 17 项通过。iOS-only 编译修复也已提交（见
  `docs/upstream-horizon-2da1c007.md`）。
- 已用 Rust 1.99.1 + `wasm32-unknown-unknown` rust-std/rust-src 重新生成 std：
  结果与现有 `ios/wasm-std/horizon-wasm-std-1.99.1.wasm` **字节一致**
  （sha256 `c1d04e08…`），std 与 `check-media-abi.py` 的 std 哈希无需改动。
  用 2da1c007 引擎构建的 `cargo-horizon-mod` 重新生成
  `fixtures/wasm-smoke/wasm_smoke.hmod`（`horizon-mod.toml` 的 sha512 更新为
  `cc60cecd…`），`nclr-wasm-verify ios/wasm-std <新 smoke>` 通过。
- **旧 ABI1 模组兼容的现状**：
  - import 侧已覆盖：枚举追加（shape/clip、OpenMenuError、DataKind 等白名单）、
    `LevelDimensionTypeV1`、`TicketController` 旧 u32 入参/返回、以及 7 个追加字段结构
    （`ModContainer`/`ModEnergyBuffer`/`ModFluidTanks`/`SoundPlay`/
    `ClientFishingHook`/`DimensionSettings`/`Screen`）的 `*V1` 解码/返回适配；
    `CommandArgumentValue` 插入 `Long` 的 `CommandInvocationV1` 也已加入。
    `NCLR_DEBUG_CALL_MISMATCHES=1` 现在同时列出 import/export mismatch。
  - export 侧 16 个 changed hook 已全部有兼容处理：15 个显式旧 payload 投影
    （sound×3 用 `SoundPlayV1`；screen×2 回复用 `ScreenV1`；`run_mod_command` 用
    `CommandInvocationV1`；`validate_tickets` controller 用旧 u32 slot；
    `EntityRenderStateV1` 供 4 个渲染 hook；`register_render_pipelines` 用
    `RenderPipelineV1`；`toast_add` 把 `ToastKind::Mod` 降为 `Other`；
    `item_attribute_modifier` 用 `ItemAttributeModifiersV1`/
    `ItemAttributeModifierV1`/`NamedSlotGroupV1` 链；`can_place_item` 用旧事件和旧
    回复）以及 `CommandArgumentType::kind`（只追加了 `CommandArgumentKind` 变体）。
  - 这些路径现在有**合成旧 layout WAT guest 的运行时回归**：每个 changed export
    一个测试，guest 用真实 87f37a export hash、旧布局指纹，host 写出的字节与 `*V1`
    旧 wire 形状逐字节比对，旧形状回复再验证 lift/写回。
  - **真实 87f37a SDK 编译的旧 listener `.hmod`** 有两个版本：
    `fixtures/compat/nclr_legacy_listener-0.1.0-87f37a.hmod`（3,539,967 bytes，
    sha256 `925115dc…d419f`；`toast_add`、`play_sound`）与
    `fixtures/compat/nclr_legacy_listener-0.2.0-87f37a.hmod`（3,550,954 bytes，
    sha256 `f66dcfba…3d59b`；实现/订阅全部 16 个 changed export）。lib tests 走生产
    加载路径（`Package::read` + `horizon_mod_wasm::load` + `loaded.initialize`，用
    `ios/wasm-std`）实例化它们并实际调用：
    - v0.1.0 的 `toast_add`（直接 + `dispatch_toast_add`）与 `play_sound` echo /
      `nclr87:probe/cancel` → `None`；
    - v0.2.0 的 8 个原先未覆盖 Hooks（`play_sound_source`、
      `play_streaming_source`、`item_attribute_modifier`、`run_mod_command`、
      `validate_tickets`、`living_model_posed`、`render_first_person_body`、
      `register_render_pipelines`）、经测试 Registrar 捕获的真实
      `BlockEntityPart::{can_place_item,screen}`、`MenuPart::menu_screen`、
      `CommandArgumentType::kind`，以及注册事件里捕获的 `EntityRenderLayer::submit` /
      `EntityRenderer::submit` handler。
    因此 16/16 changed export 都有真实旧 SDK listener 的运行时证据。共 27 个
    `runtime_tests::legacy_exports` 测试；见
    [nclr-runtime-regression-plan.md](nclr-runtime-regression-plan.md)。命令为
    `cargo test -p horizon-mod-wasm --lib runtime_tests::legacy_exports`。
  - import 侧 `held-EntityRenderLayer::submit` / `held-EntityRenderer::submit` 现在
    也有运行时测试：生成器已有的 `EntityRenderStateV1` 入参适配（`layout_mismatch`）
    让旧 guest 的七字段 state 到达 held handler 时 `item: None` 且旧字段逐项不变；
    当前 layout 调用者保留 `item: Some`。
  - 69ab572 legacy profile 有严格 WAT 测试：layout `7170628247135325645` 的 guest
    用旧数值 export id 68（`Hooks::can_eat`）和旧通用 transport 的数值 import id 51
    （`Host::is_loaded`）成功走名字映射。为此修了 `runtime.rs::control`：它原来拒绝
    所有非保留 id，使 `legacy_abi1::import` 永远不可达；现在只有该精确旧 layout 的
    guest 能用 numeric `horizon.host`，非 legacy guest 仍被拒（反向测试）。
    **真实 69ab 包（Keystrokes 3.0.1）现已可加载**：历史 std
    `ios/wasm-std/horizon-wasm-std-69ab572-legacy.wasm`（sha256 `123d39c4…296b`，与
    `fixtures/wasm-std-legacy.wasm` 同字节，manifest 记录 provenance 为 null）作为第二个
    std candidate 发货；`link.rs` 只对这个精确 hash 放行缺失 `horizon_group_words`，
    `runtime.rs` 只在 mod layout 正好是 legacy profile `7170628247135325645` 时才接受它，
    并对 legacy profile 跳过 69ab 时代尚不存在的 CALLS 查询与 per-name 表比较。
    真实回归测试走生产 `Inventory::read(ios/wasm-std, …)` + `load_packages`，断言
    `refused` 空、`wire_layout==7170628247135325645`、`legacy_wire()`、4 个订阅
    (`MouseButtonPre`/`ClientResourcesReloaded`/`RenderFramePre`/`RenderGuiPost`)、
    `initialize` 与 `install_parts_fixture` 注册成功且未停止，并实际调用
    `client_resources_reloaded` 无 refusal。
    `nclr-wasm-verify ios/wasm-std fixtures/legacy-wire/keystrokes-3.0.1.hmod` 现在通过
    （两个 std candidate 的 shared-library link 都通过）。
  - 旧 87f37a smoke 与两个真实 listener 都通过 `nclr-wasm-verify ... <fixture>`
    （linking、API、initialization），`scripts/check-mod-compat.py` **3/3 pass**，但
    verifier 本身仍只做 load/init，不触发 hook。
  - 仍未覆盖：真实 Keystrokes 的其余 3 个渲染/GUI 订阅 hook（需要 `Host::on` 等真实
    host 能力，测试 FakeHost 未实现）；其它 import 侧 `*V1` 适配（非 changed export /
    held 渲染）没有纳入本轮 harness。iOS/Xcode 与真机验证仍未做（CI 的 iOS-only 编译
    阻塞已修，见 upstream 文档）。
  - 夹具都在 `fixtures/compat/`。

## 2. 总体架构：冻接口 + 适配层 + 自动化

```
NCLR 公共模组 / NCLR 私有模组
              │
  NCLR Mod ABI 1（冻结：编号、签名布局、payload 字段、旧 legacy profile）
              │
  NCLR 兼容适配层（每次上游更新时，主要改这里）
              │
  Horizon 上游（内部代码、实现、性能可随更新变化）
```

一句话规则：**上游更新只允许改变适配层和追加新接口；已经冻结的接口不能让路。**

## 3. 需要维护的冻结物

| 冻结物 | 位置 | 作用 | 维护规则 |
| --- | --- | --- | --- |
| NCLR wire 契约 | `abi/nclr-wire-contract.json` | imports/exports 列表、源文件与生成宿主的哈希、投影说明 | 每次上游更新或加 API 后重新冻结；旧的 import/export 前缀与编号不得移动 |
| 69ab legacy profile | `crates/horizon-mod-wasm/src/legacy_abi1.json` | 旧 69ab572 模组的数值 ID→名称映射（1432 imports / 845 exports，layout `7170628247135325645`） | 永远不改；只能读它做映射 |
| 冻结 import 顺序 | `crates/horizon-mod-api-gen/src/wire/calls.rs` 的 `FROZEN_IMPORTS`（最终应由契约生成） | 为 `numbered_imports` 固定旧编号顺序，新调用排在其后 | 由 `abi/nclr-wire-contract.json` 生成，不再手改；冻结的调用只增不重排 |
| 旧 guest payload 投影 | `wire/host.rs` 的 `legacy_abi1_payloads`（最终改为 `abi/nclr-payload-projections.json` + codegen） | 旧 guest 收不到上游新增字段，返回码兼容 | 按 hook 名声明旧字段列表；不能靠字符串出现次数手写 |

其中旧 846 个 exports 的顺序也保持冻结（契约里保留 846 前缀，新上游回调追加），
防止后续脚本或 legacy 映射依赖顺序时被上游的新 hook 打乱。

## 4. 上游变化分类与处理方式

| 变化类型 | 例子 | 对旧模组的影响 | 处理 |
| --- | --- | --- | --- |
| 新增 host call | 2da1c007 新增 599 个 import | 无 | 编号自动追加在后面；更新契约 |
| 新增 hook / 新类型 | 新增 `can_eat_v2` | 无（旧模组不导出新 hook） | 直接合并；更新契约 |
| host call layout/签名变化 | `Backend::level_block_shape` changed | 使用该调用的旧模组被拒绝 `Call{changed}` | 加旧→新适配器；覆盖不了的列入 breaking |
| hook payload 只增字段 | `ScreenView.menu_window` 27→29 | 旧 guest 解码可能错位 | payload 投影：旧 guest 按冻结字段表编码，新字段不发给旧 guest |
| 删除/重命名 host call 或 hook | — | 使用它的旧模组坏了 | 旧名别名/空实现适配；否则明确 breaking 并通知 |
| 语义/行为改变（签名不变） | 某 API 结果含义改变 | 可能悄悄出错 | 真实旧模组回归测试；记 breaking/变更说明 |
| 纯内部重构、性能、UI | 大多数提交 | 无 ABI 影响 | 正常合并、编译、测试 |

结论：**上游大量更新是前两类（可自动追加）和最后一类（无 ABI 影响）；真正需要
人工适配的是后四类，且应被差异报告自动找出来。**

## 5. 分阶段实施

### P0：让 2da1c007 真正可交付（当前）

1. **（已完成 2026-12-17）** 用 Rust 1.99.1 + wasm32 rust-std/rust-src 重跑
   `cargo-horizon-mod wasm-std`（生成 std 与旧 std 字节一致，无需改 std 哈希），
   并用新引擎重建 `fixtures/wasm-smoke/wasm_smoke.hmod` 与
   `fixtures/wasm-smoke/horizon-mod.toml`；新 verifier 对新 smoke 验证通过。
2. 用新 `nclr-wasm-verify` 跑旧的 87f37a smoke/模组，记录被拒绝的调用。第一个
   是 `Backend::level_block_shape`：为它加第一个旧→新签名适配器，重新验证到
   旧样本通过；按同样方法处理之后的 changed call。
3. 建立最小旧模组回归集（至少 87f37a smoke 以及一个 69ab/legacy layout 样本，
   可在 `fixtures/compat/` 保存 `.hmod` 或生成脚本）；每次更新用
   `nclr-wasm-verify ios/wasm-std <fixture>` 跑一遍并在文档记录 pass/fail 原因。

验收：2da1c007 的新 std + smoke 通过；旧 87f37a smoke 至少不再因为未适配的
changed call 被拒；iOS 宿主与模拟器/真机启动通过。

### P1：把兼容机制工程化（下一次上游更新前）

1. **自动 ABI 差异报告（已实现）**：`scripts/check-abi-diff.py` 用上游
   `horizon-stage surface` 生成当前 `surface.json`/`calls.json`，与提交的
   `abi/nclr-surface-baseline.json.gz` / `abi/nclr-calls-baseline.json.gz` 比较
   （经 `horizon-stage surface-diff`），输出 added/changed/removed 调用与
   surface（hook/type/member，含 payload 字段和 hash 变化），写 `abi-diff.json`
   与 `abi-gate.json`。
2. **门禁（已实现）**：`scripts/check-abi-diff.py` 默认拦未声明的 breaking
   change：changed/removed call 须在 `abi/nclr-call-adapters.json` 的
   `adapted_calls`；其它 surface 条目须在 `abi/nclr-payload-projections.json`
   的 `projected_ids`。additive 自动允许；未声明时退出 1 并列名。
   （声明文件当前均为空列表，因为基线=当前引擎；已用假改 call signature 验证
   失败→声明→通过。详见 `docs/nclr-p1-tooling.md`。）
3. **冻结列表/投影数据化（已实现）**：`FROZEN_IMPORTS` 由
   `scripts/gen-frozen-imports.py` 从引擎 `abi/nclr-wire-contract.json` 校验/
   重写（当前 1472 条等于 contract 2074 条的前缀，`--write` 保留冻结数量）。
   `legacy_abi1_payloads` 也改为从引擎 `abi/nclr-payload-projections.json` 的
   `legacy_abi1_fields`（字段+出现次数）与 `legacy_abi1_callbacks`（函数/旧文本/新文本）
   表编译期读取生成（仍是文本级投影，但数据已集中声明、计数不符会 fail；
   P2.1 的 hook adapter 另见 `abi/nclr-legacy-hook-adapters.json`）；生成
   host 文本与改前逐字节一致（sha256 `f009a66b…`），新旧 smoke 均通过。
   同一 JSON 的 `projected_ids` 仍是下一批上游变化使用的门禁声明（当前空）。
4. **旧模组夹具运行器（已实现）**：`scripts/check-mod-compat.py` +
   `fixtures/compat/expectations.json` 对夹具逐个用引擎验证器加载并比对预期；
   当前旧 87f37a smoke 与真实 87f37a listener 夹具预期均为 pass（该 runner 仍只做
   加载/初始化；hook 的旧 payload 运行时回归由 `runtime_tests::legacy_exports` 的 lib
   tests 覆盖，其中真实 listener 的 `toast_add`/`play_sound` 会被实际触发）。运行方式
   见 `fixtures/compat/README.md`。

验收：对一个假想上游改动（改一个 call 签名/删一个字段），门禁能自动失败并给出
具体名字；加适配器后能重新变绿。

这些 P1 检查已接入 `.github/workflows/ios-build.yml`（Prepare Horizon 后跑 frozen-imports +
ABI gate，Build WASM smoke 后跑旧模组夹具 runner）；新增 CI 步骤尚未在 GitHub Actions
实际触发验证，本地等价命令已通过。

### P2：长期稳定（按需）

1. old-layout→new-signature 适配注册表与代码生成（针对 changed call）——
   **P2.1 已完成 hook 侧最小步**：15 个 legacy hook payload adapter 现在由
   `abi/nclr-legacy-hook-adapters.json`（schema 1；owner::name + ops，生成器按
   `m.owner/m.name` 在 wrapper 内应用，每条 old 必须恰好一次，且 registry 必须
   全部被应用）驱动，P2.1 生成输出字节不变；**P2.2 第一切片**已把 SoundPlay family
   三个 hook 的请求/回复改走 `mod_api::wire::LegacyCodec<T>`（新
   `abi/nclr-legacy-codecs.json` schema；生成 host 哈希与 contract 已同步更新），
   P2.2 第二切片又把 11 个 type-shaped adapter 迁到 `LegacyCodec`（当前仅剩
   `BlockEntityPart::can_place_item` 的字段级 ops）；见 `docs/nclr-p2-adapters.md`。完整 typed
   per-argument codec 与 changed-call 自动注册表仍是下一步。
2. hook payload 的版本化 schema codec（替代文本替换）——P2.1 已把 15 路手写文本
   替换集中为 schema 注册表，但模板仍是文本编辑；类型化 `LegacyCodec<T>` 未做。
3. NCLR 私有 API 与公共 API 统一纳入冻结契约（见私有 API 指南）。
4. 更新节奏：不以每次 `main` 提交为单位追新，建议按周/月或按上游 release
   批量更新；把纯修复/性能/Mod API 变化分开评估，Mod API 变化攒一批再统一
   适配与回归。

## 6. 每次上游更新的标准流程（SOP）

1. **拿上游快照**：确定目标 SHA（tarball/commit），从当前 `upstream/horizon-<旧>`
   新建 `upstream/horizon-<新短 SHA>`；旧分支原样保留，不合并 `main`、不 force。
2. **三方合并**：以旧上游为 base、当前 NCLR 引擎树为 ours、新上游为 theirs 做
   merge；统一 LF，解决冲突与编译适配；保留 NCLR 覆盖层（`port/`、winit、
   素材、根 `Cargo.toml` 成员）。
3. **ABI 预检**：先跑差异报告（P1），确认哪些 import 改了 layout、哪些 hook
   payload 增删字段、哪些接口被删；决定是适配还是明确 breaking。
4. **兼容适配**：加旧→新 call adapter / payload 投影 / 别名；冻结契约只追加，
   重新冻结 `abi/nclr-wire-contract.json` 与（如需）投影表。
5. **重建与验证**：用新引擎重建 wasm std、smoke，更新哈希；跑
   `check-media-abi.py`、Windows 宿主 `cargo check` / 单测、旧模组夹具回归、
   新引擎 verifier。最后在 macOS + Xcode 27 做 `horizon-ios`、`ios/build.sh`、
   `build-launcher.sh`、IPA 与真机触控/Mod/音频回归。
6. **落盘与发布**：生成新的 `vendor/horizon-<sha>.tar.gz.??`、
   `patches/nclr-engine-<sha>.patch`、更新 `prepare-horizon.sh`/
   `build-launcher.sh`、新增 `docs/upstream-horizon-<sha>.md`；提交并推送新
   分支（旧分支保持不动）。
7. **变更说明**：在文档列出本次新增的 call/hook、被适配的 changed call、
   无法适配而需要重编的模组清单。

## 7. 验收标准（每次更新）

- 冻结 import/export 前缀与编号逐一比对不变；新增项全部追加（由门禁检查）。
- `check-media-abi.py`、`wire_guard`、`cargo check`、`horizon-mod-wasm` 单测通过。
- 新 wasm std/smoke 重建并通过 `nclr-wasm-verify`；旧模组夹具回归结果记录在案
  （除明确 breaking 名单外必须通过）。
- iOS 构建（macOS/Xcode）与真机 smoke 通过；未通过项在文档中如实列明。
- 文档、补丁、归档、脚本版本一致，远端同名独立分支已推送。

## 8. 现实预期与风险

- 上游的**新增调用/新增 hook/内部重构**占大多数，这部分在固定编号与追加规则下
  旧模组不受影响。
- 上游的**签名变化/字段变化**需要一个个写适配；适配器成本取决于被改接口和旧
  模组的实际使用情况。语义改变无法自动兼容，只能回归测试后明确 breaking。
- 每次上游更新还要重建 wasm std/smoke 与（至少阶段性）做 iOS 真机验证；这是
  固定成本。若长期不更新 iOS，则宿主通过不代表手机上可运行。
- 不承诺“零重编”：个别必须重建的模组会被列在 breaking 清单；方案目标是让
  **大多数**旧模组无感、其余有清晰迁移路径。

## 9. 与私有 API 的关系

私有 API 也遵守同一套规则：用 `nclr_` 前缀独立文件声明；只追加不改旧签名；
新 API 冻结在契约里（排在公共冻结列表之后）；payload 变化同样要投影。具体
手把手的添加方法见 [nclr-private-api-guide.md](nclr-private-api-guide.md)。

## main 独有 TradeCycling 的语义移植

`main` 的唯一独有提交 `4c8c223` 已 merge（保留历史）并把 TradeCycling 代码语义
移植进 2da1c007 引擎补丁；其旧 0074 补丁/文档编号（1472/1473）不适用于本树。
新 `ServerHost` supertrait 的两个 import 实际追加为 **2071**
（`TradeCycling.can_cycle_trades`）与 **2072**（`TradeCycling.cycle_trades`）；
既有 0..2070 全部不变，`abi/nclr-wire-contract.json` 已 refreeze 为 2073 imports。

## Issue #60：第一人称持物原生手臂

`BlockEntityDrawContext::draw_local_player_arm(ArmSide, PartTransform) -> bool`
作为 host call 追加：**import 2073**（contract 2074 imports），既有 id 全不变；
新增导出 `ArmSide{Left,Right}`，不改 `RenderHandEvent` v2 payload。实现与语义见
`docs/local-player-arm.md`。Windows 测试覆盖见该文档；iOS/WASM 实机仍需验收。
详见 `docs/trade-cycling.md` 与 `docs/upstream-horizon-2da1c007.md`。

## Issue #56 第 2 项：`mob_projectile_launch`

新服务端 cancel export hook + 导出 Wire `MobProjectile`；在真实 AI 的
`launch_mob_projectile` 发 id/入世界前触发，可编辑类型/参数或取消。imports 保持
**2077**；contract exports 追加 `Hooks::mob_projectile_launch` id 1024（共 1028），
旧 export id 不变。详见 `docs/mob-projectile-launch.md` 与
`docs/upstream-horizon-2da1c007.md`。
