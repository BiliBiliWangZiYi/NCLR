# Horizon 87f37a 上游移植分支

> 历史文档：本文记录以 `87f37a793e` 为底的移植。当前分支 `upstream/horizon-2da1c007`
> 已更新到 `2da1c007d805b4090fc10812762944a3d1a59667`，接入方式和验证记录见
> [upstream-horizon-2da1c007.md](upstream-horizon-2da1c007.md)。

本分支（`upstream/horizon-87f37a`）把 NCLR 固定的 Horizon 引擎从
`69ab572dbd1bf2f2924a424f791014e09d9d0b50` 移植到
`87f37a793e5d08fbce702adf80f12c1f943157de`（2026-12 上游主线）。
它不合并 `main`。

## 当前接入方式

- `vendor/horizon-87f37a.tar.gz.??` 是上游源码归档。
- `scripts/prepare-horizon.sh` 解压归档、覆盖 `port/horizon-ios`、`port/hzr-*`
  和 `port/winit`，把 `port/horizon-ios` 等加入工作区，然后应用
  `patches/nclr-engine-87f37a.patch`，最后用 `scripts/check-media-abi.py`
  检查冻结的 ABI 契约。
- `patches/nclr-engine-87f37a.patch` 是 NCLR 相对该上游的引擎改动（含 iOS
  触控/手把、Mod API 接入、资源链和性能优化），也携带原先由 69ab572 上的
  `scripts/apply-nclrf.py` 单独应用的完整 NclRf ABI 1 层：`nclrf/engine-api`、
  `vendor/nclrf/engine/series` 的引擎改动、legacy wire 桥、重新冻结的
  `abi/nclr-wire-contract.json`，以及依赖它们的消费端补丁。它不包含 `port`
  目录、winit、触控/手把素材和根 `Cargo.toml`；这些由 prepare 脚本覆盖，
  `nclrf/engine-api` 由补丁创建、由脚本加入 workspace。
- 该补丁是在探针 Horizon worktree（`nclr-nclrf-probe`，不在本仓库）里由提交
  `14ce02f140` → `4ddf655463` → `7aaac753cf` 整合后导出的；本分支把结果落盘为
  `f336479`，再由 `9e3bdba` 修正三处按旧语义断言的 layout 拒绝测试夹具。用归档
  和 prepare 重放后，除根 `Cargo.toml` 的 workspace 成员、归档自带的
  `CLAUDE.md` 以及这三处测试例外，与 `7aaac753cf` 的树逐文件一致。
- `scripts/apply-nclrf.py` 仅保留作 69ab572 时代的历史记录；在本分支运行会以
  非零退出码直接拒绝（旧补丁序列不能叠加到已含 NclRf 的新基底上）。
- 旧的逐项补丁（`ios-all.patch`、`ios-frame-generation.patch` 等）保留在
  `patches/` 中作为历史参考，本分支不再应用。

## 从源码构建（macOS）

```bash
rustup target add aarch64-apple-ios wasm32-unknown-unknown
HORIZON_DIR="$PWD/.local/horizon" bash scripts/prepare-horizon.sh

cd "$HORIZON_DIR"
IPHONEOS_DEPLOYMENT_TARGET=15.0 \
  cargo build -p horizon-ios --target aarch64-apple-ios --profile release
cd -

HORIZON_DIR="$PWD/.local/horizon" PROFILE=release bash scripts/build-launcher.sh
```

`ios/build.sh` 会调用 `scripts/verify-wasm-std.sh`，用新引擎的宿主验证器检查
`ios/wasm-std`。本分支已用新引擎的 `cargo horizon-mod wasm-std` 重新生成
`horizon-wasm-std-1.99.1.wasm`（见 `ios/wasm-std/manifest.json` 的 provenance）；
旧的 `horizon-wasm-std.wasm` 会被 87f37a 加载器拒绝，已移出随包目录，仅保留为
`fixtures/wasm-std-legacy.wasm` 回退回归夹具。

## 已验证与未完成

已在 Windows 上验证（本轮；Horizon Launcher 自带 Rust 1.99.1
x86_64-pc-windows-gnu 与自带 gcc，target 目录放在纯 ASCII 路径）：

- 全新归档 + `scripts/prepare-horizon.sh` 成功；prepare 末尾的
  `scripts/check-media-abi.py` 通过（旧 1459 imports、846 callbacks、9 media
  calls、legacy profile，以及追加的 fake_player_shown / player_food_rules /
  player_set_food_rules / client_entities_in_range）。重放树与探针提交
  `7aaac753cf` 逐文件一致（除上面说明的 `Cargo.toml`、`CLAUDE.md` 与三处已
  修正的 layout 测试夹具）。
- `cargo metadata --no-deps`：106 个包，含 `nclrf-engine-api`、`horizon-ios`。
- `cargo test -p nclrf-engine-api`：17 passed，0 failed。
- `cargo check -p horizon-world --lib`：通过。
- `cargo check -p horizon-client --lib`：通过（12 warnings）。
- `cargo check -p horizon-client --tests`：通过（12 warnings）。
- `cargo test -p horizon-mod-wasm --lib`：128 passed，0 failed，7 ignored。首跑为
  125 passed / 3 failed：三个手写 guest 假设“layout 不一致必然拒绝”，但 NclRf
  对缺失 `horizon_mod_abi` 的 legacy guest 按 ABI 1 放行 layout 差异；给这三个
  夹具显式导出 `horizon_mod_abi=0` 后通过（`9e3bdba`）。
- `scripts/test-wasm-std.py` 的 `check_loader` 9 项回归用上面的验证器全部通过：
  `layout_fixture` 已按 NclRf 语义改为不兼容 mod ABI + 当前 transport 签名
  （`9e3bdba`）。
- `cargo build --profile fast -p horizon-mod-wasm --features release-verifier
  --bin nclr-wasm-verify`：通过；用它验证 `ios/wasm-std` 与新重建的
  `fixtures/wasm-smoke/wasm_smoke.hmod`：共享库链接、API 与初始化均通过
  （1 package）。`fixtures/wasm-smoke/horizon-mod.toml` 随之更新为新的 smoke
  `mod.wasm` 的 sha512（`e94cf072…`）。
- `bash scripts/check-launcher-source.sh`、`bash -n scripts/prepare-horizon.sh`、
  `bash -n scripts/build-launcher.sh`、`python -m py_compile scripts/apply-nclrf.py`
  通过；`python scripts/apply-nclrf.py` 按预期以退出码 1 拒绝运行。
- （上一轮、`14ce02f140` 与 `77bab47` 的记录，未在本轮重跑）Windows 宿主
  `cargo check -p horizon-client --lib`、`cargo check --tests` 通过；
  `horizon-hdr`、`horizon-client-core`、`horizon-threads` 的
  `cargo check --target aarch64-apple-ios` 通过；新 wasm std 成员通过
  `nclr-wasm-verify` 的共享库链接检查。本机当前只有 host 的 rustlib，无法重跑
  iOS target 检查。

未完成/需 macOS 确认：

- 仍未在 Xcode/iOS 目标上完成 `horizon-ios` 静态库构建；Windows 没有
  `xcrun`/iPhoneOS SDK，`ring` 等 C 依赖无法发出 iOS 目标。下一步是在 macOS +
  Xcode 27 上按上面的命令构建 `horizon-ios`、`ios/build.sh`、`build-launcher.sh`
  并做真机验证（启动、触控/手把、Mod 加载、音频、legacy wire 回归）。
- 该 workflow 只有 `push: main` 和 `workflow_dispatch`，本分支没有已记录的
  Actions run；需要在 GitHub 手动 dispatch `nclr-build`。
- 测试脚本债务：`scripts/test-wasm-std.py` 的 `check_preparation` 仍反向撤销旧的
  逐项补丁序列，未适配单补丁接入；`check_preflight` 需要 macOS 打包工具链。
  `check_loader` 与生产验证器的直接调用已通过，但整个脚本还不能在 Windows 上
  跑完。

## 排查提示

- `cargo check --target aarch64-apple-ios` 中 `horizon-client-render` 会拉入
  `ring`，需要 Xcode 的命令行工具；只有 `horizon-hdr`、`horizon-client-core`
  和 `horizon-threads` 能在无 Xcode 的机器上检查。
- 本分支的 iOS 构建和完整 `verify-wasm-std`（如 `--check-launcher` 冒烟包）
  仍应在 macOS 上重新验证。
