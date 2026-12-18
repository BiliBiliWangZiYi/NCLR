# Java 跨版本联机测试资源登记

本次开发于 2026-12-18 启动。所有专用测试文件集中在仓库内、已忽略的 `.local/protocol-work-4hXpquaP/`，下表均相对该目录。最终状态见下方记录。不要清理其它 `.local/`、`target/`、玩家目录或 Java 安装。前期调研目录 `/private/tmp/nclr-read-j985RDZv` 已清理。

| 路径 | 用途 | 清理条件 |
| --- | --- | --- |
| `baseline/`、`overlay/` | 从指定 vendor 基线按序处理补丁和维护源文件 | 最终补丁已重新生成并验证 |
| `engine/`、`target/` | 全新 prepare 树、宿主探针、Rust 测试与编译输出 | 无活跃 Cargo、编译或测试进程 |
| `spec/` | npm 隔离安装的 minecraft-data、minecraft-protocol、prismarine-nbt、prismarine-chunk 及其依赖 | 映射已生成，测试结束 |
| `harness/` | 下载与测试辅助脚本 | 复现步骤已随测试代码保留 |
| `jars/` | 按本地官方清单下载并验证 SHA-1 的各版本服务器和元数据 | 所有服务端停止，禁止提交或打包 |
| `servers/` | 本机测试服配置、临时世界、运行日志和自动解包的库 | 仅限 127.0.0.1，全部停止后清理 |
| `reports/`、`replay/`、根目录日志 | 临时版本比对、测试报告与本地协议样本 | 只保留脱敏结果，原始样本不提交 |

安装依赖可能填充系统已有的 npm 和 Cargo 共用缓存。只读使用已有的 Minecraft 版本清单和 NCLR `.local/direct/assets/` 资源。共用缓存、已有资源和项目源码不属于本次清理范围。

## 运行与清理状态

- 2026-12-18 15:56 CST 已创建专用目录，首次协议探针编译结束。已获用户同意在专用目录接受 EULA，尚未启动服务器。
- 15:59 CST 本机测试协调器 `harness/run.py` 使用 127.0.0.1 的 34810–34813 端口。逐次启动时间、PID、端口、退出码写入 `servers/activity.log`，版本独立工作目录为 `servers/<版本号>/`。每轮结束发送 stop 并回收进程。根目录 `names.json`、`fields.json` 是临时包结构索引。
- 16:10 CST 已校验 53 份服务器 JAR，已采集 39 份旧版回放。首轮 764–776 连接完成，777 触发本机测试服白名单。只在隔离的 `servers/26.3/whitelist.json` 加入本机测试角色 HorizonProbe。辅助脚本、格式化与补丁生成文件都留在专用目录。未修改玩家文件、系统 Java 或非测试服务器。
- 16:18 CST 26.3 白名单复测通过，14 组 764–777 原版登录、位置和区块均有记录。因系统 Cargo 索引缺失，新增 `cargo-home/`，使用项目现有 `.local/cargo-home` 的独立副本。仅专用目录内的副本可随测试一起清理。
- 16:34 CST 原版服二次抽测通过，正在用 34810 逐一测试 39 个旧版服务端。新增 `ui/` 存放本次 Swift、Objective-C 模块缓存及检查日志。重建引擎时专用目录内的 `discard-*` 为自动删除的一次性树。构建用的 `cargo-home/` 已补齐缺少的公开依赖。根目录的 `*.py`、`*.sh`、`replay.rs`、`test-replay` 为一次性验证工具。
- 16:46 CST 初轮 52 个协议、53 个原版服务端基础连接均已跑通。交互复测仍使用 34810–34813 和同一批独立世界。新增专用目录里的 `acceptance`、`accept-build.py`、`harness/{play,debug}.py`、`*-detail.bin.z`、`*-game.log` 及各隔离世界里的测试角色 `.prev` 备份。测试角色仅为本机离线 HorizonProbe。启动器源码检查产生的 `ui/`、Cargo 测试日志、`__pycache__/` 也在专用目录中。补丁复验使用短时 `.wasm-prepare-*` 和系统临时目录下的 `nclr-verify-*`，由 TemporaryDirectory 退出时自动回收。
- 17:02 CST 使用已校验的 1.13–1.20.2 原版 JAR 生成 26 份本地注册表报告，位于 `registry-reports/`，含服务端解包库、报告、日志，合计约 561 MiB。未安装系统依赖。运行 `spec/audit.cjs`、`harness/registries.py` 及 `source-sounds.json` 用于逐版比对。战斗测试复用 127.0.0.1:34812，独立目录 `servers/battle-<版本号>/`，三名本机离线测试角色 HorizonProbe、NclrTarget、NclrGuard。战斗日志 `reports/*-combat.log` 和 `reports/battle-*.log`。所有文件仍在本次专用目录，测试角色不使用玩家账号。
- 17:10 CST 新增 `servers/duel-<版本号>/` 和 `servers/client-<版本号>/`，分配 34812–34813 给战斗，34810–34811 给真实网络会话，同一服务端不并用一个世界。战斗服仅用上述三个测试角色，较新版本仅将这三人加入测试白名单。新增 `reports/combat-matrix-*.log`、`reports/joins-*.log`、`reports/client-*.log`、`rust-tests/`、`harness/client.py` 和 `deepseek-{review,maps}/`，存放本机复测日志、临时文件和独立校验脚本，无系统服务或计划任务。
- 17:22 CST 增加 `harness/nether.py`、`servers/nether-*/`、`replay/*-nether.bin.z`、`reports/nether-107.log` 与 `reports/replay-nether.log`，用于还原 1.9.0 下界的未使用调色板项。新增的正式测试脚本在专用目录的 `run-game-*/`、`run-verify-*/` 等新目录逐次创建一次性世界，根目录 `activity.log` 与先前的 `servers/activity.log` 分别记录两套测试的启停。宿主机网络单测仅临时绑定随机回环端口，退出后回收。新增 `acceptance-recipes`、`client-test-list.txt`、`tests-*.log`、`target/aarch64-apple-ios/`、`test-assets/`、`get-client.py`、`assemble*`。其中 `test-assets/` 的官方 26.3 客户端、资源索引、必要的资源对象和本地生成表仅用于本机测试，禁止随仓库/安装包分发。
- 17:40 CST 新增 `acceptance-tick`、`game-test-list.txt`、`run-engine-*/`、`reports/engine-*.log` 和 `tests-game-*.log`，用于真实客户端逻辑的加载、光照、触控和格挡验证。游戏测试二进制、过程脚本、缓存、日志与本机离线世界均在同一专用目录。每轮都只绑定上述回环端口，使用后停服。另含 `reports/game-server-ticks.log`，记录按服务端游戏刻复测的跨维度结果。
- 17:53 CST 补充 `control/`、`control-target/`、`prepare-control.sh`、`control-build.sh`、`control-*.log` 和 `tests-game-*.log`。这些是从 HEAD 原准备脚本生成的独立对照组，用于对比已有的忽略测试。新增 `run-menus-*/` 和 `reports/menus-*.log`，用于测试书与笔、村民交易。另有 `login19.py`、`game19.py` 等生成辅助脚本及 `deepseek-maps/verify-chat-signables.cjs`，只使用合成数据和原引擎单元测试里的测试密钥，未接触玩家账号。用于 WASM 移动输入复测的临时文件和日志使用 `wasm-test*/`、`wasm-test*.log`，不替换项目现有的 WASM 标准库。
- 17:59 CST 原基线的触控和移动测试对照组已结束。WASM 测试在专用 `wasm-tests/` 引擎和 `wasm-test-target/` 编译目录内使用已安装的 Rust 1.99.1，不需要改系统工具链。固定原版服交易测试的 NPC 生成配置在 `run-menus-*/<版本>/server.properties`，与玩家配置无关。
- 18:27 CST 补记同一专用目录里的 `acceptance-menus`、`wasm-movement.sh`、`wasm-tests/crates/horizon-mod-wasm/tests/movement-case/`、`tests-{wasm-*,movement-*,game-input-*}.log`、`choices.py`、`touch-tests.py`、`quick-options.py` 和 `deepseek-maps/{reports-ledger,combat-lines}.tsv`。宿主触控专项使用 `fast-engine/`、`fast-engine-2/` 两份从基线展开的树和 `target/fast/`，由 `touch-check*.sh` 启动，写入 `tests-render-touch.log`。真实游戏输入、同进程换服复测沿用 `run-engine-*/`、`run-switch-*/` 与 `reports/{engine-held,switch-after-choice}.log`。所有新脚本、离线报告、测试角色和进程清单仍限于专用目录。
- 18:46 CST 已按要求提前结束重复验证。早期 `servers/activity.log` 的 328 次启动和后续 `activity.log` 的 271 次启动均已逐一登记停止，当前无测试服。后两份启动中的 1.18.1、1.18.2 测试服（PID 91068、90987）在缩短流程时退出，已用系统进程和端口检查补记 `exit=unknown`，不计为测试通过。18:42 CST 确认 127.0.0.1:34810–34813 无监听，重复的宿主机游戏测试编译已停止。
- 追加文件包括 `acceptance-records`、`run-records-*/`、`reports/records-smoke.log`、`reports/cert-*.log`、`stats-generate.log`、`preparation-final.log`、`format.*`、`spawn-packets.rs`、`picker-ui.rs`、`tests-{daily,full}-protocol.log` 和 `tests-final-menus-*.log`。重复回归中止前的通过数为玩法 16、地图和统计 21、自动和手选 5，未重新计作全量通过。
- 发布构建也在同一专用目录，包含 `ios-engine/`、`ios-release.sh`、`target/aarch64-apple-ios/release/`、`target/fast/`、`arm64.*`、`wasm-release-verifier.log`、`package-release.sh`、`launcher-build/`、`ipa-build.log`、`release-*.{md,json,log}` 和签名检查临时解压目录，构建期间目录约 40 GiB。交付件单独保存在 `dist/java-multiversion-20261218-1043/`，清理测试目录时保留该目录。
- 18:59 CST 首次 IPA 校验日志见 `ipa-first.log`。已有的 12 月 14 日 WASM 测试模组引用了旧的 Rust core 符号。复用已安装的 Rust 1.99.1，在 `ios-engine/target/wasm-smoke/` 独立构建同一份测试源码。相关临时文件包括 `build-current-smoke.sh`、`stage-smoke.sh`、`wasm-smoke-build.log`、`verify-smoke.log` 和 `upload-release.sh`。测试模组不随 IPA 分发。
- 19:02 CST 已将仓库中原先被 Git 忽略的 `fixtures/wasm-smoke/wasm_smoke.hmod` 备份为 `wasm_smoke.previous.hmod`（SHA-256 前缀 `91a38fa9`）。原位置现为按当前接口重建、通过链接和初始化检查的测试模组（`58a39cb4`），后续打包可复用。没有改动受版本控制的测试模组源码或清单。如需保留旧模组，清理专用测试目录前先取出备份。
- 19:04 CST 私仓交付完成，回执 `release-check.json` 位于专用测试目录。全部本次测试服及构建进程均已结束。专用目录可按上述清理条件移除，本次未删除。保留仓库内的 `dist/java-multiversion-20261218-1043/` 和私仓预发布附件。
- 22:56 CST 修复版构建使用同一专用目录的 `package-fix-release.sh`、`upload-fix-release.sh` 和 `release-fix-notes.md`。修复版交付件位于 `dist/java-multiversion-20261218-1118/`。测试服没有启动。
