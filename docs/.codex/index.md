# NCLR 项目上下文

Last reviewed 2026-12-28

- [features.md](features.md) 记录 SwiftUI 侧边栏、原生资源下载中心、页面转场、动效开关与触控控制器。
- [memory.md](memory.md) 记录实现稳定性、后台下载恢复和构建约束。

## 构建入口

- 新版完整界面使用 `ios/main_l1.m`，由 `scripts/build-launcher.sh` 或 `ios/build.sh` 构建。
- 侧边栏使用 `ios/NCLRSidebar.swift`，通过 `ios/NCLRSidebar.h` 接入根控制器。游戏大厅、版本、模组、光影、资源包、设置及触控主页由 `ios/NCLRLauncherPageContent.swift` 构建。混合编译和运行库打包由 `scripts/ios-swift-support.sh` 处理。
- 独立旧版启动器使用 `ios/main_launcher_only.m`，由 `ios/build-launcher.sh` 构建。
- `bash scripts/build-launcher.sh` 默认生成 Release，自动准备、核实或构建引擎及宿主验证器，再调用 `ios/build.sh`。源码检查和最终 IPA 校验已内置，验证通过后才发布文件名。只构建引擎可加 `--engine-only`。开发包使用 `--dev`，Swift 按文件增量编译，优先复用匹配的 Release 库。显式 `PROFILE=fast` 可固定使用 fast 引擎。manifest 的 `profile` 和 `native_profile` 分别记录实际配置。
- 默认 `NCLR_CACHE_DIR=$PWD/.local/nclr-build`。准备树按基线与补丁序列区分，`bash scripts/prepare-horizon.sh --path` 显示本次路径。持久缓存为同目录下的 `cargo-target/`、`native/` 和 `modules/`。显式指定 `HORIZON_DIR` 时兼容原来的 `$HORIZON_DIR/target` 默认值，跨准备树复用请同时指定独立的绝对路径 `CARGO_TARGET_DIR`。可用 `NCLR_MODULE_CACHE` 指定 Swift 模块缓存。
- 自动复用要求构建时生成的 `*.nclr.json` 和实际产物哈希均匹配。初次构建会调用 Cargo 利用现有依赖缓存。准备树不明或被手工修改时另选空目录。旧流程已独立核实源码、架构、部署目标、配置与库一致时，可显式设置 `HORIZON_DIR`、`CARGO_TARGET_DIR`、`PROFILE`，运行 `bash scripts/build-launcher.sh --prebuilt`。为兼容在途构建，显式指定旧版准备树且目标库存在时，无参数调用也沿用这条路径。脚本从干净基线生成临时副本，逐文件核对旧树源码，保留独立维护的 Cargo.lock 和 target。旧库的编译来源与配置仍需调用方核实，脚本不会补发自动复用凭据。
- 缓存回归使用 `python3 scripts/test-build-cache.py`。补丁、清单和准备逻辑变化时使用 `python3 scripts/test-wasm-std.py --prepare-only`，完整 WASM 回归仍用 `python3 scripts/test-wasm-std.py --ipa <IPA>`。
- `scripts/prepare-horizon.sh` 在基础 iOS 补丁之上按依赖顺序应用触控补丁，包含 touchpad 疾跑触发模式、菜单 Esc 双态图与视角灵敏度。触控专项测试使用 `cargo test -p horizon-client-render --lib touch:: --profile fast -- --skip touch::draw::tests`。
- 社区模组客户端位于 `port/hzr-community`，由 `scripts/prepare-horizon.sh` 复制进干净 Horizon 树；新增或调整源码 overlay 时同步检查 prepare 顺序及逆序验证清单。
- 打包使用应用了当前触控补丁的 `libhorizon_ios.a`，让游戏端读取启动器写入的布局。

## WASM 标准库

- [标准库清单与构建检查](../../ios/wasm-std/README.md) 说明兼容成员来源、最终 IPA 检查与回归入口。

- 已编译同一引擎的设备库与宿主验证器时，可用 `NCLR_USE_PREBUILT_WASM_VERIFIER=1` 运行离线打包。验证器来自同一 `CARGO_TARGET_DIR`，日志记录其 SHA-256，打包仍执行最终 IPA 的 Pulley、API 和初始化检查。
