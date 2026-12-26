# RFC：提供与 NCLR 发行版匹配的可复现 HMOD WASM SDK

## 背景与目标

正在把 Nature's Compass（26.3，原 Fabric 模组）移植为 NCLR 的 Rust/WASM HMOD。物品、世界群系搜索、界面、动态模型及物品组件持久化已使用 SDK 的现有 API 实现，Rust/WASM 编译成功；当前阻塞不是已经确认缺少某个游戏 Hook，而是 guest 与 IPA 所带共享标准库的链接兼容性。

本 PR 是 **诊断记录与 SDK 构建/发布流程 RFC**，不修改引擎运行时、导入编号、ABI、标准库或任何已有 HMOD，也不提交原模组资源。希望维护者确认最新版对应的官方构建方式，再决定修复落点。

## 实测证据（旧版 SDK，非最新版复现）

使用 [SDK ABI 1 Preview 1](https://github.com/NativeCraftLauncherRust/NCLR/releases/tag/sdk-abi1-preview.1)。发行说明明确记录 SDK 对应 V1.0.0 构建 b6a0203，V1.0.0 正式 IPA 的两份 std 与 lock 一致，设备兼容性待验证。此次测试仅针对这个 SDK；当前 main / V2.1.3 未做相同测试，不将旧版失败直接归因于新版。

| 项目 | 实测值 |
| --- | --- |
| SDK 上游 commit | 69ab572dbd1bf2f2924a424f791014e09d9d0b50 |
| NCLR 锁定 commit | b6a0203699ba72f8a30815b5a66061b86200af51 |
| ZIP SHA-256 | 547c29dede90bdf8dea2a89485c8c0cca8d5f9892bcbc29bd3fb398f40c023aa |
| 模组 ABI | 1 |
| Rust | 1.99.1 / 58cf8f9c35b355199727627d07ae34a4e2846d67 |
| 本地 host / target | x86_64-unknown-linux-gnu / wasm32-unknown-unknown |
| SDK lock 中发布 std 的 rustc host | aarch64-apple-darwin |
| SDK toolchain.txt 指定 host | x86_64-pc-windows-msvc |
| 编译 profile | horizon-wasm |
| 官方 cargo-horizon-mod build --wasm | 成功 |
| 官方 cargo-horizon-mod check --json | ok: true |
| SDK verify_mod.py | 退出 2，拒绝 std 符号覆盖 |

SDK ZIP、两份 std 的 SHA-256 均核对通过；未执行 Windows 专用 PowerShell preflight（Linux），而是单独核对哈希和 lock。编译器 commit 和 horizon.build 内的 profile、target、PIC、share-generics 与 shared-artifacts 标志一致。构建产物 2,840,454 字节，SHA-256 为 da0bf875958b2b3ed3606b4c79f7c30eaa3aec4540f790d25ac39411593125c2。因 SDK 校验失败，没有作为可安装模组发布。没有进行 iOS 真机测试。

SDK 校验器在排除基础 linker imports 后检测到 161 个 env imports；旧 std 缺 142 个，1.99.1 std 缺 42 个（匹配 119 个）。例如：

```text
ERROR: no std member satisfies the imports; closest horizon-wasm-std-1.99.1.wasm misses 42 (e.g. ['_RNvNtCsjNp32Lw1kRR_5alloc7raw_vec12handle_error', '_RNvNtCsjNp32Lw1kRR_5alloc5alloc18handle_alloc_error'])
```

代表性缺失：

```text
_RNvNtCsjNp32Lw1kRR_5alloc7raw_vec12handle_error
_RNvNtCsjNp32Lw1kRR_5alloc5alloc18handle_alloc_error
_RNvNvNtCsjNp32Lw1kRR_5alloc3fmt6format12format_inner
_RNvMNtCskIdQdhhYF2z_3std4timeNtB2_7Instant3now
_RNvNtCskIdQdhhYF2z_3std9panicking9take_hook
_RNvNtCskIdQdhhYF2z_3std9panicking8set_hook
_RNvMNtCsgTIbsMpqhMN_9hashbrown3rawNtB2_11Fallibility17capacity_overflow
_RNvXs_NtCsbtbu2WTBEkA_8dlmalloc3sysNtB4_6SystemNtB6_9Allocator5alloc
```

注意：发布的 1.99.1 std 中有同名逻辑对应的不同 mangled symbol，例如 alloc::raw_vec::handle_error 的符号为 _RNvNtCsi1SkbC6YoFd_5alloc7raw_vec12handle_error。不能把 42 个缺失当成 42 个待新增 host API，也不能仅靠改符号名解决。可能是 build-std 的依赖解析、工具链 host、构建配置/metadata 或其他输入差异造成的 crate disambiguator 不同；根因尚未确认。

## 建议：补齐 SDK 发行与复现能力

1. **发行版对应的 SDK 入口**：每个稳定 IPA 发布时提供对应 SDK 下载或可复现的构建说明，明确 NCLR/Horizon commit、mod ABI、wire contract、标准库成员、SHA-256、Rust guest 工具链与支持的 host。不要把引擎自身 Rust 版本与 guest std Rust 版本混为一谈。
2. **统一构建环境**：提供生成 std 和编译 HMOD 的同一套官方输入，包括 rustc/cargo 完整版本、rust-src 版本/哈希、build-std 的依赖锁定或可重建工件、profile 和 flags。若仅支持一种 host，注明可用 host；如支持其他 host，则用同一 IPA std 做新的 guest 兼容性检验。可提供固定 OCI 容器或官方 CI workflow，但不强制特定方案。
3. **可诊断的 preflight**：在模组实际构建前，检测 SDK lock 与官方 std 的匹配。保留逐成员缺失列表，报告实际 compiler/host 和配置，区分包格式正确、WASM std 链接、ABI/注册检查三个阶段；不把 package check 成功当成加载成功。若环境不匹配，失败并提示获取对应 SDK。
4. **复用现有验收工具**：当前 main 已有 scripts/wasm-std.py（inventory 校验）、scripts/build-wasm-smoke.sh、scripts/verify-wasm-std.sh、scripts/check-mod-compat.py 和 scripts/test-wasm-std.py；建议沿用它们及真实 nclr-wasm-verify 的链接/ABI/初始化/注册检查，扩充一个使用 Vec/String、格式化、同步与常见标准库调用的实际 HMOD 源码 smoke fixture，从发布 SDK 在支持的 host 上重新构建，而不是仅校验已经编译好的包。该 fixture 属于建议，尚未运行。
5. **维护兼容契约**：不要以改 guest imports、跳过 verify、放松注册检查或手工拼装标准库来掩盖差异。若需要新增 std 成员，使用官方构建器生成、记录 provenance，并保留旧 ABI 1 成员及其回归测试。若新版发布已经解决此问题，请明确对应的 SDK 与命令。

## 可复现检查步骤（SDK Preview 1）

在解压的 SDK 树中用对应工具链安装 rust-src 和 wasm32-unknown-unknown，构建其自带工具：

```sh
rustup toolchain install 1.99.1 --profile minimal --component rust-src --target wasm32-unknown-unknown
rustup run 1.99.1 cargo build --manifest-path sdk-tree/Cargo.toml -p cargo-horizon-mod --profile fast --locked
# 将 Rust HMOD 源工程置于 SDK 树并设置正确的 horizon-mod-api path dependency。
# 在模组项目中执行官方工具：cargo-horizon-mod build --wasm
# 对生成的 hmod，从 SDK 目录执行：
python3 tools/verify_mod.py /path/to/naturescompass.hmod --lock sdk-lock.json --std-dir std
sdk-tree/target/fast/cargo-horizon-mod check /path/to/naturescompass.hmod --json
```

以上是实际使用流程的等价命令示意；未提供模组资源及最小复现源码。可以先用上面的 std smoke fixture 方案验证通用构建链，再测试完整模组。

## 验收标准

- [ ] 维护者确认当前发行版对应的 guest SDK、编译器/host 与构建步骤；文档可从官网或 Release 到达。
- [ ] 从干净环境构建 smoke HMOD，生成的 env imports 被 IPA 中同一份合法 std 成员覆盖；SDK verify 返回 0，包检查通过。
- [ ] 通过生产 verifier 的链接、API、初始化及注册检查；负例（错误 SDK、损坏 std、未知符号）仍拒绝加载。
- [ ] 不破坏已有已验证 ABI 1 HMOD；至少保留兼容性回归验证。
- [ ] Nature's Compass 完整 HMOD 后续在匹配的 NCLR IPA 上完成真机验证（不在本 RFC 的已验证范围）。

感谢维护者！希望先确认最适合第三方开发者的构建方式，再补齐移植。目前不申请修改搜索或渲染 API；如确认有其他真实 API 缺口，将另行提交独立提案。
