# Horizon 87f37a 上游移植分支

本分支（`upstream/horizon-87f37a`）把 NCLR 固定的 Horizon 引擎从
`69ab572dbd1bf2f2924a424f791014e09d9d0b50` 移植到
`87f37a793e5d08fbce702adf80f12c1f943157de`（2026-12 上游主线）。
它不合并 `main`。

## 当前接入方式

- `vendor/horizon-87f37a.tar.gz.??` 是上游源码归档。
- `scripts/prepare-horizon.sh` 解压归档、覆盖 `port/horizon-ios`、`port/hzr-*`
  和 `port/winit`、把 `port/horizon-ios` 等加入工作区，然后应用
  `patches/nclr-engine-87f37a.patch`。
- `patches/nclr-engine-87f37a.patch` 是 NCLR 相对该上游的引擎改动（含 iOS
  触控/手把、Mod API 接入、资源链和性能优化）。它不包含 `port` 目录、
  winit、触控/手把素材和根 `Cargo.toml`；这些由 prepare 脚本覆盖。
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
`ios/wasm-std`。该目录当前的两个成员是用 `69ab572` 的 SDK 生成的；如果校验器
因 Mod API 布局变化拒绝它们，需要按 `ios/wasm-std/README.md` 重新生成成员。

## 已验证与未完成

已验证：

- Windows 宿主 `cargo check -p horizon-client --lib` 通过（合并提交
  `14ce02f140`）。
- `horizon-hdr`、`horizon-client-core`、`horizon-threads` 的
  `cargo check --target aarch64-apple-ios` 通过。
- 用归档、覆盖层和单一补丁重新执行 prepare 后，源码树与合并树逐文件一致
  （仅根 `Cargo.toml` 的成员顺序不同）。

未完成/需 macOS 确认：

- 未在 Xcode/iOS 目标上完成 `horizon-ios` 静态库构建；宿主缺 `xcrun`，
  `ring` 等 C 依赖无法在 Windows 上发出 iOS 目标。
- `scripts/apply-nclrf.py` 的 NclRf ABI 1 完整系列（旧编号补丁和
  `vendor/nclrf/engine/series`）尚未移植到新基底；CI 中
  “Apply complete NclRf ABI 1 series”步骤在本分支不能直接运行。
- NCLR 旧编号补丁（0025/0032/0033/0046/0063 等）中部分消费端逻辑在本次
  合并层里本来就不存在；本次只补齐了 `horizon-ios` 所需的入口符号，没有
  恢复那些消费端改动。

## 排查提示

- `cargo check --target aarch64-apple-ios` 中 `horizon-client-render` 会拉入
  `ring`，需要 Xcode 的命令行工具；只有 `horizon-hdr`、`horizon-client-core`
  和 `horizon-threads` 能在无 Xcode 的机器上检查。
- 本分支的宿主测试、iOS 构建和 `verify-wasm-std` 结果都应在合并前重新验证。
