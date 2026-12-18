# NCLR P1 自动化工具

P1 的目标是把每次上游更新的 ABI 兼容检查变成可重复、可失败的自动流程。
本页记录已经落地的脚本、数据文件与剩余边界。

## 1. ABI 差异报告与门禁：`scripts/check-abi-diff.py`

它把**当前引擎**的 `horizon-stage surface` 输出与提交在仓库里的基线比较：

- `abi/nclr-surface-baseline.json.gz`（当前 2da1c007 引擎的 surface，hash
  `41e4565dfff6c4c5b74357009414510c`）
- `abi/nclr-calls-baseline.json.gz`（同一引擎的 calls/core；每个调用有 signature
  与 owned shapes）

用法（需要先用当前引擎构建 `horizon-stage`）：

```bash
# in the prepared engine tree
cargo build --profile fast -p horizon-mod-api-gen --bin horizon-stage

# in NCLR-work
python3 scripts/check-abi-diff.py \
  --stage /path/to/horizon-stage --engine-root /path/to/prepared-engine \
  --out target/nclr-abi
```

脚本执行：

1. `horizon-stage surface ENGINE_ROOT OUT/surface.json --calls OUT/calls.json`；
2. 解压基线，运行上游的 `horizon-stage surface-diff ... --json OUT/abi-diff.json`；
3. 打印上游报告并写 `OUT/abi-gate.json`；
4. 门禁规则：
   - `added`（additive）自动允许；
   - `call:<Owner::method>` 的 `changed`/`removed` 必须出现在
     `abi/nclr-call-adapters.json` 的 `adapted_calls[].key`；
   - 其它 surface 条目（hook/type/member；例如 payload 字段变化）的
     `changed`/`removed` 必须出现在 `abi/nclr-payload-projections.json` 的
     `projected_ids`；
   - 有未声明 breaking change 时退出码 1 并逐条列出。

`--report-only` 只生成报告不拦；`--update-baseline` 是审阅并接受改动后的显式
重基线步骤（覆盖 `abi/nclr-*--baseline.json.gz`）。两个声明文件当前都为空，
因为基线等于当前引擎；`nclr-call-adapters.json` 里另有
`existing_legacy_adapters_vs_87f37a_for_reference` 仅作历史参考，门禁不读取它。

已验证：

- 当前引擎对基线：`Surface: identical`，`ABI gate: no changes`，退出 0；
- 把基线 calls 中 `Backend::level_block_shape` 的 signature 改成假值：退出 1，
  报 `UNDECLARED [breaking/changed] call:Backend::level_block_shape`；
- 在临时副本的 `adapted_calls` 声明该 key 后重跑：`undeclared breaking: 0`，
  `ABI gate OK`，退出 0。

## 2. FROZEN_IMPORTS 数据化校验：`scripts/gen-frozen-imports.py`

单一事实来源是 prepared engine 里的 `abi/nclr-wire-contract.json`。脚本读取
contract 的 2074 条 imports（含 TradeCycling 追加 2071/2072、issue #60 追加 2073），和
`crates/horizon-mod-api-gen/src/wire/calls.rs` 的 `FROZEN_IMPORTS` 比较：后者
必须等于 contract imports 的前 N 条（当前 N=1472，即 87f37a 冻结前缀）。

```bash
python3 scripts/gen-frozen-imports.py --engine-root /path/to/prepared-engine
# reviewed rewrite from contract:
python3 scripts/gen-frozen-imports.py --engine-root /path/to/prepared-engine --write
```

当前输出：`FROZEN_IMPORTS OK: 1472 frozen imports match contract prefix (of 2074 total imports)`。
`--write` 会保留现有 N（不改变冻结数量），只按 contract 重写条目，防止手工漂移。
`legacy_abi1_payloads` 的字段/回调投影已从同一份 `abi/nclr-payload-projections.json` 的 `legacy_abi1_fields` / `legacy_abi1_callbacks` 编译期读取（见第 3.1 节）。

## 3.1 legacy ABI1 payload 投影表

引擎 `abi/nclr-payload-projections.json`（与 NCLR-work 的 `abi/nclr-payload-projections.json`
同一份数据、由 patch 带入 prepared engine）现在同时是：

- 门禁声明：`projected_ids`（被 `check-abi-diff.py` 读取）；
- `legacy_abi1_payloads` 的数据源：`legacy_abi1_fields`（field 文本与预期出现次数）
  和 `legacy_abi1_callbacks`（函数名、旧 r.take 文本、新文本）。

生成器 `crates/horizon-mod-api-gen/src/wire/host.rs` 用 `include_str!` 在编译期嵌入它；
字段出现次数不符或回调匹配数不是 1 会返回错误，不再靠手改 Rust 字符串。当前字段：
`p1.screen.menu_window` 29、`p1.current.menu_window` 1、`p1.new.menu_window` 1、
`p1.can_always_eat` 1；回调 `can_eat`。改完数据后需重跑生成/契约哈希（contract 的
generated host sha256 应仍为 `f009a66b…`，已实测）。

## 3. 旧模组夹具运行器：`scripts/check-mod-compat.py`

`fixtures/compat/expectations.json` 记录每个旧 `.hmod` 的预期加载结果，脚本调用当前
引擎的 `nclr-wasm-verify` 并比对。当前 `87f37a-wasm-smoke` 预期 `pass`（仅
linking/API/initialization，不代表 changed hook 的运行时 payload）。

```bash
python3 scripts/check-mod-compat.py \
  --verifier /path/to/nclr-wasm-verify --std ios/wasm-std --verbose
```

## 4. 建议的每次上游更新检查顺序

1. 重放/合并引擎后，在 prepared engine 构建 `horizon-stage`；
2. `python3 scripts/check-abi-diff.py ...`：读 `abi-diff.json`/`abi-gate.json`，
   给 changed/removed call 实现适配并在 `nclr-call-adapters.json` 声明，给 payload
   变化实现投影并在 `nclr-payload-projections.json` 声明，重跑至 `ABI gate OK`；
3. `python3 scripts/gen-frozen-imports.py --engine-root ENGINE` 必须通过（必要时
   `--write` 后重新生成并提交契约/patch）；
4. 重建 wasm std/smoke 并跑 `nclr-wasm-verify`；`python3 scripts/check-mod-compat.py`
   必须全部符合预期；
5. 审阅后再用 `--update-baseline` 把基线更新为新引擎并提交（旧分支仍不覆盖）。

## 5. 仍未完成的部分（P1/P2 现状）

- P1 的旧 16 个 changed export hook 运行时投影已全部实现，并有 27 项
  `runtime_tests::legacy_exports` 测试（含真实 v0.1.0/v0.2.0 listener 与真实
  69ab Keystrokes）；见 `docs/nclr-runtime-regression-plan.md`。
- **P2.1 已完成**：15 个 legacy hook adapter 从 `host.rs` 的手写 if-chain/文本字面
  迁到 schema 化的 `abi/nclr-legacy-hook-adapters.json`（owner::name + ops，
  exactly-once 校验，生成输出字节不变）。细节与后续 typed codec 计划见
  `docs/nclr-p2-adapters.md`。**P2.2 第一切片**已把 SoundPlay family 三个 hook 的
  请求/回复改为 `mod_api::LegacyCodec<T>`（`abi/nclr-legacy-codecs.json`），当前仅剩
  `BlockEntityPart::can_place_item` 字段级 ops adapter；P2.2 第二切片迁完其余
  type-shaped hooks。`legacy_abi1_fields`/`legacy_abi1_callbacks` 仍是
  `nclr-payload-projections.json` 里的声明；整体仍未是完全的类型化 Wire codec。
- 已接入 `.github/workflows/ios-build.yml`：Prepare Horizon 后运行 `gen-frozen-imports.py`、构建 `horizon-stage` 并跑 `check-abi-diff.py`；Build WASM smoke 后构建 `nclr-wasm-verify` 并跑 `check-mod-compat.py`。新增步骤尚未在 GitHub Actions 实际触发验证（本地等价命令已通过）。
- `horizon-stage surface-diff` 的判断是上游的 API 兼容规则；NCLR 自己的旧 guest
  layout 适配器（`COMPATIBLE_CHANGED_CALLS` 等）不在 diff 工具的语义里，需与
  声明文件和 `check-mod-compat.py` 一起使用。
