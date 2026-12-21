# NCLR 用 26.3 客户端连接 Java 版 1.7.2 至 26.3 服务器

2026-12-18 方案评估 · NCLR `739e5e3` · Horizon `2da1c007` · 关联 [NCLR #18](https://github.com/NativeCraftLauncherRust/NCLR/issues/18)

> 本文记录实施前的评估。功能、后续验证及限制请看[实现和验收记录](java-multiversion-implementation.md)。

**建议沿用 Horizon 的 Rust 协议适配器，在多人游戏中增加每服协议选择，再以 1.20/1.20.1 为第一组新增协议。** 玩家保留一套 26.3 引擎和资源，进服时确定协议，离开时销毁适配状态。目标是直接连接接受原版客户端的 Java 服务器，无需服主装插件、设备运行 JVM 或账号经过第三方代理。

本文按 Java 正式版去重。同一协议号可对应多个游戏版本。按 [PrismarineJS 版本表](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/common/protocolVersions.json) 和 [ViaVersion 协议定义](https://github.com/ViaVersion/ViaVersion/blob/master/api/src/main/java/com/viaversion/viaversion/api/protocol/version/ProtocolVersion.java) 核对，1.7 系列从 1.7.2 的协议 4 起算，到仓库锁定的 26.3 共 **52 组**。当前有 1 组原生协议、13 组已有适配、38 组待实现。快照、预发布版、特殊版本和基岩版另计。

## 现状与接入点

在临时空目录使用 [prepare-horizon.sh](../scripts/prepare-horizon.sh) 展开 vendor 分片、覆盖 `port/` 并应用 `patches/nclr-engine-2da1c007.patch`，准备和媒体 ABI 检查通过。下表中的 `crates/` 路径相对这棵临时引擎树。以后复查可从仓库根目录执行以下命令，每次使用新目录。

```sh
scratch="$(mktemp -d)"
HORIZON_DIR="$scratch/engine" bash scripts/prepare-horizon.sh
cd "$scratch/engine/crates"
```

| 位置 | 当前行为 | 建议改动 |
| --- | --- | --- |
| [ios/main_l1.m](../ios/main_l1.m) 的 `NCLRGameLaunchCoordinator` → [port/horizon-ios/src/lib.rs](../port/horizon-ios/src/lib.rs) 的 `horizon_ios_run` | 准备账号和资源，调用 `prepare_ios`、`entry::start` | 保持 26.3 资源、游戏版本、存档和 Mod API 不变 |
| `horizon-client/src/multiplayer.rs`、`title.rs`、`horizon-protocol/src/servers.rs` | Rust 实现服务器列表、新增、编辑和直接连接，`servers.dat` 同时存普通条目和隐藏条目，目前没有每服协议字段 | 增加协议选择和兼容状态，保存到具体条目 |
| `horizon-client/src/game/network/remote/connection.rs`、`net.rs` | 通过 `Session::connect*` 进入 `login_once`。普通连接先打开登录 TCP，再由 `older_server` 另做状态查询。未知协议或失败会按 777 尝试 | 在打开登录连接前决定目标，复用列表结果，重连携带同一选择 |
| `horizon-protocol/src/connection.rs`、[adapter.rs](https://github.com/horizon-rust/horizon/blob/2da1c007d805b4090fc10812762944a3d1a59667/crates/horizon-protocol/src/adapter.rs#L89-L105)、`adapter/session.rs`、`adapter/translate.rs` | `Connection::adapt` 给读写两端挂同一会话。握手按目标改写，双向转换包号、字段和注册表。已核对 `ServerVersion::ALL`，实际为 764–777 | 保留 777 直通和 764–776 现有实现，在传输帧与已有适配器之间增加旧协议转换 |
| `horizon-client/src/net/queued_writer.rs`、`game/network/remote/apply_packet.rs`、`game/network/remote_chat.rs` | 旧协议写包顺序、地形就绪、聊天确认已有版本分支 | 给游戏逻辑提供实际协议能力，验证加载、交互、聊天和退出 |

当前 `HORIZON_OLDER_SERVERS` 只有设为 `0` 才关闭，NCLR 侧没有找到覆盖。列表的 `ping_all` 和登录时的 `older_server` 分别判定协议。列表能显示旧式 Ping 的结果，收到旧式应答本身不代表有对应转换器。上游 [已有适配的限制](https://github.com/horizon-rust/horizon/pull/8718) 包括修改后的物品数据回写、旧版移动和战斗差异、在线登录与聊天验证不足。[763 的上游任务](https://github.com/horizon-rust/horizon/issues/9003) 已按未计划关闭，当前底座也没有 763 实现。需要为这部分预留 NCLR 自己的维护工作。

## 玩家如何选版本

- 在「添加服务器」「编辑服务器」「直接连接」中提供 **自动 / 原生 26.3 / 指定版本**。显示服务器报告值、实际选用值和验证状态。共享协议的版本合并显示，如「1.20–1.20.1 · 763」。只允许选择已实现的转换器。
- 建议沿用当前自动模式。#18 提议默认关闭，折中做法是保留现有自动识别，新增未验收协议仅供手选实验，通过验收再加入自动范围。原生模式明确锁定 777。环境总开关关闭时禁用跨版本并说明原因。
- 在 `ServerEntry` 的 NBT 读写中新增可选字段 `nclrProtocol`，缺省为自动，777 为原生，其余已知编号为指定。保存选择，不保存猜测值。旧配置缺字段可直接加载。直接连接使用隐藏条目，同地址有多个配置时保留玩家选中的行，避免还原成仅按地址查找。验证编辑、排序、图标回写和重启都能保留选择。
- 选择经 `Outcome::Connect`、标题页、`PendingWorldEntry::Server`、远程会话传递。列表和登录共享一次解析结果，以原始主机名及端口区分，短期缓存，刷新或改地址后失效。手选跳过登录前探测。自动模式按状态响应的数字协议选择，遇到代理返回占位值、隐藏状态或超时时可保留一次原生尝试，并提供手选入口。不要循环尝试协议号。
- 本地单人 `Pipe`、邀请码 `friend:` 与 `hzr-p2p` 的协议及必需模组检查保持原样。普通 LAN 保留现有行为。Realms 不套用手选覆盖。服务端 Transfer 沿用手选协议，自动模式按目的地重选，并检查所选协议是否支持 Transfer。同一代理内部换服则保持前端协议，按重生或重新配置事件重建世界状态。

## 为什么先做 763

[Mojang 在 1.20.2 新增了 Configuration 阶段](https://www.minecraft.net/en-us/article/minecraft-java-edition-1-20-2)。当前 `login_once` 在登录成功后发 `LoginAcknowledged`，随后 `run` 发送品牌和客户端设置，调用 `configure` 等注册表及配置完成，之后才进入 `receive_play`。1.20.1 已在登录成功后进入 Play，注册表随 Join Game 到达。直接套用现有流程会在两端使用不同状态解释数据。

我按 Play 状态、方向和同名包比对了 [1.20 协议表](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.20/proto.yml) 和 [1.20.2 协议表](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.20.2/proto.yml)。发往客户端的 109 个同名包中有 106 个换号，发往服务器的 51 个中有 44 个换号。这个统计只比较编号，未计算同名包内部字段变动。

| Play 包 | 1.20/1.20.1 线上 | 1.20.2 线上 | 26.3 内部 |
| --- | --- | --- | --- |
| 服务端 → 客户端 Keep Alive | `0x23` | `0x24` | `0x2D` |
| 服务端 → 客户端 区块及光照 | `0x24` | `0x25` | `0x2E` |
| 服务端 → 客户端 Join Game | `0x28` | `0x29` | `0x32` |
| 客户端 → 服务端 Keep Alive | `0x12` | `0x14` | `0x1C` |

因此，若只改握手并沿用 764 解码，763 的区块包会被当作心跳。即使服务器允许登录，客户端依然无法正确加载世界。

## Rust 转换层设计

新增连接级的目标协议描述，分开记录真实协议、所用适配器和游戏能力。以下为建议的数据流，箭头双向，状态只属于当前连接。

```text
26.3 游戏逻辑与资源
  ↕ Horizon 原生包
  ├─ 777         原生直通
  ├─ 764–776     已有 adapter::Session
  └─ 763 及更早   已有 764 Session ↔ 旧版转换模块
  ↕ 按目标协议编码的包体
Connection 帧处理、压缩、加密、TCP
```

**用 764 作为内部交接格式。** 第一版只实现 763 ↔ 764，让已有代码承担 764 ↔ 777。旧版模块产出 764 编号和布局，经过已有转换后才进入 777 队列。现有 `Session::incoming` 的内容已经是 777 格式，不能直接塞入 764 数据。向更早版本扩展时按协议家族共享解码器，生成直达交接格式的映射表。区块优先映射调色板，按实测热点合并转换，避免每个包逐个版本反复序列化。

**第一批 763 的实现顺序**

1. 在 `Connection::adapt` 附近选择目标。保留现有 `ServerVersion` 表作为内层，外层知道真实目标为 763。握手最终写 763，保留目标主机、端口和正常登录意图。处理 Login Start 的可选 UUID，沿用现有账号、会话验证、加密和压缩流程。
2. 分开跟踪线上与内部的收发阶段。服务端登录成功后线上进入 Play，内部进入 Configuration。由转换模块消费新版登录确认和配置完成确认，把品牌、客户端设置转为旧版 Play 包并按旧服时序发出。及时处理先到的心跳、断开和必要的插件消息，对其他待发包限制数量、字节和等待时间。
3. 读取旧服 Join Game 的 `dimensionCodec`，处理具名 NBT 与 764 网络 NBT 的差异，按 764 格式提交注册表、可用的特性信息和配置完成，再交付改写后的 Join Game 与后续 Play 包。复用 `adapter/legacy.rs::split_registry_data`、动态注册表校验和已有的物品 NBT 转换。不得假定两个版本的方块、物品或实体 ID 相同。
4. 验证包号之外的字段差异，覆盖玩家生成、重生、区块与光照、卸载、实体元数据、物品与容器、传送确认、聊天和交互。处理 763 缺少的区块批次消息，避免客户端等待不存在的事件。保持 `QueuedWriter` 的顺序，检查预编码自定义载荷是否绕过转换。未知的必须扩展应明确拒绝。
5. 向地形加载、命令签名、移动、碰撞、攻击和副手交互提供真实目标的能力信息。不要让老服统一套用 764 的玩法。`legacy_combat.rs` 处理的是自己托管世界的战斗规则，连接外部 1.8 服务器仍需独立验证客户端行为。
6. 断开时清理注册表、物品缓存、实体、容器事务、传送和聊天状态。当前 `adapter/session.rs` 在部分翻译失败时会继续传原包，`net.rs` 也能跳过部分解码错误。对新增路径中的登录、注册表、首包、区块、背包等关键错误，应中止本次连接，记录目标版本、阶段、方向、包号和原因。按 `reconnect.rs` 的错误键排除不兼容重试，不记录令牌、密钥或完整聊天内容。

如果后续确认 764 交接格式造成信息损失或明显的帧耗时，再针对具体包直接生成 Horizon 类型，并用一致性测试防止重复映射。保持 `ClientSession` 和 `serve_older` 原有的反向服务能力边界，本任务只扩展 NCLR 作为客户端加入旧服的方向。

## 分批交付

| 批次 | 正式版范围 | 协议号 | 数量 | 重点与代表服务器 |
| --- | --- | --- | ---: | --- |
| 0 | 1.20.2–26.3 | 764–777 | 14 | 补每服选择与诊断，先测 26.3、1.21.1、1.20.4、1.20.2，其他逐组回归 |
| 1 | 1.20–1.20.1 | 763 | 1 | 建立无配置阶段的连接流程，两版分别验证 |
| 2 | 1.18–1.19.4 | 757–762 | 6 | 以 1.19.4、1.19.2、1.18.2 测试[聊天签名](https://www.minecraft.net/en-us/article/minecraft-java-edition-1-19-1)、命令、维度与区块高度 |
| 3 | 1.16–1.17.1 | 735、736、751、753–756 | 7 | 1.17.1、1.16.5 的区块掩码、光照、维度、背包事务 |
| 4 | 1.13–1.15.2 | 393、401、404、477、480、485、490、498、573、575、578 | 11 | 1.15.2、1.14.4、1.13.2 的调色板、实体、菜单和插件通道 |
| 5 | 1.9–1.12.2 | 107–110、210、315、316、335、338、340 | 10 | 从 1.12.2 跨过[方块扁平化](https://www.minecraft.net/en-us/article/minecraft-snapshot-17w47a)，还原数字 ID、附加值、物品损耗和旧交易 |
| 6 | 1.8.x、1.7.6–1.7.10、1.7.2–1.7.5 | 47、5、4 | 3 | 分别测 1.8.9、1.7.10、1.7.2，处理[旧区块压缩和登录字段](https://github.com/PrismarineJS/minecraft-data/blob/master/data/pc/1.7/proto.yml)、旧坐标、单手与战斗 |

批次里的代表版本用于发现共性问题。每个协议都需独立验证，特别是同协议不同补丁版的资源或行为差异。只承诺已验证的组合。白名单、正版会话、强制聊天签名、服务器规则仍然有效。需要特定 Forge、NeoForge、Fabric 客户端模组、自定义交互或专用客户端的服务器单独评估。可接受原版客户端的插件服及代理服按实际组合测试。

## 工程与验收

- **维护位置**。建议将新增旧版转换模块放在独立的 `port/` 源目录，prepare 时覆盖到 `horizon-protocol/src/adapter/` 的独立子目录，接口接入通过有序补丁完成。用干净的固定基线和有序 overlay 生成补丁。[test-wasm-std.py](../scripts/test-wasm-std.py) 的逆序检查仍列旧拆分补丁，而当前 prepare 使用合并补丁。实施前同步清单，保证正序、重复准备结果一致，反向检查只在一次性副本上进行，检查即丢弃。
- **映射来源**。优先使用自有原版样本和匹配版本的报告，复用引擎 `tools/generate_packet_id_adapter.py`、`generate_registry_id_adapter.py`、`regenerate_registry_id_adapters.py`。缺报告的版本补离线提取器与小型测试样本，记录来源、输入哈希、别名和无法映射项。外部协议表用于交叉核对。安装包无需附带旧版 JAR 或整套旧版资源。
- **协议验证**。在重新准备的引擎根目录运行 `cargo test -p horizon-protocol --lib adapter::`。用已有 `examples/probe.rs` 对自建离线测试服运行 `cargo run -p horizon-protocol --example protocol_probe -- 127.0.0.1:25565 20 --server-protocol 764`。接入 763 时同步扩展探针的版本解析和适配入口。额外断言收到 Join Game、首个有效区块、位置同步和心跳，关键包无跳过或回退。探针不覆盖正式账号登录或渲染。
- **玩法验证**。每组至少记录自动识别、强制选版、在线登录、出生地可见可移动、挖放与拾取、开箱及移动物品后重开核对、实体交互、聊天命令、死亡重生、跨维度、主动退出与重连。分别测试 26.3 → 1.20.1 → 26.3 和同一代理切换子服，验证近处地形、光照与碰撞。上游 [#18497](https://github.com/horizon-rust/horizon/issues/18497) 曾报告零解码错误仍卡在加载地形，本项目需单独复测。
- **回归与发布**。状态查询失败、错误版本、服务器拒绝、取消连接均应回到列表并可立即换服。确认单人、Direct 邀请码、同版本、原有模组仍正常。对比直通和转换时的首屏时间、区块耗时、峰值内存和换服后残留。将源码、宿主检查、模拟器、IPA 和真机结果分列，未测保留为空。只有真机通过上述基本玩法的组合才展示为已验证。

方案评估阶段只进行源码准备、媒体 ABI 检查、适配器清单核对和协议表静态对照。实施阶段的结果见[验收记录](java-multiversion-implementation.md)。
